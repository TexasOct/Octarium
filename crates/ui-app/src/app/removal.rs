//! Confirmed navigation removal retains the original bundle through settlement.
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use gpui_kit::{Context, Div, ParentElement as _, Window, component::button::ButtonVariants as _};
use octarium_i18n::message::UiValue;
use octarium_ui_terminal::runtime::TerminalRuntime;
use octarium_ui_workspace::navigation::{NavigationIntent, ProjectRow, WorkspaceRow};

use super::{AppView, StartupOwner, native};
use crate::client::{NativeWindowResources, NavigationRemoval, NavigationRemovalFailure};

enum Phase<R: Send + 'static, T: TerminalRuntime> {
    Failed,
    Decision(Option<bool>),
    Preparing(Option<Box<native::Work>>),
    Running(mpsc::Receiver<(StartupOwner<R, T>, Result<(), NavigationRemovalFailure>)>),
}
pub(super) struct Removal<R: Send + 'static, T: TerminalRuntime> {
    request: NavigationRemoval,
    log_context: octarium_logging::LogContext,
    started: Instant,
    selected: bool,
    message: String,
    label: String,
    phase: Phase<R, T>,
    retained_work: Option<Box<native::Work>>,
}
impl<R: Send + 'static, T: TerminalRuntime> Removal<R, T> {
    #[cfg(test)]
    pub(super) fn logging_origin(&self) -> (&octarium_logging::LogContext, Instant) {
        (&self.log_context, self.started)
    }
    #[cfg(test)]
    pub(super) fn failed(&self) -> bool {
        matches!(self.phase, Phase::Failed)
    }
}

impl<R: Send + 'static, T: TerminalRuntime> AppView<R, T> {
    pub(super) fn render_removal(&mut self, content: Div, cx: &mut Context<Self>) -> Div {
        let Some(removal) = &self.removal else {
            return content;
        };
        if !matches!(removal.phase, Phase::Decision(None)) {
            return content;
        }
        let mut i18n = octarium_i18n::I18n::new(crate::hosting::preference_locale(
            self.settings.read(cx).preferences(),
            self.system_locale.as_ref(),
        ));
        content.child(octarium_component::dialog::confirmation(
            removal.message.clone(),
            octarium_component::controls::button("navigation-remove-cancel")
                .label(i18n.tr(octarium_i18n::message::MessageId::NoticeCancel, &[]))
                .on_click(cx.listener(|root, _, _, cx| {
                    root.decide_removal(false);
                    cx.notify();
                })),
            octarium_component::controls::button("navigation-remove-confirm")
                .danger()
                .label(removal.label.clone())
                .on_click(cx.listener(|root, _, _, cx| {
                    root.decide_removal(true);
                    cx.notify();
                })),
            cx,
        ))
    }
    fn decide_removal(&mut self, accept: bool) {
        if let Some(Removal {
            phase: Phase::Decision(choice),
            ..
        }) = &mut self.removal
        {
            *choice = Some(accept);
        }
    }
}

