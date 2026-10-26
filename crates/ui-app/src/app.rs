//! Application root retaining the feature entities mounted in its window.
use gpui_kit::{Context, Entity, IntoElement, Render, Subscription, Window};
use minipi_ui_settings::SettingsView;
use minipi_ui_shell::{ShellAction, ShellView};

use crate::client::SelectedBinding as _;

#[path = "hosting/close.rs"]
mod host_close;
#[path = "hosting/files.rs"]
pub(crate) mod host_files;
mod native;
mod navigation;
mod removal;
mod syntax;
mod terminals;

/// Window-aware dispatch retained independently of any selected workspace.
type WindowNavigationRequest<V> =
    fn(&mut V, minipi_ui_workspace::navigation::NavigationIntent, &mut Window, &mut Context<V>);

type NativeCreateAt<V> = fn(
    &mut V,
    gpui_kit::component::dock::NodeId,
    &mut Window,
    &mut Context<V>,
) -> Result<(), String>;

pub struct AppView<R: Send + 'static = (), T: minipi_ui_terminal::runtime::TerminalRuntime = minipi_ui_terminal::runtime::NoTerminalRuntime> {
    shell: Entity<ShellView>,
    settings: Entity<SettingsView>,
    system_locale: std::rc::Rc<dyn Fn() -> minipi_domain::settings::locale::SupportedLocale>,
    _subscriptions: Vec<Subscription>,
    startup: Option<crate::startup::StartupPublication<StartupOwner<R, T>>>,
    switching: bool,
    navigation_owner: std::rc::Rc<()>,
    navigation_serial: u64,
    navigation_subscription: Option<Subscription>,
    queued_navigation: Option<minipi_ui_workspace::navigation::NavigationIntent>,
    residents: std::collections::HashMap<minipi_domain::workspace::WorkspaceId, navigation::Resident>,
    selected: Option<crate::client::SelectedFeatures>,
    selected_scope: Option<std::rc::Rc<()>>,
    closing: bool,
    terminals: minipi_ui_terminal::lifecycle::TerminalRegistry<T>,
    terminal_active: Option<minipi_domain::workspace::WorkspaceId>,
    terminal_closes: Vec<terminals::TerminalClose<T>>,
    catalog: minipi_domain::SessionCatalog,
    unowned_sessions: Vec<minipi_domain::SessionSummary>,
    pending_catalog: Vec<(std::rc::Rc<()>, crate::client::DiscoveredCatalog)>,
    discovery: Option<DiscoveryOwner<R>>,
    dock_close_removed: bool,
    persist_dock_close: Option<fn(&mut Self, &mut Context<Self>)>,
    restore_selected_terminals: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    /// Owner-side create for the band's action. Set once the selected features
    /// exist, because the request needs the binding's own callbacks.
    create_selected: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    pub(super) native_create_at: Option<NativeCreateAt<Self>>,
    pending_eligible: Vec<(std::rc::Rc<()>, Vec<crate::client::SessionCapture>)>,
    native_close: Option<native::Closing>,
    native_tick: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    removal: Option<removal::Removal<R, T>>,
    navigation_request: Option<WindowNavigationRequest<Self>>,
    navigator: Option<Entity<minipi_ui_workspace::navigation::Navigator>>,
    native_preferences: Vec<minipi_ui_settings::PreferenceChange>,
    native_presented: Option<minipi_ui_settings::SettingsPreferences>,
    syntax_resources: Option<Entity<minipi_ui_syntax::SyntaxResources>>,
}

