//! History feedback is outside the transcript extent to keep prepend geometry stable.

use nsh_core::{element::timer, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_message::view::transcript::{HistoryLoad, PagingFeedback};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, space};

pub fn history_feedback(feedback: PagingFeedback) -> impl IntoElement {
    let PagingFeedback {
        status,
        has_earlier,
        local_failure,
        at_start,
        retry,
        copy,
    } = feedback;
    let pending = computed(move || {
        at_start.get()
            && status
                .and_then(|status| status.get())
                .is_some_and(|status| status.load.is_loading())
    });
    // This overlay is a sibling of the scroll, not part of its extent. Fast
    // reads have no visual loading flash. Ending a request disposes its delay.
    view()
        .absolute()
        .pointer_events(PointerEvents::BoxNone)
        .top(px(space::SM))
        .left(px(0.0))
        .right(px(0.0))
        .flex_row()
        .justify_center()
        .child(when(
            move || pending.get(),
            move || {
                let visible = signal(false);
                spawn(async move {
                    timer(std::time::Duration::from_millis(300)).await;
                    visible.set(true);
                });
                when(
                    move || visible.get(),
                    move || {
                        view()
                            .p(px(space::SM))
                            .pointer_events(PointerEvents::None)
                            .rounded_full()
                            .bg(style::color(ColorRole::Raised))
                            .accessible(true)
                            .role(AccessibilityRole::Progressbar)
                            .label(move || {
                                copy.with(|i18n| {
                                    i18n.borrow_mut().tr(MessageId::SessionHistoryLoading, &[])
                                })
                            })
                            .child(
                                style::icon("loader-circle")
                                    .w(px(dimension::TOOL_ICON))
                                    .h(px(dimension::TOOL_ICON))
                                    .text_color(style::color(ColorRole::Muted))
                                    .style_when(|| !reduce_motion(), |s| s.animate_spin())
                                    .accessibility_elements_hidden(true),
                            )
                    },
                )
            },
        ))
        // Failure is actionable, but does not auto-retry on every wheel tick.
        // A refused admission never reaches the pager's load status, so the
        // local failure scope stands in for it without touching the lane.
        .child(when(
            move || {
                at_start.get()
                    && has_earlier.is_some_and(|has_earlier| has_earlier.get())
                    && !pending.get()
                    && (local_failure.get()
                        || status
                            .and_then(|status| status.get())
                            .is_some_and(|status| matches!(status.load, HistoryLoad::Failed(_))))
            },
            move || {
                let retry = retry.clone();
                style::label_action("refresh-cw")
                    .bg(style::color(ColorRole::Raised))
                    .rounded(px(shape::CONTROL))
                    .on_press(move || retry())
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                let message = match status.and_then(|status| status.get()) {
                                    Some(status)
                                        if status.load
                                            == HistoryLoad::Failed(
                                                octarium_api::ErrorCode::Backpressure,
                                            ) =>
                                    {
                                        MessageId::SessionHistoryWindowFull
                                    }
                                    Some(status) if status.stale => {
                                        MessageId::SessionHistoryResetRequired
                                    }
                                    _ => MessageId::SessionHistoryFailed,
                                };
                                i18n.borrow_mut().tr(message, &[])
                            })
                        })
                        .modern_secondary(),
                    )
            },
        ))
}
