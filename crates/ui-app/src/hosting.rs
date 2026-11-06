//! One selected-workspace owner for feature registration and original requests.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use gpui_kit::{AnyView, App, Window};
use octarium_component::shortcuts::{AGENT_LABEL, Shortcut, TERMINAL_LABEL};
use octarium_domain::SessionId;
use octarium_ui_framework::{
    CloseRequest, DockAction, DockActions, DockHost, PanelKey, PanelKind, PanelRegistration,
    PanelRegistry, RestoreOutcome, RestoreRequest,
};

/// Resolve the retained preference, including its pre-load user override.
///
/// The host supplies live system discovery; explicit preferences take priority
/// without consulting the system source.
pub fn preference_locale(
    preferences: &octarium_ui_settings::SettingsPreferences,
    system_locale: impl FnOnce() -> octarium_domain::settings::locale::SupportedLocale,
) -> octarium_domain::settings::locale::SupportedLocale {
    let preference = octarium_domain::settings::locale::LocalePreference::from_persisted(
        preferences.locale_override.as_deref(),
    );
    match preference {
        octarium_domain::settings::locale::LocalePreference::Explicit(locale) => locale,
        octarium_domain::settings::locale::LocalePreference::System => system_locale(),
    }
}

/// The shell header's copy for one language. The host resolves it here so the
/// shell keeps receiving plain strings and owns no locale authority.
pub fn shell_labels(
    locale: octarium_domain::settings::locale::SupportedLocale,
) -> octarium_ui_shell::ShellLabels {
    use octarium_i18n::message::MessageId;
    let mut i18n = octarium_i18n::I18n::new(locale);
    octarium_ui_shell::ShellLabels {
        sessions: i18n.tr(MessageId::SessionNavigator, &[]).into(),
        files: i18n.tr(MessageId::FilePanelHeading, &[]).into(),
        settings: i18n.tr(MessageId::SettingsTitle, &[]).into(),
        dismiss: i18n.tr(MessageId::NoticeDismiss, &[]).into(),
        // The band's create action and the drawer's second segment reuse the
        // copy the Dock's own actions already carry.
        new_session: AGENT_LABEL.into(),
        subagents: i18n.tr(MessageId::SubagentsTitle, &[]).into(),
    }
}

pub(crate) struct SessionClose {
    pub request: CloseRequest,
    pub intent: octarium_ui_sessions::CloseIntentKey,
    pub registration: PanelRegistration,
    pub decision: bool,
    /// Local close approval dismisses the tab independently of runtime cleanup.
    pub dismiss: bool,
    /// Latch the original owner's accepted completion until exact host removal.
    pub completed: bool,
}

/// Retains the actual feature owners. No legacy Dock registry or request facade
/// participates in this application's registration/restore/close chain.
mod subagents;
pub(crate) use subagents::SuspendedPresentations;

fn with_terminal_agent_actions(
    mut actions: Vec<DockAction>,
    callbacks: &crate::client::MaterialCallbacks,
) -> Vec<DockAction> {
    use octarium_api::terminal_agents::TerminalAgentKind as Kind;
    for (id, kind) in [
        ("new-terminal-claude-code", Kind::ClaudeCode),
        ("new-terminal-opencode", Kind::OpenCode),
        ("new-terminal-codex", Kind::Codex),
        ("new-terminal-pi", Kind::Pi),
    ] {
        let callbacks = callbacks.clone();
        actions.push(
            DockAction::new(
                id,
                kind.name(),
                gpui_kit::component::IconName::SquareTerminal,
                move |target, window, cx| {
                    (callbacks.0)(
                        crate::client::MaterialIntent::NewTerminalAgent { target, kind },
                        window,
                        cx,
                    )
                },
            )
            .with_icon_data(octarium_ui_terminal::brand::svg(kind)),
        );
    }
    actions
}