impl<R: Send + 'static, T: minipi_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    /// Adopt the existing retained feature entities without rebuilding focus,
    /// settings pending state, or Shell's resizable layout.
    pub fn new(
        shell: Entity<ShellView>,
        settings: Entity<SettingsView>,
        system_locale: impl Fn() -> minipi_domain::settings::locale::SupportedLocale + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        minipi_ui_files::init_file_editor_keybindings(cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(2))
                    .await;
                if this
                    .update_in(cx, |root, window, cx| {
                        root.poll_hosting(window, cx);
                        if let Some(tick) = root.native_tick {
                            tick(root, window, cx);
                        }
                        if let Some(active) = &root.terminal_active {
                            root.terminals.poll(active, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let subscription = cx.subscribe_in(
            &shell,
            window,
            |view: &mut Self, _, action: &ShellAction, window, cx| match action {
                ShellAction::OpenSettings => view
                    .settings
                    .update(cx, |settings, cx| settings.open(window, cx)),
                ShellAction::OpenSubagents => view.request_subagents(cx),
                ShellAction::SelectDrawer(minipi_ui_shell::DrawerPane::Subagents) => {
                    if let Some(features) = &view.selected {
                        features.request_subagents_sidebar(cx);
                    }
                }
                ShellAction::CreateSession => view.request_selected_creation(window, cx),
                _ => {}
            },
        );
        Self {
            shell,
            settings,
            system_locale: std::rc::Rc::new(system_locale),
            _subscriptions: vec![subscription],
            startup: None,
            switching: false,
            navigation_owner: std::rc::Rc::new(()),
            navigation_serial: 0,
            navigation_subscription: None,
            queued_navigation: None,
            residents: Default::default(),
            selected: None,
            selected_scope: None,
            closing: false,
            terminals: Default::default(),
            terminal_active: None,
            terminal_closes: Vec::new(),
            catalog: minipi_domain::SessionCatalog::default(),
            unowned_sessions: Vec::new(),
            pending_catalog: Vec::new(),
            discovery: None,
            pending_eligible: Vec::new(),
            native_close: None,
            native_tick: None,
            removal: None,
            navigation_request: None,
            navigator: None,
            native_preferences: Vec::new(),
            native_presented: None,
            syntax_resources: None,
            dock_close_removed: false,
            persist_dock_close: None,
            restore_selected_terminals: None,
            create_selected: None,
            native_create_at: None,
        }
    }

    /// The band's create action runs through the selected owner, never through
    /// a second mutable lease of this view: the owner's callback already asks
    /// for one.
    fn request_selected_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = self.create_selected else {
            return;
        };
        let weak = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |root, cx| create(root, window, cx));
        });
    }

    /// Adopt the shell's subagents request. The retained owner queues it, and
    /// the host tick opens (or reports) the docked panel exactly as it does for
    /// the Dock menu's own action.
    fn request_subagents(&mut self, cx: &mut Context<Self>) {
        let Some(features) = self.selected.as_ref() else {
            return;
        };
        features.request_subagents(cx);
        cx.notify();
    }

    pub fn set_closing(&mut self, closing: bool, cx: &mut Context<Self>) {
        self.closing = closing;
        self.sync_navigation_busy(cx);
        if !closing {
            self.drain_catalog(cx);
        }
        self.settings
            .update(cx, |settings, cx| settings.set_closing(closing, cx));
        cx.notify();
    }

    fn sync_navigation_busy(&self, cx: &mut Context<Self>) {
        if let Some(nav) = self.navigator.clone() {
            let busy = self.closing || self.switching;
            // Legacy hosts may forward the intent while leasing their Navigator.
            // Publish only after that original event's lease has been returned.
            cx.defer(move |cx| nav.update(cx, |nav, cx| nav.set_busy(busy, cx)));
        }
    }

    fn drain_catalog(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        for (scope, discovered) in std::mem::take(&mut self.pending_catalog) {
            if self.switching
                || !self
                    .selected_scope
                    .as_ref()
                    .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
            {
                continue;
            }
            let selected = self.catalog.selected.clone();
            self.catalog.merge_discovered(discovered.owned);
            self.catalog.selected = selected.filter(|id| self.catalog.sessions.contains_key(id));
            self.unowned_sessions = discovered.unowned;
            cx.notify();
        }
    }

    fn drain_eligible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing || self.switching {
            return;
        }
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        let mut seeds = Vec::new();
        for (scope, eligible) in std::mem::take(&mut self.pending_eligible) {
            if self
                .selected_scope
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
            {
                seeds.extend(eligible);
            }
        }
        for seed in &seeds {
            features
                .subagents
                .eligible
                .insert(seed.id.clone(), seed.clone());
        }
        let requests = std::mem::take(&mut *features.restores.lock().expect("restore queue"));
        let mut pending = Vec::new();
        for request in requests {
            if !features.dock.is_restore_current(&request, cx) {
                continue;
            }
            if request.key().kind().as_str() != "session"
                || !features.dock.can_complete_restore(&request, cx)
            {
                pending.push(request);
                continue;
            }
            let id = minipi_domain::SessionId::new(request.key().id());
            let Some(seed) = seeds.iter().find(|seed| seed.id == id) else {
                pending.push(request);
                continue;
            };
            if seed.summary.id != id {
                features
                    .dock
                    .fail_restore(&request, "restored session identity disagrees", cx);
                continue;
            }
            let Ok(read) = features.sessions.try_read() else {
                pending.push(request);
                continue;
            };
            let retained = read.resource(&id).is_some();
            let closing = read.backend_close_key(&id).is_some();
            drop(read);
            if closing {
                features
                    .dock
                    .fail_restore(&request, "session cleanup is still pending", cx);
                continue;
            }
            let initial = minipi_api::commands::SessionInitialState {
                name: seed.summary.name.clone(),
                model: seed
                    .displayed
                    .as_ref()
                    .and_then(|s| s.selected_model.as_ref())
                    .map(|model| minipi_api::commands::InitialModel {
                        identity: model.identity.clone(),
                        name: model.name.clone(),
                        reasoning: model.reasoning,
                    }),
                thinking: seed.displayed.as_ref().and_then(|s| s.thinking.clone()),
            };
            let result = if retained {
                Ok(minipi_ui_sessions::OpenResult::Focused)
            } else {
                features
                    .sessions
                    .open_retained(seed.summary.clone(), Some(initial), window, cx)
            };
            match result {
                Ok(result) => {
                    if result == minipi_ui_sessions::OpenResult::Opened
                        && let Err(error) = features.sessions.set_draft(
                            &id,
                            minipi_domain::session::DraftMode::Prompt,
                            seed.prompt.clone(),
                            cx,
                        )
                    {
                        self.shell.update(cx, |shell, cx| {
                            shell.show_notice(
                                minipi_ui_shell::NoticeKind::Error,
                                format!("Could not restore session draft: {error:?}"),
                                cx,
                            )
                        });
                    }
                    if let Some(panel) = features.sessions.panel(&id) {
                        match minipi_ui_sessions::session_registration(
                            request.key().scope(),
                            &id,
                            panel,
                            features.close_label(),
                        ) {
                            Ok(registration) => match features.dock.complete_restore(
                                &request,
                                registration.clone(),
                                window,
                                cx,
                            ) {
                                Ok(()) => {
                                    features
                                        .registrations
                                        .insert(request.key().clone(), registration);
                                }
                                Err(_) => {
                                    pending.push(request);
                                }
                            },
                            Err(error) => {
                                features.dock.fail_restore(&request, error, cx);
                            }
                        }
                    }
                }
                Err(minipi_ui_sessions::CommandFeedback::Busy) => pending.push(request),
                Err(error) => {
                    features
                        .dock
                        .fail_restore(&request, format!("{error:?}"), cx);
                }
            }
        }
        // Keep original requests and seeds through temporary close/borrow fences.
        seeds.retain(|seed| {
            pending.iter().any(|request| {
                request.key().kind().as_str() == "session" && request.key().id() == seed.id.0
            })
        });
        features
            .restores
            .lock()
            .expect("restore queue")
            .extend(pending);
        if !seeds.is_empty()
            && let Some(scope) = self.selected_scope.clone()
        {
            self.pending_eligible.push((scope, seeds));
        }
    }

    fn catalog_sink(scope: std::rc::Rc<()>, cx: &Context<Self>) -> crate::client::CatalogSink {
        let weak = cx.weak_entity();
        std::rc::Rc::new(move |discovered, cx| {
            let weak = weak.clone();
            let scope = scope.clone();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |root, cx| {
                    root.pending_catalog.push((scope, discovered));
                    root.drain_catalog(cx);
                });
            });
        })
    }

    /// Settings merges startup values with its retained pre-load choices.
    /// One resolved language for every retained owner. Kit's toolkit locale
    /// covers terminal copy and component defaults; the shell, settings and each
    /// selected feature re-localize in place without replacing any entity.
    pub fn apply_locale(
        &mut self,
        locale: minipi_domain::settings::locale::SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        gpui_kit::component::set_locale(locale.tag());
        self.settings
            .update(cx, |settings, cx| settings.set_locale(locale, cx));
        let labels = crate::hosting::shell_labels(locale);
        self.shell
            .update(cx, |shell, cx| shell.hydrate_labels(labels, cx));
        if let Some(features) = &mut self.selected {
            features.set_locale(locale, window, cx);
        }
        if let Some(nav) = &self.navigator {
            nav.update(cx, |nav, cx| {
                nav.update_presentation(
                    minipi_ui_workspace::navigation::NavigationLabels::localized(locale),
                    nav.root_unavailable(),
                    cx,
                );
            });
        }
    }

    pub fn adopt_startup_preferences(
        &mut self,
        startup: &crate::client::StartupPreferences,
        cx: &mut Context<Self>,
    ) {
        let preferences = minipi_ui_settings::SettingsPreferences {
            appearance: startup.preferences.appearance,
            theme_preset: startup.preferences.theme_preset,
            locale_override: startup.preferences.locale_override.clone(),
            fonts: startup.fonts.clone(),
            syntax: startup.syntax.clone(),
        };
        self.settings.update(cx, |settings, cx| {
            settings.adopt_preferences(preferences, cx)
        });
    }
}

