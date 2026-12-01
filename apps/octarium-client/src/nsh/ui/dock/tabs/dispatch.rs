//! One static dispatch from a pane item to the feature tab that draws it.
//!
//! No `dyn` and no registry: the three feature crates own their decoration, and
//! this is the only `match PaneItem` that builds a tab.
use nsh_core::prelude::{AnyElement, Memo};
use octarium_ui_surface::window::tab::Tab;
use octarium_ui_theme::style::StatusLight;

use super::resource::Context;
use crate::nsh::window::pane::item::PaneItem;

pub(super) fn decoration(
    item: &PaneItem,
    cx: &Context<'_>,
    status: Memo<StatusLight>,
) -> AnyElement {
    match item {
        PaneItem::Session(key) => {
            let row = cx.model.sessions.iter().find(|row| &row.key == key);
            let cached = cx
                .saved_session_labels
                .filter(|(workspace, _)| workspace == &key.workspace)
                .and_then(|(_, labels)| labels.get(&key.session.0));
            octarium_ui_sessions::tab::SessionTab {
                facts: cx.model.session_tab_facts(key, cached),
                state: row.map(|row| row.state.clone()),
                status: Some(status),
                copy: cx.copy,
                commit_rename: None,
            }
            .decoration()
        }
        PaneItem::File(file) => {
            let label = cx
                .file_label
                .filter(|_| cx.model.active_file.as_ref() == Some(file));
            octarium_ui_files::view::files::FileTab {
                file,
                label,
                connected: cx.model.connected,
                copy: cx.copy,
                commit_rename: None,
            }
            .decoration()
        }
        PaneItem::Terminal(request) => octarium_ui_terminal::view::TerminalTab {
            projection: cx.terminals.with(|bindings| bindings.get(request).cloned()),
            agent_kind: None,
            status: Some(status),
            copy: cx.copy,
        }
        .decoration(),
    }
}
