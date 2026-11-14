//! Trailing factual metadata: diagnostics/count, elapsed duration, then outcome.
use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use crate::{
    domain::ActivityState,
    rows::{ActivityVisual, TranscriptRow},
};

pub(in crate::view) fn outcome(row: &TranscriptRow) -> Option<(&'static str, ColorRole)> {
    use ActivityState::*;
    if row.activity_visual != ActivityVisual::Tool {
        return None;
    }
    if matches!(
        row.activity_state,
        Some(ActivityState::Queued | ActivityState::Running | ActivityState::WaitingForInput)
    ) {
        return None;
    }
    if row.error {
        return Some(("circle-x", ColorRole::Danger));
    }
    match row.activity_state? {
        Succeeded => Some(("circle-check", ColorRole::Success)),
        Failed => Some(("circle-x", ColorRole::Danger)),
        Cancelled => Some(("ban", ColorRole::Muted)),
        Interrupted => Some(("circle-minus", ColorRole::Warning)),
        Queued | Running | WaitingForInput => None,
    }
}

pub(in crate::view) fn visible_status(row: &TranscriptRow) -> &str {
    if row.activity_visual == ActivityVisual::Tool
        && row.activity_state == Some(ActivityState::Succeeded)
        && !row.error
    {
        ""
    } else {
        &row.status
    }
}

pub(super) fn visible_activity_status(row: &TranscriptRow) -> &str {
    if row.activity_visual == ActivityVisual::Group
        && !matches!(
            row.activity_state,
            Some(ActivityState::Queued | ActivityState::Running | ActivityState::WaitingForInput)
        )
    {
        ""
    } else {
        &row.activity_status
    }
}

pub(super) fn metadata(row: ReadSignal<TranscriptRow>, running: Memo<bool>) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(space::XS))
        .modern_type(typography::TOOL_META)
        .text_color(move || {
            style::color(
                if row.with(|row| row.error && row.activity_visual != ActivityVisual::Group) {
                    ColorRole::Danger
                } else {
                    ColorRole::Quiet
                },
            )
        })
        .child(
            text(move || row.with(|row| visible_status(row).to_owned())).style_when(
                move || row.with(|row| visible_status(row).is_empty()),
                |s| s.hidden(),
            ),
        )
        .child(
            text(move || row.with(|row| visible_activity_status(row).to_owned())).style_when(
                move || {
                    row.with(|row| {
                        visible_activity_status(row).is_empty()
                            || (row.activity_state == Some(ActivityState::Succeeded) && !row.error)
                    })
                },
                |s| s.hidden(),
            ),
        )
        .child(
            text(move || {
                row.with(|row| {
                    row.execution_duration
                        .map(crate::work_time::duration_text)
                        .unwrap_or_default()
                })
            })
            .min_w(px(dimension::TOOL_DURATION_MIN))
            .text_right()
            .tabular_nums()
            .style_when(
                move || row.with(|row| row.activity_visual != ActivityVisual::Tool),
                |s| s.hidden(),
            ),
        )
        .child(
            // This fixed slot survives Running -> terminal updates. Native
            // animation is removed on settlement and on live reduced-motion changes.
            view()
                .w(px(dimension::ACTIVITY_ICON))
                .h(px(dimension::ACTIVITY_ICON))
                .flex_none()
                .child(
                    style::icon("loader-circle")
                        .w_full()
                        .h_full()
                        .text_color(style::color(ColorRole::Accent))
                        .style_when(move || !running.get(), |s| s.hidden())
                        .style_when(
                            move || running.get() && !reduce_motion(),
                            |s| s.animate_spin(),
                        )
                        .accessibility_elements_hidden(true),
                )
                .child(each(
                    move || {
                        row.with(|row| {
                            outcome(row)
                                .map(|(name, _)| name)
                                .into_iter()
                                .collect::<Vec<_>>()
                        })
                    },
                    |name| *name,
                    move |name, _| {
                        style::icon(name.get_untracked())
                            .w(px(dimension::ACTIVITY_ICON))
                            .h(px(dimension::ACTIVITY_ICON))
                            .text_color(move || {
                                style::color(row.with(|row| {
                                    outcome(row).map_or(ColorRole::Quiet, |(_, color)| color)
                                }))
                            })
                            .accessibility_elements_hidden(true)
                    },
                ))
                .style_when(
                    move || {
                        row.with(|row| {
                            !matches!(
                                row.activity_visual,
                                ActivityVisual::Tool | ActivityVisual::Group
                            )
                        })
                    },
                    |s| s.hidden(),
                ),
        )
        .into_element()
}