impl<R: Send + 'static, T: minipi_ui_terminal::runtime::TerminalRuntime> Render for AppView<R, T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.pending_eligible.is_empty() && !self.closing {
            let weak = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |root, cx| root.drain_eligible(window, cx));
            });
        }
        use gpui_kit::{
            ParentElement as _, Styled as _, component::button::ButtonVariants as _, div,
        };
        // The right drawer is the shell's own right pane: two stacked pane
        // cards, the menu card in the band's row and the content card below it.
        // The host only says what the drawer shows.
        let mut content = div().size_full().relative().child(self.shell.clone());
        content = self.render_removal(content, cx);
        if self
            .native_close
            .as_ref()
            .is_some_and(native::Closing::awaits_choice)
        {
            let locale = crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            );
            let mut i18n = minipi_i18n::I18n::new(locale);
            use minipi_i18n::message::MessageId;
            content = content.child(minipi_component::dialog::confirmation(
                i18n.tr(
                    MessageId::NoticeStopActiveWorkAndClose,
                    &[("name", minipi_i18n::message::UiValue::Text("MiniPi".into()))],
                ),
                minipi_component::controls::button("window-close-cancel")
                    .label(i18n.tr(MessageId::NoticeCancel, &[]))
                    .on_click(cx.listener(|root, _, _, cx| {
                        root.decide_native_close(false);
                        cx.notify();
                    })),
                minipi_component::controls::button("window-close-confirm")
                    .primary()
                    .label(i18n.tr(MessageId::NoticeStopAndClose, &[]))
                    .on_click(cx.listener(|root, _, _, cx| {
                        root.decide_native_close(true);
                        cx.notify();
                    })),
                cx,
            ));
        }
        if let Some(close) = self.selected.as_ref().and_then(|features| {
            features
                .session_closes
                .iter()
                .find(|close| close.decision && features.dock.is_close_current(&close.request, cx))
        }) {
            let intent = close.intent.clone();
            let cancel_intent = intent.clone();
            let locale = crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            );
            let mut i18n = minipi_i18n::I18n::new(locale);
            use minipi_i18n::message::MessageId;
            let unnamed = i18n.tr(MessageId::AppNewSessionName, &[]);
            let name = close
                .request
                .key()
                .and_then(|key| {
                    self.selected
                        .as_ref()?
                        .sessions
                        .summary(&minipi_domain::SessionId::new(key.id()), cx)
                })
                .map(|summary| summary.display_name_or(&unnamed).to_owned())
                .unwrap_or(unnamed);
            content = content.child(minipi_component::dialog::confirmation(
                i18n.tr(
                    MessageId::NoticeStopActiveWorkAndClose,
                    &[("name", minipi_i18n::message::UiValue::Text(name))],
                ),
                minipi_component::controls::button("session-close-cancel")
                    .label(i18n.tr(MessageId::NoticeCancel, &[]))
                    .on_click(cx.listener(move |root, _, _, cx| {
                        root.decide_session_close(&cancel_intent, false, cx)
                    })),
                minipi_component::controls::button("session-close-confirm")
                    .primary()
                    .label(i18n.tr(MessageId::NoticeStopAndClose, &[]))
                    .on_click(cx.listener(move |root, _, _, cx| {
                        root.decide_session_close(&intent, true, cx)
                    })),
                cx,
            ));
        }
        content
    }
}

