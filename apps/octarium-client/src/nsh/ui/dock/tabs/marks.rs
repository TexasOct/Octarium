//! Tab decorations never own the activity lifecycle or recolor authored brands.
use super::*;

fn outcome_role(outcome: Outcome) -> ColorRole {
    match outcome {
        Outcome::Success => ColorRole::Success,
        Outcome::Error => ColorRole::Danger,
    }
}
fn result_dot(row: ReadSignal<TabRow>) -> impl IntoElement + Styled {
    view()
        .flex_none()
        .w(px(dimension::TAB_STATUS_DOT))
        .h(px(dimension::TAB_STATUS_DOT))
        .rounded_full()
        .bg(move || {
            style::color(
                row.with(|row| row.indicator.unread.map_or(ColorRole::Accent, outcome_role)),
            )
        })
}
fn native_status(row: ReadSignal<TabRow>) -> impl IntoElement {
    view()
        .flex_none()
        .relative()
        .items_center()
        .justify_center()
        .w(px(dimension::TAB_STATUS_SLOT))
        .h(px(dimension::TAB_STATUS_SLOT))
        .child(when(
            move || {
                row.with(|row| {
                    row.indicator.flash || (row.indicator.active && row.indicator.unread.is_some())
                })
            },
            move || {
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .w(px(dimension::TAB_STATUS_SLOT))
                    .h(px(dimension::TAB_STATUS_SLOT))
                    .rounded_full()
                    .border_1()
                    .border_color(style::color(ColorRole::Accent))
                    .style_when(|| !reduce_motion(), |s| s.animate_pulse())
            },
        ))
        // A retained result never blinks away, even during a later turn.
        .child(result_dot(row).style_when(
            move || {
                row.with(|row| row.indicator.unread.is_none() && row.indicator.active)
                    && !reduce_motion()
            },
            |s| s.animate_pulse(),
        ))
}
pub(super) fn leading(row: ReadSignal<TabRow>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .accessibility_elements_hidden(true)
        .child(dynamic(move || match row.with(|row| row.item.clone()) {
            PaneItem::File(file) => {
                // The Files tree's own artwork for this name, at the tree's size.
                let name = file
                    .as_path()
                    .file_name()
                    .unwrap_or(file.as_path().as_os_str())
                    .to_string_lossy()
                    .into_owned();
                nsh_core::element::svg(move || octarium_ui_files::view::files::file_source(&name))
                    .size(px(dimension::FILE_TREE_ICON))
                    .flex_none()
                    .into_element()
            }
            PaneItem::Session(_) => view()
                .flex_row()
                .items_center()
                .gap(px(dimension::TAB_MARK_GAP))
                .child(when(
                    move || {
                        row.with(|row| {
                            row.indicator.active
                                || row.indicator.flash
                                || row.indicator.unread.is_some()
                        })
                    },
                    move || native_status(row),
                ))
                .child(brand(row))
                .into_element(),
            PaneItem::Terminal(_) => view()
                .flex_row()
                .items_center()
                .gap(px(dimension::TAB_MARK_GAP))
                .child(
                    view()
                        .flex_none()
                        .relative()
                        .child(
                            style::icon("terminal")
                                .text_color(move || {
                                    style::color(row.with(|row| {
                                        if row.indicator.active || row.indicator.flash {
                                            ColorRole::Accent
                                        } else if row.indicator.waiting {
                                            ColorRole::Warning
                                        } else {
                                            ColorRole::Text
                                        }
                                    }))
                                })
                                .style_when(
                                    move || {
                                        row.with(|row| row.indicator.active || row.indicator.flash)
                                            && !reduce_motion()
                                    },
                                    |s| s.animate_pulse(),
                                ),
                        )
                        .child(when(
                            move || row.with(|row| row.indicator.unread.is_some()),
                            move || result_dot(row).absolute().right(px(0.0)).bottom(px(0.0)),
                        )),
                )
                .child(when(
                    move || row.with(|row| row.agent.is_some()),
                    move || brand(row),
                ))
                .into_element(),
        }))
}
fn brand(row: ReadSignal<TabRow>) -> impl IntoElement {
    dynamic(move || match row.with(|row| row.agent) {
        Some(kind) => octarium_ui_terminal::view::agent_icon(kind).into_element(),
        None => style::icon("message-square").into_element(),
    })
}