pub struct SelectedFeatures {
    pub(crate) syntax_binding: Option<(std::path::PathBuf, octarium_ui_syntax::SyntaxAppearance)>,
    pub(crate) navigation_subscription: Option<gpui_kit::Subscription>,
    pub sessions: octarium_ui_sessions::SessionsHandle,
    pub files: octarium_ui_files::FilesSurface,
    pub dock: DockHost,
    pub navigator: AnyView,
    /// Typed route to the real navigator, when the host supplied one, so a
    /// locale change re-labels the retained rows instead of remounting them.
    navigator_entity: Option<gpui_kit::Entity<octarium_ui_workspace::navigation::Navigator>>,
    actions: DockActions,
    pub(crate) callbacks: crate::client::MaterialCallbacks,
    locale: Option<octarium_domain::settings::locale::SupportedLocale>,
    pub(crate) restores: Arc<Mutex<Vec<RestoreRequest>>>,
    pub(crate) close_requests: Arc<Mutex<Vec<CloseRequest>>>,
    pub(crate) registrations: HashMap<PanelKey, PanelRegistration>,
    pub(crate) session_closes: Vec<SessionClose>,
    pub(crate) background_closes: HashMap<SessionId, octarium_ui_sessions::CloseIntentKey>,
    pub(crate) file_host: crate::app::host_files::FileHosting,
    pub(crate) commit_pages: HashMap<PanelKey, octarium_ui_files::git::host::CommitPage>,
    pub(crate) subagents: subagents::SubagentsOwner,
    pub(crate) restore_report: octarium_ui_framework::RestoreReport,
}

