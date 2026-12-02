//! The only place that wires a feature's tab body: registration, not a card
//! branch. The Dock card asks the registry by kind id.
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::nsh::window::{ViewState, pane::item::PaneItem, tab_body::TabCopy};

/// Build the Git window body for `item`, mounting its registered Dock page.
pub(in crate::nsh) fn git(state: ViewState, item: PaneItem, copy: TabCopy) -> AnyElement {
    use octarium_ui_git::view::git::{GIT_DOCK, GitDockProps, Submit, tiled::TileControls};

    let Some(window) = item.as_git().cloned() else {
        return view().into_element();
    };
    let leaf = state.leaf_id();
    let maximized = computed(move || state.maximized_leaf.get() == Some(leaf));
    let tile = computed(move || Some(window.clone()));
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
