//! Close confirmation policy, state assessment, and prompt injection for tabs, panes, and windows.
use std::rc::Rc;

use octarium_i18n::message::{MessageId, UiText};

use super::queue::ClosePhase;
use crate::nsh::window::{ViewState, pane::item::PaneItem};

pub(crate) use octarium_ui_surface::window::close::{ClosePrompt, ClosePromptItem};

/// Whether a close target may proceed immediately or requires user confirmation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CloseRequirement {
    Direct,
    /// Start without consent, but supply resource-specific copy if the actor
    /// later requests a decision or cannot confirm closure.
    DirectWithPrompt(ClosePrompt),
    Confirm(ClosePrompt),
}

/// Origin of a window-level close request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowCloseKind {
    CloseWindow,
    /// Close the client only: the local service and its terminals keep running.
    QuitApp,
    /// Quit the client and stop the local service it launched.
    QuitService,
}

/// Pending window-level close decision presented by the global confirmation dialog.
#[derive(Clone)]
pub(crate) struct WindowCloseRequest {
    pub(crate) id: u64,
    pub(crate) prompt: ClosePrompt,
    pub(crate) on_confirm: Rc<dyn Fn()>,
    pub(crate) on_cancel: Rc<dyn Fn()>,
}

impl PartialEq for WindowCloseRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.prompt == other.prompt
    }
}

/// A close target owns consent, not admission or settlement.
pub(crate) trait ClosePolicy {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement;
}

fn map_kind(kind: octarium_ui_surface::window::close::CloseKind) -> CloseRequirement {
    use octarium_ui_surface::window::close::CloseKind;
    match kind {
        CloseKind::Direct => CloseRequirement::Direct,
        CloseKind::Confirm(prompt) => CloseRequirement::Confirm(prompt),
        CloseKind::Decide(prompt) => CloseRequirement::DirectWithPrompt(prompt),
    }
}

fn file_label(state: &ViewState) -> Option<octarium_ui_files::view::editor::FileTabLabel> {
    state
        .model
        .with_untracked(|model| model.selected.clone())
        .and_then(|workspace| state.file_editor(&workspace))
        .and_then(|editor| octarium_ui_files::view::editor::file_tab_label(&editor.view()))
}

/// The window supplies facts; the tab that owns the resource decides whether
/// consent is needed and with which copy.
fn leaf_requirement(state: &ViewState, item: &PaneItem) -> CloseRequirement {
    let copy = state.shell_copy();
    match item {
        PaneItem::Session(key) => {
            let saved = state.saved_session_tab_labels.get_untracked();
            let cached = saved
                .as_ref()
                .filter(|(workspace, _)| workspace == &key.workspace)
                .and_then(|(_, labels)| labels.get(&key.session.0))
                .cloned();
            state.model.with_untracked(|model| {
                let row = model.sessions.iter().find(|row| &row.key == key);
                let tab = octarium_ui_sessions::tab::SessionTab {
                    facts: model.session_tab_facts(key, cached.as_ref()),
                    state: row.map(|row| row.state.clone()),
                    status: None,
                    copy,
                    commit_rename: None,
                };
                map_kind(tab.close_kind())
            })
        }
        PaneItem::File(file) => {
            let label = file_label(state);
            let tab = octarium_ui_files::view::files::FileTab {
                file,
                label: label.as_ref(),
                connected: state.connection.is_some(),
                copy,
                commit_rename: None,
            };
            map_kind(tab.close_kind())
        }
        PaneItem::Terminal(request) => {
            let projection = state
                .terminal_projection
                .with_untracked(|m| m.get(request).cloned());
            let tab = octarium_ui_terminal::view::TerminalTab {
                projection,
                agent_kind: None,
                status: None,
                copy,
            };
            map_kind(tab.close_kind())
        }
    }
}

impl ClosePolicy for PaneItem {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        leaf_requirement(state, self)
    }
}

struct WindowSnapshots {
    sessions: octarium_ui_sessions::tab::CloseSnapshot,
    terminals: octarium_ui_terminal::view::CloseSnapshot,
    files: octarium_ui_files::view::files::CloseSnapshot,
}

impl octarium_ui_surface::window::close::CloseSnapshots for WindowSnapshots {
    fn snapshot(&self, kind: &'static str) -> Option<&dyn std::any::Any> {
        match kind {
            "session" => Some(&self.sessions),
            "terminal" => Some(&self.terminals),
            "file" => Some(&self.files),
            _ => None,
        }
    }
}

impl WindowCloseKind {
    pub(crate) fn copy(self) -> WindowCloseCopy {
        let (title, detail, action) = match self {
            Self::CloseWindow => (
                MessageId::WindowConfirmCloseTitle,
                MessageId::WindowConfirmCloseDetail,
                MessageId::WindowConfirmCloseAction,
            ),
            Self::QuitApp => (
                MessageId::WindowConfirmQuitTitle,
                MessageId::WindowConfirmQuitDetail,
                MessageId::WindowConfirmQuitAction,
            ),
            Self::QuitService => (
                MessageId::WindowConfirmQuitServiceTitle,
                MessageId::WindowConfirmQuitServiceDetail,
                MessageId::WindowConfirmQuitServiceAction,
            ),
        };
        WindowCloseCopy {
            title: UiText::message(title),
            detail: UiText::message(detail),
            action: UiText::message(action),
        }
    }
}

