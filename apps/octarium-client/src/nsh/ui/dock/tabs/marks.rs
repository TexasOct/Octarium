//! Tab decorations never own the activity lifecycle or recolor authored brands.
use octarium_ui_surface::dock::marks::activity_dot;
use octarium_ui_theme::style::{self, ColorRole};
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
                Mark::Session(_) => view()
                    .flex_row()
                    .items_center()
                    .gap(px(dimension::TAB_MARK_GAP))
                    .child(activity_dot(status))
                    .child(brand(row))
                    .into_element(),
                Mark::Terminal(_) => view()
                    .flex_row()
                    .items_center()
                    .gap(px(dimension::TAB_MARK_GAP))
                    .child(activity_dot(status))
                    // A type mark, not a status: the light alone carries the
                    // three states, so this glyph never pulses or turns red.
                    .child(style::icon("terminal").text_color(style::color(ColorRole::Text)))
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
