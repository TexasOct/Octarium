//! Drag capture for each built-in kind: the exact resource a drop carries.
use crate::nsh::window::{
    ViewState,
    pane::{
        item::PaneItem,
        placement::{ResourceIdentity, ResourcePlacementId},
    },
};

/// The canonical resource for `item` in the window's current registry.
pub(crate) fn capture(state: &ViewState, item: &PaneItem) -> Option<ResourcePlacementId> {
    state.model.with(|m| {
        let workspace = m.selected.clone()?;
        let identity = match item {
            PaneItem::Session(key) => {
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
            }
            PaneItem::File(file) => {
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
            }
            PaneItem::Terminal(request) => ResourceIdentity::Terminal {
                binding_request: *request,
            },
        };
        Some(ResourcePlacementId {
            workspace,
            identity,
        })
    })
}
