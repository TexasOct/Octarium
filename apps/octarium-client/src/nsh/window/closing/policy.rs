//! Close confirmation policy, state assessment, and prompt injection for tabs, panes, and windows.
use std::rc::Rc;

use octarium_api::SessionKey;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_terminal::{controller::TerminalState, view::TerminalTabState};

use super::queue::ClosePhase;
use crate::nsh::window::{ViewState, pane::item::PaneItem};

/// One structured item rendered inside a close confirmation dialog (e.g. a
/// count of running sessions or unsaved files).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClosePromptItem {
    pub(crate) icon: &'static str,
    pub(crate) label: UiText,
    pub(crate) danger: bool,
}

/// Caller- or resource-authored presentation for a close confirmation dialog.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClosePrompt {
    pub(crate) title: UiText,
    pub(crate) detail: UiText,
    pub(crate) confirm_label: UiText,
    pub(crate) cancel_label: Option<UiText>,
    pub(crate) danger: bool,
    pub(crate) icon: &'static str,
    pub(crate) items: Vec<ClosePromptItem>,
}

impl ClosePrompt {
    /// Creates a close confirmation prompt with injected title and detail copy.
    pub(crate) fn new(title: UiText, detail: UiText) -> Self {
        Self {
            title,
            detail,
            confirm_label: UiText::message(MessageId::WorkspaceCloseTab),
            cancel_label: None,
            danger: true,
            icon: "triangle-alert",
            items: Vec::new(),
        }
    }

    pub(crate) fn with_confirm_label(mut self, label: UiText) -> Self {
        self.confirm_label = label;
        self
    }

    pub(crate) fn with_cancel_label(mut self, label: UiText) -> Self {
        self.cancel_label = Some(label);
        self
    }

    pub(crate) fn with_danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub(crate) fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = icon;
        self
    }

    pub(crate) fn with_items(mut self, items: Vec<ClosePromptItem>) -> Self {
        self.items = items;
        self
    }
}

impl Default for ClosePrompt {
    fn default() -> Self {
        Self::new(
            UiText::message(MessageId::WorkspaceCloseTab),
            UiText::message(MessageId::WorkspaceCloseExplanation),
        )
    }
}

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

pub(crate) fn terminal_state_is_running(state: TerminalState) -> bool {
    matches!(
        state,
        TerminalState::Launching
            | TerminalState::Running
            | TerminalState::Closing
            | TerminalState::CloseFailed
    )
}

pub(crate) fn terminal_tab_state_is_running(state: TerminalTabState) -> bool {
    matches!(
        state,
        TerminalTabState::Starting | TerminalTabState::Running | TerminalTabState::Closing
    )
}

pub(crate) fn session_is_running(state: &ViewState, key: &SessionKey) -> bool {
    state.model.with_untracked(|model| {
        model
            .sessions
            .iter()
            .find(|row| &row.key == key)
            .is_some_and(|row| row.state.blocks_archive())
    })
}

pub(crate) fn terminal_is_running(state: &ViewState, request: u64) -> bool {
    if let Some(binding) = state
        .connection
        .as_ref()
        .and_then(|connection| connection.retained_terminal(request))
    {
        return match binding.controller.latest() {
            Some(view) => terminal_state_is_running(view.state),
            None => binding.controller.generation() != 0,
        };
    }
    state.terminal_projection.with_untracked(|projection| {
        projection
            .get(&request)
            .is_some_and(|entry| terminal_tab_state_is_running(entry.state.get_untracked()))
    })
}

pub(crate) fn file_needs_saving(state: &ViewState, file: &WorkspaceFileId) -> bool {
    let Some(workspace) = state.model.with_untracked(|model| model.selected.clone()) else {
        return false;
    };
    state.file_editor(&workspace).is_some_and(|editor| {
        editor
            .view()
            .documents
            .iter()
            .any(|doc| &doc.file == file && doc.dirty)
    })
}

fn session_title(state: &ViewState, key: &SessionKey) -> String {
    let raw = state.model.with_untracked(|model| {
        let cached = state.saved_session_tab_labels.with_untracked(|saved| {
            saved
                .as_ref()
                .filter(|(workspace, _)| workspace == &key.workspace)
                .and_then(|(_, labels)| labels.get(&key.session.0))
                .cloned()
        });
        model.session_tab_label(key, cached.as_ref()).0.to_owned()
    });
    if raw.trim().is_empty() || raw == "Untitled session" {
        if let Some(render) = state.render_reading_text() {
            return render(&UiText::message(MessageId::SessionsUntitled));
        }
        return "Untitled session".to_owned();
    }
    raw
}

fn terminal_title(state: &ViewState, request: u64) -> Option<String> {
    state.terminal_projection.with_untracked(|projection| {
        let entry = projection.get(&request)?;
        entry
            .agent
            .get_untracked()
            .and_then(|snapshot| {
                snapshot
                    .session_name
                    .clone()
                    .filter(|name| !name.trim().is_empty())
                    .or_else(|| {
                        Some(
                            octarium_ui_terminal::view::agent_product_name(snapshot.kind)
                                .to_owned(),
                        )
                    })
            })
            .or_else(|| {
                entry
                    .agent_kind
                    .map(|kind| octarium_ui_terminal::view::agent_product_name(kind).to_owned())
            })
    })
}

