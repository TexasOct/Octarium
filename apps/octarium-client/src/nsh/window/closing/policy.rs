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

pub(super) fn map_kind(kind: octarium_ui_surface::window::close::CloseKind) -> CloseRequirement {
    use octarium_ui_surface::window::close::CloseKind;
    match kind {
        CloseKind::Direct => CloseRequirement::Direct,
        CloseKind::Confirm(prompt) => CloseRequirement::Confirm(prompt),
        CloseKind::Decide(prompt) => CloseRequirement::DirectWithPrompt(prompt),
    }
}

/// Each registered kind owns consent; policy only routes the item.
fn leaf_requirement(state: &ViewState, item: &PaneItem) -> CloseRequirement {
    state.close_targets.requirement(state, item)
}

impl ClosePolicy for PaneItem {
    fn close_requirement(&self, state: &ViewState) -> CloseRequirement {
        leaf_requirement(state, self)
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
    let summary = state
        .close_groups
        .rows(&state.close_targets.snapshots(state, items));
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
    let snapshots = state.close_targets.window_snapshots(state);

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
