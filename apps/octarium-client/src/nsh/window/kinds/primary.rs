//! The primary tab of a leaf, per built-in kind. The window keeps one primary
//! tab present and uses it as the selection fallback; which tab that is stays
//! with the kind.
use octarium_api::WorkspaceKey;

use crate::nsh::window::{ViewState, pane::item::PaneItem};

pub(crate) struct KindPrimary {
    pub(crate) id: &'static str,
    pub(crate) item: fn(&ViewState, Option<&WorkspaceKey>) -> Option<PaneItem>,
}

pub(crate) fn all() -> Vec<KindPrimary> {
    vec![KindPrimary {
        id: "session",
        item: session,
    }]
}

#[derive(Default)]
pub(crate) struct TabPrimaries(Vec<KindPrimary>);

impl TabPrimaries {
    pub(crate) fn new() -> Self {
        Self(all())
    }

    pub(crate) fn item_for(
        &self,
        state: &ViewState,
        workspace: Option<&WorkspaceKey>,
    ) -> Option<PaneItem> {
        self.0
            .iter()
            .find_map(|primary| (primary.item)(state, workspace))
    }

    pub(crate) fn present(&self, kind: &str) -> bool {
        self.0.iter().any(|primary| primary.id == kind)
    }
}

fn session(state: &ViewState, workspace: Option<&WorkspaceKey>) -> Option<PaneItem> {
    let key = state.selected.get()?;
    if workspace.is_some_and(|workspace| &key.workspace != workspace) {
        return None;
    }
    Some(PaneItem::session(key))
}
