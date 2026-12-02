//! The primary tab of a leaf, per built-in kind. The window keeps one primary
//! tab present and uses it as the selection fallback; which tab that is stays
//! with the kind.
use octarium_api::WorkspaceKey;

use crate::nsh::window::{ViewState, pane::item::PaneItem};

pub(super) fn session(state: &ViewState, workspace: Option<&WorkspaceKey>) -> Option<PaneItem> {
    let key = state.selected.get()?;
    if workspace.is_some_and(|workspace| &key.workspace != workspace) {
        return None;
    }
    Some(PaneItem::session(key))
}
