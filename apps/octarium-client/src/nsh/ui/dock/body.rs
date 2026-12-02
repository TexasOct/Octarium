//! The only place that wires a feature's tab body: registration, not a card
//! branch. The Dock card asks the registry by kind id.
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::nsh::window::{
    ViewState, pane::item::PaneItem, pane::projection::Pane, tab_body::TabCopy,
};

/// Build the Git window body for `item`, mounting its registered Dock page.
pub(in crate::nsh) fn git(state: ViewState, item: PaneItem, copy: TabCopy) -> AnyElement {
    use octarium_ui_git::view::git::{GIT_DOCK, GitDockProps, Submit, tiled::TileControls};

    if item.as_git().is_none() {
        return view().into_element();
    }
    let leaf = state.leaf_id();
    let maximized = computed(move || state.maximized_leaf.get() == Some(leaf));
    // The Dock mounts one body per kind and keeps it mounted while the
    // selected tab's kind is unchanged, so a retarget publishes a new tab item
    // without rebuilding this body: the window identity must stay reactive.
    let selected = Pane::new(&state).selected();
    let tile = computed(move || selected.get().and_then(|item| item.as_git().cloned()));
    let connection = state.connection.clone();
    let submit: Submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Git connection unavailable".to_owned())?
            .git_intent(intent)
    });
    let toggle = state.clone();
    let close_state = state.clone();
    let close_item = item.clone();
    let navigation = state.clone();
    let workspace_model = state.model;
    let props: GitDockProps<_> = GitDockProps {
        model: state.model,
        tile,
        submit,
        active: state.is_active(),
        maximized,
        controls: TileControls {
            open: super::git::tile_opener(&state),
            worktree_workspace: Rc::new(move |source, path| {
                workspace_model.with(|model| {
                    let mut rows = model.workspaces.iter().filter(|row| {
                        row.key.backend == source.backend && row.project_id.as_path() == path
                    });
                    let row = rows.next()?;
                    (row.key != *source && rows.next().is_none()).then(|| row.key.clone())
                })
            }),
            open_workspace: Rc::new(move |key| navigation.select_workspace(key)),
            toggle_maximized: Rc::new(move || {
                if !toggle.navigation_blocked() {
                    toggle.activate();
                    toggle.maximized_leaf.update(|current| {
                        *current = if *current == Some(leaf) {
                            None
                        } else {
                            Some(leaf)
                        };
                    });
                }
            }),
            close: Rc::new(move || {
                crate::nsh::window::pane::projection::Pane::new(&close_state).close(&close_item);
            }),
        },
        copy,
    };
    // The Dock owns the page registry; a fixture without one still mounts the
    // same page directly.
    match use_context::<octarium_ui_surface::DockPages>() {
        Some(pages) => {
            provide_context(props.clone());
            pages.0(GIT_DOCK.id).unwrap_or_else(|| props.mount())
        }
        None => props.mount(),
    }
}
