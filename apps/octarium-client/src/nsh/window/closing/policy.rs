//! Close confirmation policy, state assessment, and prompt injection for tabs, panes, and windows.
use std::rc::Rc;

use octarium_i18n::message::{MessageId, UiText, UiValue};

use super::queue::ClosePhase;
use crate::nsh::window::{ViewState, pane::item::PaneItem};

use octarium_ui_surface::window::close::Closeable;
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

fn build_summary_items(
    running_sessions: usize,
    running_terminals: usize,
    dirty_files: usize,
) -> Vec<ClosePromptItem> {
    let mut items = Vec::new();
    if running_sessions > 0 {
        items.push(ClosePromptItem {
            icon: "message-square",
            label: UiText::message(MessageId::WorkspaceCloseCountSessions)
                .with_arg("count", UiValue::Unsigned(running_sessions as u64)),
            danger: true,
        });
    }
    if running_terminals > 0 {
        items.push(ClosePromptItem {
            icon: "terminal",
            label: UiText::message(MessageId::WorkspaceCloseCountTerminals)
                .with_arg("count", UiValue::Unsigned(running_terminals as u64)),
            danger: true,
        });
    }
    if dirty_files > 0 {
        items.push(ClosePromptItem {
            icon: "file-text",
            label: UiText::message(MessageId::WorkspaceCloseCountFiles)
                .with_arg("count", UiValue::Unsigned(dirty_files as u64)),
            danger: false,
        });
    }
    items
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
    let summary = build_summary_items(running_sessions, running_terminals, dirty_files);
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
    let running_sessions = state.model.with_untracked(|model| {
        let saved = state.saved_session_tab_labels.get_untracked();
        model
            .sessions
            .iter()
            .filter(|row| {
                let cached = saved
                    .as_ref()
                    .filter(|(workspace, _)| workspace == &row.key.workspace)
                    .and_then(|(_, labels)| labels.get(&row.key.session.0))
                    .cloned();
                octarium_ui_sessions::tab::SessionTab {
                    facts: model.session_tab_facts(&row.key, cached.as_ref()),
                    state: Some(row.state.clone()),
                    status: None,
                    copy: None,
                    commit_rename: None,
                }
                .active()
            })
            .count()
    });
    let running_terminals = if let Some(connection) = &state.connection {
        if let Some(bindings) = connection.terminal_bindings() {
            bindings
                .iter()
                .filter(|binding| match binding.controller.latest() {
                    Some(view) => {
                        octarium_ui_terminal::view::TerminalTab::is_active_controller(view.state)
                    }
                    None => binding.controller.generation() != 0,
                })
                .count()
        } else {
            state.terminal_projection.with_untracked(|projection| {
                projection
                    .values()
                    .filter(|entry| {
                        octarium_ui_terminal::view::TerminalTab::is_active(
                            entry.state.get_untracked(),
                        )
                    })
                    .count()
            })
        }
    } else {
        state.terminal_projection.with_untracked(|projection| {
            projection
                .values()
                .filter(|entry| {
                    octarium_ui_terminal::view::TerminalTab::is_active(entry.state.get_untracked())
                })
                .count()
        })
    };

    let mut dirty_files = 0usize;
    if let Some(connection) = &state.connection {
        if let Some(editors) = connection.retained_editors() {
            dirty_files = editors
                .iter()
                .map(|editor| octarium_ui_files::view::files::unsaved_documents(&editor.view()))
                .sum();
        }
    } else {
        #[cfg(test)]
        {
            dirty_files = state
                .fixture_editors
                .borrow()
                .values()
                .map(|editor| octarium_ui_files::view::files::unsaved_documents(&editor.view()))
                .sum();
        }
    }

    let pending_close = state.closes.with_untracked(|q| {
        q.requests
            .iter()
            .any(|r| matches!(r.phase, ClosePhase::Pending | ClosePhase::Unknown(_)))
    });
    let creating_workspace =
        state.first_send_pending() || state.workspace_creation.with_untracked(|c| c.is_some());

    let mut items = build_summary_items(running_sessions, running_terminals, dirty_files);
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