impl<R: NativeWindowResources, T: TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        octarium_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    pub(super) fn request_removal(&mut self, intent: NavigationIntent, cx: &mut Context<Self>) {
        if self.closing || self.switching || self.removal.is_some() || self.native_close.is_some() {
            return;
        }
        let Some(resources) = self
            .startup
            .as_ref()
            .and_then(|s| s.resources())
            .and_then(|s| s.resources.as_ref())
        else {
            return;
        };
        let view = resources.workspaces();
        let mut request = match intent {
            NavigationIntent::RemoveWorkspace(id) => NavigationRemoval {
                authority: None,
                workspaces: view
                    .workspaces
                    .iter()
                    .filter(|w| w.id == id)
                    .cloned()
                    .collect(),
                project: None,
            },
            NavigationIntent::RemoveProject(id) => NavigationRemoval {
                authority: None,
                workspaces: view
                    .workspaces
                    .iter()
                    .filter(|w| w.project_id == id)
                    .cloned()
                    .collect(),
                project: view.projects.iter().find(|p| p.id == id).cloned(),
            },
            _ => return,
        };
        if request.workspaces.is_empty() && request.project.is_none() {
            return;
        }
        if let Err(error) = resources.capture_navigation_removal(&mut request) {
            self.shell.update(cx, |shell, cx| {
                shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
            });
            return;
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|f| !f.session_closes.is_empty())
            || self
                .residents
                .values()
                .any(|r| !r.features.session_closes.is_empty())
            || !self.terminal_closes.is_empty()
        {
            return;
        }
        let selected = resources
            .selected_binding()
            .is_some_and(|(id, _)| request.workspaces.iter().any(|w| &w.id == id));
        let mut i18n = octarium_i18n::I18n::new(crate::hosting::preference_locale(
            self.settings.read(cx).preferences(),
            self.system_locale.as_ref(),
        ));
        use octarium_i18n::message::MessageId;
        let (message, label) = if let Some(project) = &request.project {
            (
                i18n.tr(
                    MessageId::NavigatorRemoveProjectConfirm,
                    &[("project", UiValue::Text(project.display_name.clone()))],
                ),
                i18n.tr(MessageId::NavigatorRemoveProject, &[]),
            )
        } else {
            (
                i18n.tr(
                    MessageId::NavigatorRemoveWorkspaceConfirm,
                    &[(
                        "workspace",
                        UiValue::Text(request.workspaces[0].name.clone()),
                    )],
                ),
                i18n.tr(MessageId::NavigatorRemoveWorkspace, &[]),
            )
        };
        let log_context = self.evidence.operation();
        self.removal = Some(Removal {
            log_context,
            started: Instant::now(),
            retained_work: None,
            request,
            selected,
            message,
            label,
            phase: Phase::Decision(None),
        });
        self.set_closing(true, cx);
    }

    pub(super) fn poll_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut removal) = self.removal.take() else {
            return;
        };
        let mut background_uncertain = false;
        let result = (|| -> Result<bool, String> {
            match &mut removal.phase {
                Phase::Failed => {}
                Phase::Decision(None) => {}
                Phase::Decision(Some(false)) => {
                    self.evidence.emit(
                        &crate::instrumentation::REMOVAL_CANCELLED,
                        &removal.log_context,
                        Some(removal.started.elapsed()),
                        false,
                    );
                    self.set_closing(false, cx);
                    return Ok(true);
                }
                Phase::Decision(Some(true)) => {
                    if removal.selected {
                        self.discovery = None;
                    }
                    let work = if removal.selected
                        || removal
                            .request
                            .workspaces
                            .iter()
                            .any(|w| self.residents.contains_key(&w.id))
                    {
                        Some(Box::new(self.prepare_native_scopes(
                            Some(&removal.request.workspaces),
                            window,
                            cx,
                        )?))
                    } else {
                        None
                    };
                    removal.phase = Phase::Preparing(work);
                }
                Phase::Preparing(work) => {
                    if let Some(work) = work {
                        self.drive_native_close(work, window, cx)
                            .map_err(|(e, _)| e)?;
                        if !work.committed || !self.native_sessions_complete(&work.keys) {
                            return Ok(false);
                        }
                        work.release_files(window, cx)?;
                    }
                    let deadline = work
                        .as_ref()
                        .map(|w| w.deadline)
                        .unwrap_or_else(|| Instant::now() + Duration::from_secs(30));
                    let owner = self
                        .startup
                        .as_mut()
                        .and_then(|s| s.resources_mut())
                        .ok_or("startup owner unavailable")?;
                    let resources = owner
                        .resources
                        .take()
                        .ok_or("startup resources unavailable")?;
                    let executor = cx.background_executor().clone();
                    let mut bundle = StartupOwner {
                        resources: Some(resources),
                        executor: executor.clone(),
                        retire: R::retire,
                        terminals: Vec::new(),
                    };
                    let mut guards = Vec::new();
                    for workspace in &removal.request.workspaces {
                        let features = self
                            .selected
                            .as_ref()
                            .filter(|f| {
                                f.sessions
                                    .read()
                                    .typed_client_scope()
                                    .is_some_and(|(key, _)| key.workspace == workspace.id)
                            })
                            .or_else(|| self.residents.get(&workspace.id).map(|r| &r.features));
                        if let Some(features) = features {
                            for key in features
                                .registrations
                                .keys()
                                .filter(|key| key.kind().as_str() == "terminal")
                            {
                                if let Ok(id) =
                                    octarium_domain::workspace::WorkspaceTerminalId::parse(key.id())
                                    && let Some(panel) = self.terminals.get(&workspace.id, &id)
                                {
                                    guards.push(panel.read(cx).settlement());
                                }
                            }
                        }
                    }
                    let request = removal.request.clone();
                    let removal_scope = self.evidence.logger.as_ref().map(|logger| {
                        octarium_logging::LogScope::new(logger.clone(), removal.log_context.clone())
                            .with_start(removal.started)
                    });
                    let (send, receive) = mpsc::channel();
                    executor
                        .spawn(async move {
                            for guard in &guards {
                                guard.request_close();
                            }
                            let result = (|| {
                                for guard in &guards {
                                    guard
                                        .shutdown_until(deadline)
                                        .map_err(NavigationRemovalFailure::before_effect)?;
                                }
                                let resources =
                                    bundle.resources.as_mut().expect("retained original bundle");
                                resources.cancel_close_admission();
                                let mut remove = || resources.remove_navigation(&request, deadline);
                                if let Some(scope) = removal_scope {
                                    scope.run(remove)
                                } else {
                                    remove()
                                }
                            })();
                            bundle.terminals = guards;
                            // SendError drops StartupOwner, which retires the original resources.
                            let _ = send.send((bundle, result));
                        })
                        .detach();
                    removal.retained_work = work.take();
                    removal.phase = Phase::Running(receive);
                }
                Phase::Running(receive) => match receive.try_recv() {
                    Ok((mut bundle, result)) => {
                        let owner = self
                            .startup
                            .as_mut()
                            .and_then(|s| s.resources_mut())
                            .ok_or("original startup owner disappeared")?;
                        if owner.resources.is_some() {
                            return Err("original startup resources replaced".into());
                        }
                        owner.resources = bundle.resources.take();
                        if let Err(failure) = result {
                            background_uncertain = failure.effect_uncertain;
                            return Err(failure.error);
                        }
                        let view = owner.resources.as_ref().unwrap().workspaces();
                        let rows = view
                            .navigation
                            .project_order
                            .iter()
                            .filter_map(|id| view.projects.iter().find(|p| &p.id == id))
                            .map(|project| ProjectRow {
                                id: project.id.clone(),
                                display_name: project.display_name.clone(),
                                workspaces: view
                                    .navigation
                                    .workspace_order
                                    .iter()
                                    .filter_map(|id| {
                                        view.workspaces
                                            .iter()
                                            .find(|w| &w.id == id && w.project_id == project.id)
                                    })
                                    .map(|w| WorkspaceRow {
                                        id: w.id.clone(),
                                        name: w.name.clone(),
                                    })
                                    .collect(),
                            })
                            .collect();
                        let active = view.navigation.active_workspace.clone();
                        if let Some(navigator) = &self.navigator {
                            navigator.update(cx, |nav, cx| nav.hydrate(rows, active, cx));
                        }
                        for workspace in &removal.request.workspaces {
                            self.residents.remove(&workspace.id);
                        }
                        if removal.selected {
                            if let Some(features) = &mut self.selected {
                                features.subagents.hide_presentations(cx);
                            }
                            self.selected = None;
                            self.selected_scope = None;
                            if self.residents.is_empty() {
                                self.terminals = Default::default();
                            }
                            self.terminal_active = None;
                            self.catalog = Default::default();
                            self.unowned_sessions.clear();
                            self.pending_eligible.clear();
                            self.pending_catalog.clear();
                            let center = super::navigation::EmptyWorkspace::new(cx).into();
                            if let Some(navigator) = &self.navigator {
                                self.shell.update(cx, |shell, cx| {
                                    shell.set_subagents_drawer(None, cx);
                                    shell.set_subagents_launcher(None, cx);
                                    shell.hydrate_slots(
                                        octarium_ui_shell::ShellSlots {
                                            navigator: navigator.clone().into(),
                                            center,
                                            workspace: None,
                                        },
                                        cx,
                                    );
                                });
                            }
                        }
                        let removed: std::collections::HashSet<_> = removal
                            .request
                            .workspaces
                            .iter()
                            .map(|w| w.id.clone())
                            .collect();
                        if let Some(active) = self
                            .terminal_active
                            .clone()
                            .or_else(|| removal.request.workspaces.first().map(|w| w.id.clone()))
                        {
                            self.terminals
                                .reconcile(&active, |id| !removed.contains(id), None, cx);
                        }
                        self.set_closing(false, cx);
                        return Ok(true);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        background_uncertain = true;
                        return Err("workspace removal disconnected".into());
                    }
                },
            }
            Ok(false)
        })();
        match result {
            Ok(true) => {}
            Ok(false) => self.removal = Some(removal),
            Err(error) => {
                // A committed release or uncertain write must not be replayed
                // by clicking the same menu again with a fresh deadline.
                let irreversible = background_uncertain
                    || removal
                        .retained_work
                        .as_ref()
                        .is_some_and(|work| work.committed)
                    || matches!(&removal.phase, Phase::Preparing(Some(work)) if work.committed);
                if irreversible {
                    if let Phase::Preparing(work) = &mut removal.phase {
                        removal.retained_work = work.take();
                    }
                    removal.phase = Phase::Failed;
                    self.removal = Some(removal);
                    self.shell.update(cx, |shell, cx| {
                        shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                    });
                    // Match native close: keep the original admission closed
                    // after commit and retain captures through uncertain settlement.
                    return;
                }
                for features in self
                    .selected
                    .iter()
                    .chain(self.residents.values().map(|r| &r.features))
                {
                    let ids = features.sessions.read().open_ids();
                    for id in ids {
                        features.sessions.withdraw_native_preparation(&id, cx);
                    }
                }
                if let Some(resources) = self
                    .startup
                    .as_mut()
                    .and_then(|s| s.resources_mut())
                    .and_then(|s| s.resources.as_mut())
                {
                    resources.cancel_close_admission();
                }
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                });
                self.set_closing(false, cx);
            }
        }
    }
}
