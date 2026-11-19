//! Tab decorations never own the activity lifecycle or recolor authored brands.
use octarium_ui_surface::dock::marks::{ActivityMark, activity_dot, activity_glyph};
use resource::Mark;

use super::*;

fn outcome_role(outcome: Outcome) -> ColorRole {
    match outcome {
        Outcome::Success => ColorRole::Success,
        Outcome::Error => ColorRole::Danger,
    }
}
pub(super) fn leading(row: ReadSignal<TabRow>) -> impl IntoElement {
    let mark = computed(move || {
        row.with(|row| ActivityMark {
            active: row.indicator.active,
            waiting: row.indicator.waiting,
            flash: row.indicator.flash,
            result: row.indicator.unread.map(outcome_role),
        })
    });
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
                    .child(activity_dot(mark))
                    .child(brand(row))
                    .into_element(),
                Mark::Terminal(_) => view()
                    .flex_row()
                    .items_center()
                    .gap(px(dimension::TAB_MARK_GAP))
                    .child(activity_glyph("terminal", mark))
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