/// The concrete resources remain owned by the root; Desktop supplies cleanup
/// for rejected publications without exposing mutable resource internals.
pub trait RootStartupResources:
    crate::client::StartupView
    + crate::client::SessionRegistration
    + crate::client::SessionDiscovery
    + Send
    + 'static
{
    /// Admit registration through the original canonical metadata and writers.
    /// `occupied` is the captured UI catalog, independent of metadata ownership.
    /// Success acknowledges scheduling admission, never physical persistence.
    fn request_id(&self) -> u64;
    fn retire(self, executor: gpui_kit::BackgroundExecutor);
    type Binding: crate::client::SelectedBinding<Self>;
    fn selected_binding(&self) -> Option<(&minipi_domain::workspace::WorkspaceId, &Self::Binding)>;
}

struct DiscoveryOwner<R: 'static> {
    request: Box<dyn crate::client::DiscoveryRequest<R>>,
    scope: std::rc::Rc<()>,
}
impl<R: 'static> Drop for DiscoveryOwner<R> {
    fn drop(&mut self) {
        let _ = self.request.cancel();
    }
}

struct StartupOwner<R: Send + 'static, T: minipi_ui_terminal::runtime::TerminalRuntime = minipi_ui_terminal::runtime::NoTerminalRuntime> {
    resources: Option<R>,
    executor: gpui_kit::BackgroundExecutor,
    retire: fn(R, gpui_kit::BackgroundExecutor),
    terminals: Vec<minipi_ui_terminal::settlement::StartSettlement<T>>,
}

