//! Terminal admission and settlement stay with the original resource owners.
use gpui_kit::{AppContext as _, Context, Window};
use octarium_domain::workspace::WorkspaceTerminalId;
use octarium_ui_framework::{CloseRequest, PanelRegistration, RestoreRequest};
use octarium_ui_terminal::{
    TerminalPanel,
    runtime::{TerminalFactory as _, TerminalRuntime},
};

use super::{AppView, RootStartupResources};
use crate::client::SelectedBinding as _;

pub(super) enum Placement {
    New(gpui_kit::component::dock::NodeId),
    Saved(Box<RestoreRequest>),
}

pub(crate) struct TerminalClose<T: TerminalRuntime> {
    pub request: Option<CloseRequest>,
    pub registration: PanelRegistration,
    pub settlement: octarium_ui_terminal::settlement::StartSettlement<T>,
}

impl<R: Send + 'static, T: TerminalRuntime> AppView<R, T> {
    /// Poll the active workspace's retained terminals and let an observed shell
    /// exit claim the tab's ordinary owner close. The dock request is admitted
    /// once per panel; the registry keeps the panel until physical cleanup ends.
    pub(super) fn poll_terminals(&mut self, cx: &mut Context<Self>) {
        for workspace in self.terminals.restore_changes(cx) {
            let scope = self
                .selected
                .as_ref()
                .filter(|features| {
                    features
                        .sessions
                        .read()
                        .typed_client_scope()
                        .is_some_and(|(key, _)| key.workspace == workspace)
                })
                .and(self.selected_scope.clone())
                .or_else(|| {
                    self.residents
                        .get(&workspace)
                        .map(|resident| resident.scope.clone())
                });
            if let (Some(scope), Some(persist)) = (scope, self.persist_session_scope)
                && persist(self, &scope, cx)
            {
                self.terminals.acknowledge_restore_capture(&workspace, cx);
            } else {
                self.terminals.defer_restore_capture(&workspace);
            }
        }
        let Some(active) = self.terminal_active.clone() else {
            return;
        };
        self.terminals.poll(&active, cx);
        if self.closing || self.switching {
            return;
        }
        let exited = self.terminals.exited(&active, cx);
        if exited.is_empty() {
            return;
        }
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        for id in exited {
            let Ok(key) = octarium_ui_terminal::terminal_key(features.dock.registry().scope(), &id)
            else {
                continue;
            };
            let Some(registration) = features.registrations.get(&key).cloned() else {
                continue;
            };
            if let Some(request) = features.dock.request_close(&registration, cx) {
                features
                    .close_requests
                    .lock()
                    .expect("close queue")
                    .push(request);
            }
        }
    }
}