/// Evaluates all tabs in a pane to decide whether closing the whole pane needs confirmation.
pub(crate) fn assess_leaf_close(state: &ViewState, items: &[PaneItem]) -> CloseRequirement {
    if items.is_empty() {
        return CloseRequirement::Direct;
    }
    if items.len() == 1 {
        return items[0].close_requirement(state);
    }
    let mut running_sessions = 0usize;
    let mut running_terminals = 0usize;
    let mut dirty_files = 0usize;
    for item in items {
        match item {
            PaneItem::Session(_)
                if matches!(leaf_requirement(state, item), CloseRequirement::Confirm(_)) =>
            {
                running_sessions += 1
            }
            PaneItem::Terminal(_)
                if matches!(leaf_requirement(state, item), CloseRequirement::Confirm(_)) =>
            {
                running_terminals += 1
            }
            PaneItem::File(file) => {
                let label = file_label(state);
                let tab = octarium_ui_files::view::files::FileTab {
                    file,
                    label: label.as_ref(),
                    connected: false,
                    copy: None,
                    commit_rename: None,
                };
                if tab.needs_saving() {
                    dirty_files += 1;
                }
            }
            _ => {}
        }
    }
    let summary = state.close_groups.rows_for(|id| match id {
        "session" => running_sessions,
        "terminal" => running_terminals,
        "file" => dirty_files,
        _ => 0,
    });
    if summary.is_empty() {
        return CloseRequirement::Direct;
    }
    CloseRequirement::Confirm(
        ClosePrompt::new(
            UiText::message(MessageId::WorkspaceClosePaneConfirm),
            UiText::message(MessageId::WorkspaceCloseExplanation),
        )
        .with_confirm_label(UiText::message(MessageId::WorkspaceClosePaneConfirm))
        .with_danger(true)
        .with_icon("triangle-alert")
        .with_items(summary),
    )
}

/// The copy for a window-scoped close, supplied by the caller.
pub(crate) struct WindowCloseCopy {
    pub(crate) title: UiText,
    pub(crate) detail: UiText,
    pub(crate) action: UiText,
}

/// Assesses a window-wide close without knowing which window action asked:
/// the caller supplies the prompt copy, the tabs supply the live state.
pub(crate) fn assess_window_close(state: &ViewState, copy: WindowCloseCopy) -> CloseRequirement {
    let sessions = octarium_ui_sessions::tab::CloseSnapshot {
        states: state
            .model
            .with_untracked(|model| model.sessions.iter().map(|row| row.state.clone()).collect()),
    };
    let controllers = state.connection.as_ref().and_then(|connection| {
        connection.terminal_bindings().map(|bindings| {
            bindings
                .iter()
                .map(|binding| octarium_ui_terminal::view::ControllerSnapshot {
                    state: binding.controller.latest().map(|view| view.state),
                    generation: binding.controller.generation(),
                })
                .collect::<Vec<_>>()
        })
    });
    let terminals = match controllers {
        Some(controllers) => octarium_ui_terminal::view::CloseSnapshot {
            tabs: Vec::new(),
            controllers,
        },
        None => octarium_ui_terminal::view::CloseSnapshot {
            tabs: state.terminal_projection.with_untracked(|projection| {
                projection
                    .values()
                    .map(|entry| entry.state.get_untracked())
                    .collect()
            }),
            controllers: Vec::new(),
        },
    };
    let documents = if let Some(editors) = state
        .connection
        .as_ref()
        .and_then(|connection| connection.retained_editors())
    {
        editors
            .iter()
            .flat_map(|editor| {
                let view = editor.view();
                view.documents
                    .iter()
                    .map(|document| document.dirty)
                    .collect::<Vec<_>>()
            })
            .collect()
    } else {
        #[cfg(test)]
        {
            state
                .fixture_editors
                .borrow()
                .values()
                .flat_map(|editor| {
                    let view = editor.view();
                    view.documents
                        .iter()
                        .map(|document| document.dirty)
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        #[cfg(not(test))]
        {
            Vec::new()
        }
    };
    let snapshots = WindowSnapshots {
        sessions,
        terminals,
        files: octarium_ui_files::view::files::CloseSnapshot { documents },
    };

    let pending_close = state.closes.with_untracked(|q| {
        q.requests
            .iter()
            .any(|r| matches!(r.phase, ClosePhase::Pending | ClosePhase::Unknown(_)))
    });
    let creating_workspace =
        state.first_send_pending() || state.workspace_creation.with_untracked(|c| c.is_some());

    let mut items = state.close_groups.rows(&snapshots);
    if creating_workspace {
        items.push(ClosePromptItem {
            icon: "loader-circle",
            label: UiText::message(MessageId::WindowCloseWorkspacePending),
            danger: false,
        });
    }
    if pending_close {
        items.push(ClosePromptItem {
            icon: "clock",
            label: UiText::message(MessageId::WindowCloseClosingPending),
            danger: false,
        });
    }

    if items.is_empty() {
        return CloseRequirement::Direct;
    }

    CloseRequirement::Confirm(
        ClosePrompt::new(copy.title, copy.detail)
            .with_confirm_label(copy.action)
            .with_danger(true)
            .with_icon("triangle-alert")
            .with_items(items),
    )
}