impl SelectedFeatures {
    /// Additional feature codecs/factories may be registered by composition in
    /// `registry` before construction. Session/Terminal acquisition stays bound
    /// to this same selected-workspace owner, including delayed discovery.
    pub fn new(
        sessions: octarium_ui_sessions::SessionsHandle,
        files: octarium_ui_files::FilesSurface,
        navigator: AnyView,
        mut registry: PanelRegistry,
        callbacks: crate::client::MaterialCallbacks,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, String> {
        let navigator_entity = navigator
            .clone()
            .downcast::<octarium_ui_workspace::navigation::Navigator>()
            .ok();
        let navigation_subscription = navigator_entity.as_ref().map(|navigator| {
            let callbacks = callbacks.clone();
            navigator.update(cx, |_, cx| {
                cx.subscribe_in(navigator, window, move |_, _, intent, window, cx| {
                    (callbacks.0)(
                        crate::client::MaterialIntent::Navigation(intent.clone()),
                        window,
                        cx,
                    );
                })
            })
        });
        octarium_ui_sessions::register_session_kind(&mut registry)?;
        octarium_ui_terminal::register_terminal_kind(&mut registry)?;
        octarium_ui_files::host::register_file_kind(&mut registry)?;
        octarium_ui_files::git::host::register_commit_kind(&mut registry)?;
        let file_host = crate::app::host_files::FileHosting::new(&files, cx);
        let restores = Arc::new(Mutex::new(Vec::new()));
        for kind in ["session", "terminal", "file"] {
            let queue = restores.clone();
            registry.register_factory(&PanelKind::new(kind)?, move |request, _, _| {
                queue.lock().expect("restore queue").push(request);
                RestoreOutcome::Pending
            })?;
        }
        let mut subagents = subagents::SubagentsOwner::new(sessions.clone(), &mut registry)?;
        let create_session = callbacks.clone();
        let create_terminal = callbacks.clone();
        let actions = DockActions::new(
            Some(
                DockAction::new(
                    "new-session",
                    AGENT_LABEL,
                    gpui_kit::component::IconName::Plus,
                    move |target, window, cx| {
                        (create_session.0)(
                            crate::client::MaterialIntent::NewSession { target },
                            window,
                            cx,
                        )
                    },
                )
                .with_shortcut(Shortcut::NewAgent),
            ),
            with_terminal_agent_actions(
                vec![
                    DockAction::new(
                        "new-terminal",
                        TERMINAL_LABEL,
                        gpui_kit::component::IconName::SquareTerminal,
                        move |target, window, cx| {
                            (create_terminal.0)(
                                crate::client::MaterialIntent::NewTerminal { target },
                                window,
                                cx,
                            )
                        },
                    )
                    .with_shortcut(Shortcut::NewTerminal),
                    subagents
                        .action("Subagents".into())
                        .with_shortcut(Shortcut::OpenSubagents),
                ],
                &callbacks,
            ),
        );
        let dock = DockHost::new("workspace-dock", registry, actions.clone(), window, cx);
        // Each pane owns its tab row, including the unsplit center pane.
        // Leave the optional framework-hosted strip uninstalled.
        let close_requests = Arc::new(Mutex::new(Vec::new()));
        let queue = close_requests.clone();
        dock.set_close_sink(
            Arc::new(move |request, _, _| {
                queue.lock().expect("close queue").push(request);
            }),
            cx,
        );
        Ok(Self {
            syntax_binding: None,
            navigation_subscription,
            sessions,
            files,
            dock,
            navigator,
            navigator_entity,
            actions,
            callbacks,
            locale: None,
            restores,
            close_requests,
            registrations: HashMap::new(),
            session_closes: Vec::new(),
            background_closes: HashMap::new(),
            file_host,
            commit_pages: HashMap::new(),
            subagents,
            restore_report: Default::default(),
        })
    }

    /// Preserve rejected original outcomes and per-leaf reasons without
    /// abandoning the successfully restored workspace or its saved placeholders.
    pub fn retain_restore_report(&mut self, mut report: octarium_ui_framework::RestoreReport) {
        self.restore_report.rejected.append(&mut report.rejected);
        self.restore_report
            .admission_errors
            .append(&mut report.admission_errors);
    }

    pub(crate) fn close_label(&self) -> gpui_kit::SharedString {
        let mut i18n = octarium_i18n::I18n::new(self.locale.unwrap_or_default());
        i18n.tr(octarium_i18n::message::MessageId::WorkspaceCloseTab, &[])
            .into()
    }

    /// Open the workspace browser through the retained placement queue. Session
    /// selection is only an optional initial source, never opening authority.
    pub fn request_subagents(&self, cx: &App) {
        self.subagents
            .request_placement(octarium_ui_subagents::SubagentPlacement::Dock, cx);
    }

    pub fn request_subagents_sidebar(&self, cx: &App) {
        self.subagents
            .request_placement(octarium_ui_subagents::SubagentPlacement::Sidebar, cx);
    }

    /// A host-level create action appends at the center region's root group,
    /// revalidated against the live layout before the owner admits the work.
    pub fn request_new_session(&self, window: &mut Window, cx: &mut App) {
        let Some(target) = self.dock.center_target(cx) else {
            return;
        };
        (self.callbacks.0)(
            crate::client::MaterialIntent::NewSession { target },
            window,
            cx,
        );
    }

    /// The drawer's subagents content: the retained sidebar browser, when the
    /// owner placed one there. The shell switches the right drawer to it.
    pub fn subagents_drawer(&self) -> Option<AnyView> {
        self.subagents
            .sidebar
            .as_ref()
            .map(|browser| browser.clone().into())
    }

    /// Compatibility projection for shell hosts: counts may come from the
    /// focused conversation, while open state belongs to the workspace browser.
    pub fn subagents_launcher(&self, cx: &App) -> Option<octarium_ui_shell::SubagentsLauncher> {
        let read = self.sessions.try_read().ok()?;
        let id = subagents::chrome_session(&self.sessions, cx);
        let summary = id
            .as_ref()
            .and_then(|id| {
                read.observe_resource(id, cx, |resource| {
                    resource.conversation().map_or_else(
                        octarium_ui_subagents::AgentSummary::default,
                        octarium_ui_subagents::agent_summary,
                    )
                })
            })
            .unwrap_or_default();
        Some(octarium_ui_shell::SubagentsLauncher {
            label: self.subagents.launcher_label(),
            count: summary.agents,
            running: summary.running,
            open: self.subagents_dock_open(cx),
        })
    }

    fn subagents_dock_open(&self, cx: &App) -> bool {
        octarium_ui_subagents::host::browser_key(self.dock.registry().scope())
            .ok()
            .and_then(|key| self.registrations.get(&key))
            .is_some_and(|registration| self.dock.is_mounted(registration, cx))
    }

    /// Refresh host controls without replacing any retained content or callback.
    pub fn set_locale(
        &mut self,
        locale: octarium_domain::settings::locale::SupportedLocale,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.locale == Some(locale) {
            return;
        }
        self.locale = Some(locale);
        let mut i18n = octarium_i18n::I18n::new(locale);
        use octarium_i18n::message::MessageId;
        let session = self.callbacks.clone();
        let terminal = self.callbacks.clone();
        self.actions.set_actions(
            Some(
                DockAction::new(
                    "new-session",
                    AGENT_LABEL,
                    gpui_kit::component::IconName::Plus,
                    move |target, window, cx| {
                        (session.0)(
                            crate::client::MaterialIntent::NewSession { target },
                            window,
                            cx,
                        )
                    },
                )
                .with_shortcut(Shortcut::NewAgent),
            ),
            with_terminal_agent_actions(
                vec![
                    DockAction::new(
                        "new-terminal",
                        TERMINAL_LABEL,
                        gpui_kit::component::IconName::SquareTerminal,
                        move |target, window, cx| {
                            (terminal.0)(
                                crate::client::MaterialIntent::NewTerminal { target },
                                window,
                                cx,
                            )
                        },
                    )
                    .with_shortcut(Shortcut::NewTerminal),
                    self.subagents
                        .action(i18n.tr(MessageId::SubagentsTitle, &[]))
                        .with_shortcut(Shortcut::OpenSubagents),
                ],
                &self.callbacks,
            ),
        );
        self.actions.set_labels(
            i18n.tr(MessageId::WorkspacePanelOptions, &[]),
            i18n.tr(MessageId::WorkspaceZoomIn, &[]),
            i18n.tr(MessageId::WorkspaceZoomOut, &[]),
        );
        self.actions
            .set_empty_title(i18n.tr(MessageId::ShellEmptyCenter, &[]));
        let label = self.close_label();
        self.dock
            .unavailable_presentation()
            .set_close_label(label.clone());
        for registration in self.registrations.values() {
            registration.presentation().set_close_label(label.clone());
        }
        self.dock.refresh_presentation(cx);
        // Content owners re-localize in place: no panel, file tab, navigator row
        // or subagent surface is rebuilt, so drafts and focus survive.
        self.sessions.set_locale(locale, window, cx);
        self.files.set_locale(locale, cx);
        if let Some(navigator) = &self.navigator_entity {
            let labels = octarium_ui_workspace::navigation::NavigationLabels::localized(locale);
            navigator.update(cx, |navigator, cx| {
                let unavailable = navigator.root_unavailable();
                navigator.update_presentation(labels, unavailable, cx)
            });
        }
        self.subagents.set_locale(locale, window, cx);
    }

    /// Register the exact existing panel. Repeated opening selects the original
    /// registration without allocating a replacement entity or rewriting drafts.
    pub fn open_session(
        &mut self,
        id: &SessionId,
        target: Option<gpui_kit::component::dock::NodeId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let key = octarium_ui_sessions::session_key(self.dock.registry().scope(), id)?;
        if !self.registrations.contains_key(&key) && self.background_closes.contains_key(id) {
            return Err("session cleanup is still pending".into());
        }
        let registration = match self.registrations.get(&key) {
            Some(retained) => retained.clone(),
            None => octarium_ui_sessions::session_registration(
                key.scope(),
                id,
                self.sessions.panel(id).ok_or("session panel unavailable")?,
                self.close_label(),
            )?,
        };
        let opened = match target {
            Some(target) => self
                .dock
                .open_at(registration.clone(), target, window, cx)?,
            None => self.dock.open(registration.clone(), window, cx)?,
        };
        self.registrations.entry(key).or_insert(registration);
        self.sessions.focus_docked(id);
        Ok(opened)
    }
}