fn file_name(file: &WorkspaceFileId) -> String {
    let path = file.as_path();
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// A close target owns the consent policy and copy, not admission or settlement.
pub(crate) trait ClosePolicy {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement;
}

impl ClosePolicy for SessionKey {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        let key = self;
        if !session_is_running(state, key) {
            return CloseRequirement::Direct;
        }
        let title = session_title(state, key);
        CloseRequirement::Confirm(
            ClosePrompt::new(
                UiText::message(MessageId::SessionConfirmCloseTitle)
                    .with_arg("title", UiValue::Text(title)),
                UiText::message(MessageId::SessionConfirmCloseDetail),
            )
            .with_confirm_label(UiText::message(MessageId::NoticeStopAndClose))
            .with_danger(true)
            .with_icon("message-square"),
        )
    }
}

struct TerminalTab(u64);

impl ClosePolicy for TerminalTab {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        if !terminal_is_running(state, self.0) {
            return CloseRequirement::Direct;
        }
        let title = match terminal_title(state, self.0) {
            Some(title) if !title.trim().is_empty() => {
                UiText::message(MessageId::TerminalConfirmCloseNamedTitle)
                    .with_arg("title", UiValue::Text(title))
            }
            _ => UiText::message(MessageId::TerminalConfirmCloseTitle),
        };
        CloseRequirement::Confirm(
            ClosePrompt::new(
                title,
                UiText::message(MessageId::TerminalConfirmCloseDetail),
            )
            .with_confirm_label(UiText::message(MessageId::TerminalCloseAction))
            .with_danger(true)
            .with_icon("terminal"),
        )
    }
}

impl ClosePolicy for WorkspaceFileId {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        let actor_owns_decision = state.connection.is_some();
        if !actor_owns_decision && !file_needs_saving(state, self) {
            return CloseRequirement::Direct;
        }
        // A connected editor decides whether to offer Save / Discard / Keep
        // open. Its title must work for failed clean closes too.
        let title = if actor_owns_decision {
            MessageId::WorkspaceCloseTabNamed
        } else {
            MessageId::FileConfirmCloseTitle
        };
        let prompt = ClosePrompt::new(
            UiText::message(title).with_arg("title", UiValue::Text(file_name(self))),
            UiText::message(MessageId::FileConfirmCloseDetail),
        )
        .with_confirm_label(UiText::message(MessageId::FileClose))
        .with_danger(false)
        .with_icon("file-text");
        if actor_owns_decision {
            CloseRequirement::DirectWithPrompt(prompt)
        } else {
            CloseRequirement::Confirm(prompt)
        }
    }
}

impl ClosePolicy for PaneItem {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        match self {
            Self::Session(key) => key.close_requirement(state),
            Self::Terminal(request) => TerminalTab(*request).close_requirement(state),
            Self::File(file) => file.close_requirement(state),
        }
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
            PaneItem::Session(key) if session_is_running(state, key) => running_sessions += 1,
            PaneItem::Terminal(request) if terminal_is_running(state, *request) => {
                running_terminals += 1
            }
            PaneItem::File(file) if file_needs_saving(state, file) => dirty_files += 1,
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

/// Evaluates window-wide active runs and unsaved files before closing or quitting.
pub(crate) fn assess_window_close(state: &ViewState, kind: WindowCloseKind) -> CloseRequirement {
    let running_sessions = state.model.with_untracked(|model| {
        model
            .sessions
            .iter()
            .filter(|row| row.state.blocks_archive())
            .count()
    });
    let running_terminals = if let Some(connection) = &state.connection {
        if let Some(bindings) = connection.terminal_bindings() {
            bindings
                .iter()
                .filter(|binding| match binding.controller.latest() {
                    Some(view) => terminal_state_is_running(view.state),
                    None => binding.controller.generation() != 0,
                })
                .count()
        } else {
            state.terminal_projection.with_untracked(|projection| {
                projection
                    .values()
                    .filter(|entry| terminal_tab_state_is_running(entry.state.get_untracked()))
                    .count()
            })
        }
    } else {
        state.terminal_projection.with_untracked(|projection| {
            projection
                .values()
                .filter(|entry| terminal_tab_state_is_running(entry.state.get_untracked()))
                .count()
        })
    };

    let mut dirty_files = 0usize;
    if let Some(connection) = &state.connection {
        if let Some(editors) = connection.retained_editors() {
            dirty_files = editors
                .iter()
                .map(|editor| editor.view().documents.iter().filter(|d| d.dirty).count())
                .sum();
        }
    } else {
        #[cfg(test)]
        {
            dirty_files = state
                .fixture_editors
                .borrow()
                .values()
                .map(|editor| editor.view().documents.iter().filter(|d| d.dirty).count())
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

    let (title, detail, action) = match kind {
        WindowCloseKind::CloseWindow => (
            UiText::message(MessageId::WindowConfirmCloseTitle),
            UiText::message(MessageId::WindowConfirmCloseDetail),
            UiText::message(MessageId::WindowConfirmCloseAction),
        ),
        WindowCloseKind::QuitApp => (
            UiText::message(MessageId::WindowConfirmQuitTitle),
            UiText::message(MessageId::WindowConfirmQuitDetail),
            UiText::message(MessageId::WindowConfirmQuitAction),
        ),
        WindowCloseKind::QuitService => (
            UiText::message(MessageId::WindowConfirmQuitServiceTitle),
            UiText::message(MessageId::WindowConfirmQuitServiceDetail),
            UiText::message(MessageId::WindowConfirmQuitServiceAction),
        ),
    };

    CloseRequirement::Confirm(
        ClosePrompt::new(title, detail)
            .with_confirm_label(action)
            .with_danger(true)
            .with_icon("triangle-alert")
            .with_items(items),
    )
}
