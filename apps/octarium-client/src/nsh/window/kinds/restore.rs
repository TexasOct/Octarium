//! Restore sequencing per built-in kind: the primary state a selected tab
//! restores and the native host it admits after a cold start.
use octarium_api::WorkspaceKey;

use crate::nsh::window::{
    ViewState,
    pane::{item::PaneItem, placement::ResourceIdentity},
};

pub(crate) struct KindRestore {
    pub(crate) id: &'static str,
    pub(crate) selection: fn(&ViewState, &PaneItem) -> bool,
    pub(crate) host: fn(&ViewState, &PaneItem, &WorkspaceKey),
}

pub(crate) fn all() -> Vec<KindRestore> {
    vec![
        KindRestore {
            id: "session",
            selection: session_selection,
            host: session_host,
        },
        KindRestore {
            id: "file",
            selection: no_selection,
            host: file_host,
        },
        KindRestore {
            id: "terminal",
            selection: no_selection,
            host: terminal_host,
        },
    ]
}

#[derive(Default)]
pub(crate) struct TabRestores(Vec<KindRestore>);

impl TabRestores {
    pub(crate) fn new() -> Self {
        Self(all())
    }

    /// True when the kind restored the leaf's primary state itself.
    pub(crate) fn selection(&self, state: &ViewState, item: &PaneItem) -> bool {
        self.0
            .iter()
            .find(|restore| restore.id == item.kind())
            .is_some_and(|restore| (restore.selection)(state, item))
    }

    pub(crate) fn host(&self, state: &ViewState, item: &PaneItem, workspace: &WorkspaceKey) {
        if let Some(restore) = self.0.iter().find(|restore| restore.id == item.kind()) {
            (restore.host)(state, item, workspace);
        }
    }
}

fn no_selection(_: &ViewState, _: &PaneItem) -> bool {
    false
}

fn session_selection(state: &ViewState, item: &PaneItem) -> bool {
    let Some(key) = item.as_session() else {
        return false;
    };
    let known = state
        .model
        .with_untracked(|model| model.sessions.iter().any(|row| &row.key == key));
    state.selected.set(known.then(|| key.clone()));
    state.primary_surface.set(true);
    true
}

fn session_host(state: &ViewState, item: &PaneItem, _: &WorkspaceKey) {
    let Some(key) = item.as_session() else {
        return;
    };
    let known = state
        .model
        .with_untracked(|model| model.sessions.iter().any(|row| &row.key == key));
    if !known || state.selected_host().is_some() {
        return;
    }
    let active = state.topology.with_untracked(|tree| tree.active());
    state.admit_session(key.clone());
    state.topology.update(|tree| tree.focus(active));
}

fn file_host(state: &ViewState, item: &PaneItem, workspace: &WorkspaceKey) {
    let Some(file) = item.as_file() else {
        return;
    };
    let Some(editor) = state.file_editor(workspace) else {
        return;
    };
    let view = editor.view();
    let placed = state.placements.with_untracked(|placements| {
        placements.resources.iter().any(|(resource, leaf)| {
            &resource.workspace == workspace
                && *leaf == state.leaf_id()
                && matches!(&resource.identity, ResourceIdentity::File { file: known, incarnation }
                    if known == file && view.documents.iter().any(|document| &document.file == file && document.incarnation == *incarnation))
        })
    });
    if !placed && let Some(scope) = view.scope {
        state.restore_selected_file(scope, file.clone());
    }
}

fn terminal_host(state: &ViewState, item: &PaneItem, workspace: &WorkspaceKey) {
    let Some(request) = item.as_terminal() else {
        return;
    };
    let placed = state.placements.with_untracked(|placements| {
        placements.resources.iter().any(|(resource, leaf)| {
            &resource.workspace == workspace
                && *leaf == state.leaf_id()
                && matches!(resource.identity, ResourceIdentity::Terminal { binding_request } if binding_request == request)
        })
    });
    if !placed {
        let active = state.topology.with_untracked(|tree| tree.active());
        state.restore_pane_item(PaneItem::terminal(request));
        state.topology.update(|tree| tree.focus(active));
    }
}
