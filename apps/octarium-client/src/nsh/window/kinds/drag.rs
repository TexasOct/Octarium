//! Drag behavior for each built-in kind: the exact resource a drop carries and
//! any asynchronous preparation (a file must become the active document first).
use std::any::Any;

use octarium_ui_files::editor::{ActivationTicket, Editor, EditorAction, EditorIntent};
use octarium_ui_surface::dock::tiling::{Edge, LeafId};

use crate::nsh::window::{
    ViewState,
    drag::{Activation, Capture},
    pane::{
        item::PaneItem,
        placement::{ResourceIdentity, ResourcePlacementId},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preparation {
    Ready,
    Waiting,
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PollResult {
    Waiting,
    Ready,
    Cancelled,
    Failed(String),
}

pub(crate) struct KindPreparation {
    pub(crate) id: &'static str,
    pub(crate) prepare:
        fn(&ViewState, &Capture, LeafId, Option<Edge>, Option<usize>) -> Preparation,
    pub(crate) poll: fn(&ViewState, &dyn Any, &Capture) -> PollResult,
}

#[derive(Default)]
pub(crate) struct TabPreparations(Vec<KindPreparation>);

impl TabPreparations {
    pub(crate) fn new() -> Self {
        Self(vec![KindPreparation {
            id: "file",
            prepare: file_prepare,
            poll: file_poll,
        }])
    }

    pub(in crate::nsh::window) fn prepare(
        &self,
        state: &ViewState,
        capture: &Capture,
        target: LeafId,
        edge: Option<Edge>,
        index: Option<usize>,
    ) -> Preparation {
        let Some(item) = &capture.item else {
            return Preparation::Ready;
        };
        self.0
            .iter()
            .find(|prepare| prepare.id == item.kind())
            .map_or(Preparation::Ready, |prepare| {
                (prepare.prepare)(state, capture, target, edge, index)
            })
    }

    pub(in crate::nsh::window) fn poll(
        &self,
        state: &ViewState,
        activation: &Activation,
    ) -> PollResult {
        self.0
            .iter()
            .find(|prepare| prepare.id == activation.kind)
            .map_or(PollResult::Ready, |prepare| {
                (prepare.poll)(state, activation.pending.as_ref(), &activation.capture)
            })
    }
}

struct FileActivation {
    editor: Editor,
    ticket: ActivationTicket,
}

fn file_prepare(
    state: &ViewState,
    capture: &Capture,
    target: LeafId,
    edge: Option<Edge>,
    index: Option<usize>,
) -> Preparation {
    let Some(file) = capture.item.as_ref().and_then(PaneItem::as_file) else {
        return Preparation::Ready;
    };
    let Some(editor) = state.file_editor(capture.workspace()) else {
        return Preparation::Refused;
    };
    if editor.view().active.as_ref() == Some(file) {
        return Preparation::Ready;
    }
    let Some(ResourceIdentity::File { incarnation, .. }) =
        capture.resource().map(|resource| &resource.identity)
    else {
        return Preparation::Refused;
    };
    let Some((_, scope)) = capture.file_authority() else {
        return Preparation::Refused;
    };
    let Ok(ticket) = editor.activate_observed(EditorIntent {
        scope: scope.clone(),
        file: file.clone(),
        incarnation: *incarnation,
        action: EditorAction::Activate,
    }) else {
        return Preparation::Refused;
    };
    state.file_activating.set(true);
    *state.drag_activation.borrow_mut() = Some(Activation {
        capture: capture.clone(),
        target,
        edge,
        index,
        kind: "file",
        pending: Box::new(FileActivation { editor, ticket }),
    });
    Preparation::Waiting
}

fn file_poll(_: &ViewState, pending: &dyn Any, capture: &Capture) -> PollResult {
    let Some(active) = pending.downcast_ref::<FileActivation>() else {
        return PollResult::Failed("File activation state mismatch".into());
    };
    let Some(result) = active.ticket.result() else {
        return PollResult::Waiting;
    };
    if let Err(error) = result {
        return PollResult::Failed(error);
    }
    let Some(file) = capture.item.as_ref().and_then(PaneItem::as_file) else {
        return PollResult::Cancelled;
    };
    if active.editor.view().active.as_ref() == Some(file) {
        PollResult::Ready
    } else {
        // A newer activation superseded this drop; do not commit it.
        PollResult::Cancelled
    }
}

/// The editor that authorizes a file drop in `workspace`.
pub(crate) fn file_authority(
    state: &ViewState,
    workspace: &octarium_api::WorkspaceKey,
) -> Option<(
    octarium_ui_files::editor::Editor,
    octarium_ui_files::browser::FilesScope,
)> {
    let editor = state.file_editor(workspace)?;
    let scope = editor.view().scope?;
    Some((editor, scope))
}

/// The session payload, when `item` is a session.
pub(crate) fn session_key(item: &PaneItem) -> Option<&octarium_api::SessionKey> {
    item.as_session()
}

/// The last session tab in `items`, used when the selected one was removed.
pub(crate) fn last_session(items: &[PaneItem]) -> Option<octarium_api::SessionKey> {
    items.iter().rev().find_map(PaneItem::as_session).cloned()
}

/// The canonical resource for `item` in the window's current registry.
pub(crate) fn capture(state: &ViewState, item: &PaneItem) -> Option<ResourcePlacementId> {
    state.model.with(|m| {
        let workspace = m.selected.clone()?;
        let identity = if let Some(key) = item.as_session() {
            if key.workspace != workspace {
                return None;
            }
            let row = m.sessions.iter().find(|row| &row.key == key)?;
            ResourceIdentity::Session {
                authority_request: m.request,
                key: key.clone(),
                service: m.service.clone(),
                incarnation: row.incarnation,
                generation: row.generation,
                revision: row.revision,
            }
        } else if let Some(file) = item.as_file() {
            let view = state.file_editor(&workspace)?.view();
            let scope = view.scope.as_ref()?;
            if scope.workspace != workspace
                || scope.request != m.request
                || m.files.scope.as_ref() != Some(scope)
            {
                return None;
            }
            let document = view.documents.iter().find(|d| &d.file == file)?;
            ResourceIdentity::File {
                file: file.clone(),
                incarnation: document.incarnation,
            }
        } else if let Some(request) = item.as_terminal() {
            ResourceIdentity::Terminal {
                binding_request: request,
            }
        } else {
            // A kind that renders entirely inside the Dock owns no backend
            // resource of its own; its registered merge key is the identity
            // a drag carries, so a retarget moves the same window.
            ResourceIdentity::Dock {
                kind: item.kind(),
                key: state.tab_kinds.merge_key(item.kind(), item.identity())?,
            }
        };
        Some(ResourcePlacementId {
            workspace,
            identity,
        })
    })
}