impl<R: Send + 'static, T: minipi_ui_terminal::runtime::TerminalRuntime> Drop
    for StartupOwner<R, T>
{
    fn drop(&mut self) {
        if let Some(resources) = self.resources.take() {
            let guards = std::mem::take(&mut self.terminals);
            if guards.is_empty() {
                (self.retire)(resources, self.executor.clone());
                return;
            }
            for guard in &guards {
                guard.request_close();
            }
            let executor = self.executor.clone();
            let retire = self.retire;
            self.executor
                .spawn(async move {
                    while guards.iter().any(|guard| !guard.cleanup_finished()) {
                        executor.timer(std::time::Duration::from_millis(2)).await;
                    }
                    retire(resources, executor);
                })
                .detach();
        }
    }
}

impl<R: RootStartupResources, T: minipi_ui_terminal::runtime::TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        minipi_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    /// Create at the center root through the selected binding's own intent
    /// path, which revalidates the target before any resource is admitted.
    fn create_selected_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(features) = self.selected.as_ref() else {
            return;
        };
        features.request_new_session(window, cx);
    }

    fn begin_selected_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.discovery = None;
        let Some(scope) = self.selected_scope.clone() else {
            return;
        };
        let Some(resources) = self
            .startup
            .as_ref()
            .and_then(|publication| publication.resources())
            .and_then(|owner| owner.resources.as_ref())
        else {
            return;
        };
        match resources.begin_discovery() {
            Ok(Some(request)) => {
                self.discovery = Some(DiscoveryOwner {
                    request,
                    scope: scope.clone(),
                })
            }
            Ok(None) => return,
            Err(error) => {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
                });
                return;
            }
        }
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let keep_polling = this
                    .update_in(cx, |root, window, cx| {
                        if !root
                            .selected_scope
                            .as_ref()
                            .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
                        {
                            return false;
                        }
                        let Some(owner) = root.discovery.as_mut() else {
                            return false;
                        };
                        if !std::rc::Rc::ptr_eq(&owner.scope, &scope) {
                            return false;
                        }
                        let Some(resources) = root
                            .startup
                            .as_ref()
                            .and_then(|publication| publication.resources())
                            .and_then(|owner| owner.resources.as_ref())
                        else {
                            return root.removal.is_some();
                        };
                        match owner.request.poll(resources) {
                            Ok(None) => true,
                            Ok(Some(readback)) => {
                                root.pending_catalog.push((scope.clone(), readback.catalog));
                                root.pending_eligible
                                    .push((scope.clone(), readback.eligible));
                                root.discovery = None;
                                root.drain_catalog(cx);
                                root.drain_eligible(window, cx);
                                false
                            }
                            Err(error) => {
                                root.discovery = None;
                                root.shell.update(cx, |shell, cx| {
                                    shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
                                });
                                false
                            }
                        }
                    })
                    .unwrap_or(false);
                if !keep_polling {
                    break;
                }
                executor.timer(std::time::Duration::from_millis(2)).await;
            }
        })
        .detach();
    }
    fn material_intent(
        &mut self,
        scope: &std::rc::Rc<()>,
        intent: crate::client::MaterialIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing
            || self.switching
            || !self
                .selected_scope
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, scope))
        {
            return;
        }
        if let crate::client::MaterialIntent::Navigation(intent) = intent {
            if let Some(request) = self.navigation_request {
                request(self, intent, window, cx);
            }
            return;
        }
        if let crate::client::MaterialIntent::NewTerminal { target } = intent {
            if let Err(error) = self.mount_terminal(
                minipi_domain::workspace::WorkspaceTerminalId::new(),
                terminals::Placement::New(target),
                window,
                cx,
            ) {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
                });
            }
            return;
        }
        let result = match intent {
            crate::client::MaterialIntent::NewSession { target } => {
                self.create_session_at(target, window, cx)
            }
            _ => unreachable!(),
        };
        if let Err(error) = result {
            self.shell.update(cx, |shell, cx| {
                shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
            });
        }
    }
    pub(super) fn create_session_at(
        &mut self,
        target: gpui_kit::component::dock::NodeId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(features) = self.selected.as_mut() else {
            return Err("Session creation owner unavailable".into());
        };
        let Some(resources) = self
            .startup
            .as_mut()
            .and_then(|publication| publication.resources_mut())
            .and_then(|owner| owner.resources.as_mut())
        else {
            return Err("Session creation owner unavailable".into());
        };
        if !features.dock.has_target(target, cx) {
            return Err("dock insertion target is retired".into());
        }
        let (workspace, occupied) = {
            let read = features.sessions.read();
            let workspace = read
                .typed_client_scope()
                .ok_or("session scope unavailable")?
                .0
                .clone();
            (
                workspace,
                self.catalog.sessions.keys().cloned().collect::<Vec<_>>(),
            )
        };
        let summary = resources.register_new_session(&workspace, &occupied)?;
        let id = summary.id.clone();
        self.catalog.insert_new(summary.clone());
        features
            .sessions
            .open_retained(summary, None, window, cx)
            .map_err(|error| format!("Could not open session: {error:?}"))?;
        features.open_session(&id, Some(target), window, cx)?;
        Ok(())
    }
    pub fn begin_startup<S: crate::ports::StartupPort<Resources = R>>(
        &mut self,
        request_id: u64,
        startup: S,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.removal.is_some() {
            return;
        }
        self.switching = false;
        self.navigation_owner = std::rc::Rc::new(());
        self.navigation_subscription = None;
        self.queued_navigation = None;
        self.residents.clear();
        self.restore_selected_terminals = Some(Self::restore_terminals);
        self.create_selected = Some(Self::create_selected_session);
        self.native_create_at = Some(Self::create_session_at);
        self.selected_scope = None;
        self.discovery = None;
        self.startup.take();
        self.terminals = Default::default();
        self.terminal_active = None;
        self.terminal_closes.clear();
        self.selected = None;
        self.startup = Some(crate::startup::StartupPublication::pending(request_id));
        let executor = cx.background_executor().clone();
        let cleanup_executor = executor.clone();
        let resolve = executor.spawn(async move {
            let resources = startup.into_future(request_id).await;
            let syntax = resources.syntax_resource_directory().map(|directory| {
                minipi_ui_syntax::ResourceRegistry::bundled().map(|registry| (registry, directory))
            });
            (
                StartupOwner {
                    resources: Some(resources),
                    executor: cleanup_executor,
                    retire: R::retire,
                    terminals: Vec::new(),
                },
                syntax,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let (resources, syntax) = resolve.await;
            let mut resources = Some(resources);
            let _ = this.update_in(cx, |view, window, cx| {
                let resolved = resources.take().expect("single startup delivery");
                let id = resolved.resources.as_ref().unwrap().request_id();
                if view.switching || id != request_id {
                    return;
                }
                let Some(publication) = view.startup.as_mut() else {
                    return;
                };
                match publication.publish(request_id, resolved) {
                    Ok(()) => {
                        let loaded = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap()
                            .preferences()
                            .clone();
                        view.adopt_startup_preferences(&loaded, cx);
                        match syntax {
                            Some(Ok((registry, directory))) => {
                                use gpui_kit::AppContext as _;
                                let resources = cx.new(|cx| {
                                    minipi_ui_syntax::SyntaxResources::new(
                                        registry, directory, window, cx,
                                    )
                                });
                                view.settings.update(cx, |settings, cx| {
                                    settings.set_resources(resources.clone(), cx)
                                });
                                view.syntax_resources = Some(resources);
                                view.refresh_files_syntax(window, cx);
                            }
                            Some(Err(error)) => view.shell.update(cx, |shell, cx| {
                                shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
                            }),
                            None => {}
                        }
                        let _resources = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap();
                        if view.navigation_request.is_some() {
                            view.install_navigator(window, cx);
                        }
                        let resources = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap();
                        if let Some((workspace, binding)) = resources.selected_binding() {
                            if let Some(restored) = resources.restored_workspace(workspace) {
                                let panels = minipi_ui_shell::ShellPanelPreferences {
                                    session_width: restored.layout.session_width,
                                    session_visible: restored.layout.session_visible,
                                    workspace_width: restored.layout.files_width,
                                    workspace_visible: restored.layout.files_visible,
                                };
                                view.shell.update(cx, |shell, cx| {
                                    shell.adopt_panel_preferences(panels, cx)
                                });
                            }
                            let scope = std::rc::Rc::new(());
                            let captured = scope.clone();
                            let weak = cx.weak_entity();
                            let callbacks = crate::client::MaterialCallbacks(std::rc::Rc::new(
                                move |intent, window, cx| {
                                    let _ = weak.update(cx, |root, cx| {
                                        root.material_intent(&captured, intent, window, cx)
                                    });
                                },
                            ));
                            let catalog = Self::catalog_sink(scope.clone(), cx);
                            match binding.construct_selected(
                                resources,
                                resources.restored_workspace(workspace),
                                callbacks,
                                catalog,
                                window,
                                cx,
                            ) {
                                Ok(mut features) => {
                                    view.configure_feature_syntax(
                                        &mut features,
                                        binding.workspace_root(),
                                        window,
                                        cx,
                                    );
                                    // The navigator belongs to the window, independently of this
                                    // scope.
                                    if view.navigation_request.is_some() {
                                        features.navigation_subscription.take();
                                        if let Some(nav) = &view.navigator {
                                            features.navigator = nav.clone().into();
                                        }
                                    } else {
                                        view.navigator = features.navigator.clone().downcast().ok();
                                        if let Some(subscription) =
                                            features.navigation_subscription.take()
                                        {
                                            view._subscriptions.push(subscription);
                                        }
                                    }
                                    let initial_seeds = resources
                                        .restored_workspace(workspace)
                                        .map(|saved| saved.sessions.clone())
                                        .unwrap_or_default();
                                    let slots = minipi_ui_shell::ShellSlots {
                                        navigator: features.navigator.clone(),
                                        center: features.dock.mount_surface(),
                                        workspace: Some(features.files.mount()),
                                    };
                                    view.shell.update(cx, |shell, cx| {
                                        shell.hydrate_slots(slots, cx);
                                        shell.set_center_tabs(None, cx);
                                    });
                                    view.selected = Some(features);
                                    view.catalog = minipi_domain::SessionCatalog::default();
                                    view.unowned_sessions.clear();
                                    view.pending_eligible.push((scope.clone(), initial_seeds));
                                    view.selected_scope = Some(scope);
                                    view.restore_terminals(window, cx);
                                    view.drain_eligible(window, cx);
                                    view.begin_selected_discovery(window, cx);
                                }
                                Err(error) => view.shell.update(cx, |shell, cx| {
                                    shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
                                }),
                            }
                        }
                        cx.notify();
                    }
                    Err(stale) => drop(stale),
                }
            });
            if let Some(resources) = resources {
                drop(resources);
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests;
