//! Tab decorations never own the activity lifecycle or recolor authored brands.
use octarium_ui_surface::dock::marks::{status_glyph, status_mark};
use octarium_ui_theme::style;
use resource::Mark;

use super::*;

pub(super) fn leading(row: ReadSignal<TabRow>) -> impl IntoElement {
    let status = computed(move || row.with(|row| row.indicator.status));
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .accessibility_elements_hidden(true)
        .child(dynamic(move || {
            match row.with(|row| row.presentation.mark.clone()) {
                Mark::File(name) => {
                    // The Files tree's own artwork for this name, at the tree's size.
                    nsh_core::element::svg(move || {
                        octarium_ui_files::view::files::file_source(&name)
                    })
                    .size(px(dimension::FILE_TREE_ICON))
                    .flex_none()
                    .into_element()
                }
                Mark::Session(_) => status_mark(status, brand(row)).into_element(),
                // The terminal glyph is its own light, so no dot leads it and
                // the tab keeps one width in every state. The agent brand stays
                // an identity mark after the tab gap, never tinted or pulsed.
                Mark::Terminal(_) => view()
                    .flex_row()
                    .items_center()
                    .gap(px(dimension::TAB_MARK_GAP))
                    .child(status_glyph(status, "terminal"))
                    .child(when(move || row.with(agent).is_some(), move || brand(row)))
                    .into_element(),
            }
        }))
}
fn agent(row: &TabRow) -> Option<octarium_api::terminal_agents::TerminalAgentKind> {
    match &row.presentation.mark {
        Mark::Session(agent) | Mark::Terminal(agent) => *agent,
        Mark::File(_) => None,
    }
}

fn brand(row: ReadSignal<TabRow>) -> impl IntoElement {
    dynamic(move || match row.with(agent) {
        Some(kind) => octarium_ui_terminal::view::agent_icon(kind).into_element(),
        None => style::icon("message-square").into_element(),
    })
}
