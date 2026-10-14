use crate::{
    domain::workspace::{WorkspaceId, WorkspaceTabKey, WorkspaceTerminalId},
    i18n::message::{MessageId, UiValue},
    ui::app::AppView,
};
use gpui_kit::{AppContext as _, Context, Entity, Window};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub(in crate::ui) mod panel;

/// Survives replacement of the selected dock, FilesSurface and SessionController.
#[derive(Default)]
pub(in crate::ui) struct TerminalUiState {
    pub(super) panels: HashMap<(WorkspaceId, WorkspaceTerminalId), Entity<panel::TerminalPanel>>,
    retiring: Vec<Entity<panel::TerminalPanel>>,
    #[cfg(test)]
    launch_environment: Option<minipi_backend::terminal::LoginEnvironment>,
    shutdown_started: bool,
    shutdown_ready: bool,
}

impl AppView {
    pub(in crate::ui) fn create_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_closing()
            || self.terminal_ui.shutdown_started
            || self.workspace_switch_committing()
        {
            return;
        }
        self.mount_terminal(WorkspaceTerminalId::new(), true, window, cx);
    }

    pub(in crate::ui) fn restore_terminal_panel(
        &mut self,
        id: WorkspaceTerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mount_terminal(id, false, window, cx);
    }

    fn mount_terminal(
        &mut self,
        id: WorkspaceTerminalId,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(workspace), Some(root)) = (
            self.saved.metadata.active_workspace.clone(),
            self.workspace.workspace_root.clone(),
        ) else {
            return;
        };
        if self.workspace.workspace_dock.is_none() || self.terminal_ui.shutdown_started {
            return;
        }
        let restore_focus = !select
            && self
                .workspace
                .workspace_dock
                .as_ref()
                .is_some_and(|dock| dock.terminal_slots(cx).get(&id) == Some(&true));
        #[cfg(test)]
        let environment = self.terminal_ui.launch_environment.clone();
        let panel = self
            .terminal_ui
            .panels
            .entry((workspace, id.clone()))
            .or_insert_with(|| {
                #[cfg(test)]
                if let Some(environment) = environment {
                    return cx.new(|cx| {
                        panel::TerminalPanel::new_for_test(
                            id.clone(),
                            root,
                            environment,
                            window,
                            cx,
                        )
                    });
                }
                cx.new(|cx| panel::TerminalPanel::new(id.clone(), root, window, cx))
            })
            .clone();
        let key = WorkspaceTabKey::terminal(id);
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.add_terminal(key.clone(), panel, window, cx);
        }
        if select {
            if let Some(dock) = self.workspace.workspace_dock.as_ref() {
                dock.select(&key, window, cx);
            }
            self.persist_workspace_tab_layout(cx);
        } else if restore_focus && let Some(dock) = self.workspace.workspace_dock.as_ref() {
            dock.select(&key, window, cx);
        }
        cx.notify();
    }

    pub(in crate::ui) fn close_terminal(
        &mut self,
        id: &WorkspaceTerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        if let Some(panel) = self.terminal_ui.panels.remove(&(workspace, id.clone())) {
            panel.update(cx, |panel, _| panel.request_close());
            self.terminal_ui.retiring.push(panel);
        }
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.remove(&WorkspaceTabKey::terminal(id.clone()), window, cx);
        }
        self.persist_workspace_tab_layout(cx);
        cx.notify();
    }

    pub(in crate::ui) fn poll_terminals(&mut self, cx: &mut Context<Self>) -> bool {
        if self.terminal_ui.panels.is_empty() {
            self.terminal_ui
                .retiring
                .retain(|panel| !panel.read(cx).cleanup_finished());
            return false;
        }
        // Registry removal is an explicit resource close, including hidden workspaces.
        let active = self.saved.metadata.active_workspace.as_ref();
        let mounted = self
            .workspace
            .workspace_dock
            .as_ref()
            .map(|dock| dock.terminal_slots(cx));
        let mut closed = Vec::new();
        let retiring = &mut self.terminal_ui.retiring;
        self.terminal_ui.panels.retain(|(workspace, id), panel| {
            let detached = active == Some(workspace)
                && mounted
                    .as_ref()
                    .is_some_and(|slots| !slots.contains_key(id));
            if self.saved.metadata.workspaces.contains_key(workspace) && !detached {
                return true;
            }
            panel.update(cx, |panel, _| panel.request_close());
            retiring.push(panel.clone());
            if detached {
                closed.push(id.clone());
            }
            false
        });
        if let Some(dock) = &mut self.workspace.workspace_dock {
            for id in &closed {
                dock.forget_closed_terminal(id);
            }
        }
        if !closed.is_empty() {
            self.persist_workspace_tab_layout(cx);
        }
        self.terminal_ui
            .retiring
            .retain(|panel| !panel.read(cx).cleanup_finished());
        let mut changed = false;
        for ((workspace, _), panel) in &self.terminal_ui.panels {
            if self.saved.metadata.active_workspace.as_ref() == Some(workspace) {
                changed |= panel.update(cx, |panel, cx| panel.poll(cx));
            }
        }
        changed
    }

    /// Resolve existing file/session decisions first, then stop every workspace's PTY.
    pub(in crate::ui) fn defer_close_for_terminals(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.terminal_ui.panels.is_empty() && self.terminal_ui.retiring.is_empty()
            || self.terminal_ui.shutdown_ready
        {
            return false;
        }
        if self.terminal_ui.shutdown_started {
            return true;
        }
        self.terminal_ui.shutdown_started = true;
        let starts: Vec<_> = self
            .terminal_ui
            .panels
            .values()
            .chain(self.terminal_ui.retiring.iter())
            .filter_map(|panel| {
                panel.update(cx, |panel, _| {
                    panel.request_close();
                    panel.take_start_task()
                })
            })
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            // A shell still being composed must also be owned and stopped before exit.
            for start in starts {
                start.await;
            }
            let Ok(runtimes) = this.update_in(cx, |view, _, cx| {
                view.terminal_ui
                    .panels
                    .values()
                    .chain(view.terminal_ui.retiring.iter())
                    .filter_map(|panel| panel.read(cx).runtime().cloned())
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let deadline = Instant::now() + Duration::from_secs(3);
                    let mut failures = Vec::new();
                    for runtime in runtimes {
                        if let Err(error) = runtime.shutdown_until(deadline) {
                            failures.push(error);
                        }
                    }
                    failures
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if result.is_empty() {
                    view.terminal_ui.shutdown_ready = true;
                    view.begin_close_persistence(window, cx);
                } else {
                    let message = view.locale.i18n.tr(
                        MessageId::TerminalFailed,
                        &[("reason", UiValue::Text(result.join("; ")))],
                    );
                    view.shell.push_banner(message);
                    cx.notify();
                }
            });
        })
        .detach();
        true
    }
}

#[cfg(test)]
mod tests;