impl<R: RootStartupResources, T: TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        octarium_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    pub(super) fn mount_terminal(
        &mut self,
        id: WorkspaceTerminalId,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.mount_terminal_agent(id, placement, None, window, cx)
    }

    pub(super) fn mount_terminal_agent(
        &mut self,
        id: WorkspaceTerminalId,
        placement: Placement,
        agent: Option<octarium_api::terminal_agents::TerminalAgentKind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.terminals.admits_launch(self.closing, self.switching) {
            return Err("terminal launch unavailable during close or switch".into());
        }
        let features = self
            .selected
            .as_mut()
            .ok_or("workspace views unavailable")?;
        match &placement {
            Placement::New(target) if !features.dock.has_target(*target, cx) => {
                return Err("dock insertion target is retired".into());
            }
            Placement::Saved(request) if !features.dock.can_complete_restore(request, cx) => {
                return Ok(());
            }
            _ => {}
        }
        let key = octarium_ui_terminal::terminal_key(features.dock.registry().scope(), &id)?;
        if self
            .terminal_closes
            .iter()
            .any(|close| close.registration.key() == &key)
        {
            return Err("terminal is still settling its original close".into());
        }
        let owner = self
            .startup
            .as_mut()
            .and_then(|publication| publication.resources_mut())
            .ok_or("workspace resources unavailable")?;
        let resources = owner
            .resources
            .as_ref()
            .ok_or("workspace resources unavailable")?;
        let (workspace, binding) = resources
            .selected_binding()
            .ok_or("workspace binding unavailable")?;
        let workspace = workspace.clone();
        if !features
            .sessions
            .read()
            .typed_client_scope()
            .is_some_and(|(key, _)| key.workspace == workspace)
        {
            return Err("workspace presentation disagrees with the current acquisition".into());
        }
        let saved = match &placement {
            Placement::Saved(request) => {
                use octarium_domain::workspace::{
                    DecodedPanelPayload, WorkspacePanelPayload, decode_panel_payload,
                };
                let gpui_kit::component::dock::PanelInfo::Panel(payload) =
                    &request.saved_leaf().info
                else {
                    return Err("invalid saved terminal leaf".into());
                };
                match decode_panel_payload(payload).map_err(|e| e.to_string())? {
                    DecodedPanelPayload::Known(WorkspacePanelPayload::ManagedTerminal {
                        id: saved_id,
                        restore,
                    }) if saved_id == id => Some(restore),
                    DecodedPanelPayload::Known(WorkspacePanelPayload::Terminal(saved_id))
                        if saved_id == id =>
                    {
                        None
                    }
                    _ => return Err("saved terminal identity disagrees with its dock slot".into()),
                }
            }
            Placement::New(_) => None,
        };
        let managed = saved
            .clone()
            .or_else(|| agent.map(octarium_api::terminal_agents::TerminalAgentRestore::new));
        let is_managed = managed.is_some();
        let saved_leaf = match &placement {
            Placement::Saved(request) if is_managed => Some(request.saved_leaf().clone()),
            _ => None,
        };
        let guards = &mut owner.terminals;
        let mut admitted_new = false;
        let panel = self
            .terminals
            .get_or_try_insert_with(workspace.clone(), id.clone(), || {
                let factory = binding.terminal_factory(resources, &id)?;
                let factory = match saved {
                    Some(restore) => factory.with_restore(restore)?,
                    None => match agent {
                        Some(kind) => factory.with_agent(kind)?,
                        None => factory,
                    },
                };
                let root = binding.workspace_root().to_path_buf();
                let panel = cx.new(|cx| {
                    let mut panel = match managed {
                        Some(restore) => TerminalPanel::new_managed(
                            id.clone(),
                            root,
                            factory,
                            restore,
                            window,
                            cx,
                        ),
                        None => TerminalPanel::new(id.clone(), root, factory, window, cx),
                    };
                    if let Some(leaf) = saved_leaf {
                        panel.preserve_saved_leaf(leaf);
                    }
                    panel
                });
                // The startup owner retains this admitted obligation even if the UI
                // continuation or subsequent exact-slot adoption is lost.
                guards.push(panel.read(cx).settlement());
                admitted_new = true;
                Ok::<_, String>(panel)
            })?;
        self.terminal_active = Some(workspace.clone());
        let registration = match features.registrations.get(&key) {
            Some(registration) => registration.clone(),
            None => octarium_ui_terminal::terminal_registration(
                key.scope(),
                &id,
                panel.clone(),
                features.close_label(),
            )?,
        };
        let result = match placement {
            Placement::New(target) => features
                .dock
                .open_at(registration.clone(), target, window, cx)
                .map(|_| ()),
            Placement::Saved(request) => features
                .dock
                .complete_restore(&request, registration.clone(), window, cx)
                .map_err(|_| "terminal restoration target was retired".into()),
        };
        if let Err(error) = result {
            // A failed duplicate open owns no new launch and cannot close the
            // retained resource. Only settle work admitted by this attempt.
            if admitted_new {
                let settlement = panel.read(cx).settlement();
                self.terminals.close(&workspace, &id, cx);
                self.terminal_closes.push(TerminalClose {
                    request: None,
                    registration,
                    settlement,
                });
            }
            return Err(error);
        }
        features.registrations.entry(key).or_insert(registration);
        if is_managed
            && let (Some(scope), Some(persist)) =
                (self.selected_scope.clone(), self.persist_session_scope)
            && persist(self, &scope, cx)
        {
            self.terminals.acknowledge_restore_capture(&workspace, cx);
        }
        cx.notify();
        Ok(())
    }

    pub(super) fn restore_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing || self.switching {
            return;
        }
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        let requests = std::mem::take(&mut *features.restores.lock().expect("restore queue"));
        let mut pending = Vec::new();
        for request in requests {
            if request.key().kind().as_str() != "terminal" {
                pending.push(request);
                continue;
            }
            let Some(features) = self.selected.as_ref() else {
                break;
            };
            if !features.dock.is_restore_current(&request, cx) {
                continue;
            }
            if !features.dock.can_complete_restore(&request, cx) {
                pending.push(request);
                continue;
            }
            match WorkspaceTerminalId::parse(request.key().id()) {
                Ok(id) => {
                    if let Err(error) = self.mount_terminal(
                        id,
                        Placement::Saved(Box::new(request.clone())),
                        window,
                        cx,
                    ) {
                        if let Some(features) = self.selected.as_mut() {
                            features.dock.fail_restore(&request, error.clone(), cx);
                        }
                        self.shell.update(cx, |shell, cx| {
                            shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                        });
                    }
                }
                Err(error) => {
                    if let Some(features) = self.selected.as_mut() {
                        features.dock.fail_restore(&request, error.to_string(), cx);
                    }
                }
            }
        }
        if let Some(features) = &self.selected {
            features
                .restores
                .lock()
                .expect("restore queue")
                .extend(pending);
        }
    }
}
