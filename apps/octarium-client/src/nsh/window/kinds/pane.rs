//! Resource identities for pane open/close, independent of the item variant.
use crate::nsh::window::{
    ViewState,
    model::Model,
    pane::{item::PaneItem, placement::ResourceIdentity},
};

/// The exact resource behind `item` in the current registry.
pub(crate) fn identity(
    state: &ViewState,
    model: &Model,
    item: &PaneItem,
) -> Option<ResourceIdentity> {
    if let Some(key) = item.as_session() {
        let row = model.sessions.iter().find(|row| &row.key == key)?;
        return Some(ResourceIdentity::Session {
            authority_request: model.request,
            key: key.clone(),
            service: model.service.clone(),
            incarnation: row.incarnation,
            generation: row.generation,
            revision: row.revision,
        });
    }
    if let Some(file) = item.as_file() {
        let editor = state.file_editor(model.selected.as_ref()?)?;
        let view = editor.view();
        let document = view
            .documents
            .iter()
            .find(|document| &document.file == file)?;
        return Some(ResourceIdentity::File {
            file: file.clone(),
            incarnation: document.incarnation,
        });
    }
    Some(ResourceIdentity::Terminal {
        binding_request: item.as_terminal()?,
    })
}

/// Tabs that carry a backend resource move by exact identity.
pub(crate) fn is_resource_tab(item: &PaneItem) -> bool {
    item.as_file().is_some() || item.as_terminal().is_some()
}

/// Whether `item` is the exact tab for `identity`. Session tabs move through
/// their own selection path, never as a native-body resource.
pub(crate) fn item_owns_resource(item: &PaneItem, identity: &ResourceIdentity) -> bool {
    match identity {
        ResourceIdentity::File { file, .. } => item.as_file() == Some(file),
        ResourceIdentity::Terminal { binding_request } => {
            item.as_terminal() == Some(*binding_request)
        }
        ResourceIdentity::Session { .. } => false,
    }
}

/// The tab that represents `identity`.
pub(crate) fn item(identity: &ResourceIdentity) -> PaneItem {
    match identity {
        ResourceIdentity::Session { key, .. } => PaneItem::session(key.clone()),
        ResourceIdentity::File { file, .. } => PaneItem::file(file.clone()),
        ResourceIdentity::Terminal { binding_request } => PaneItem::terminal(*binding_request),
    }
}
