//! History feedback is outside the transcript extent to keep prepend geometry stable.

use crate::transcript::{HistoryLoad, PagingFeedback};
use nsh_core::{element::timer, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

pub fn history_feedback(feedback: PagingFeedback) -> impl IntoElement {
    let PagingFeedback {
        status,
        has_earlier,
        local_failure,
        at_start,
        at_newer_edge,
        has_newer,
        load_newer,
        retry,
        copy,
    } = feedback;
    let pending = computed(move || {
        at_start.get()
            && status
                .and_then(|status| status.get())
                .is_some_and(|status| status.load.is_loading_earlier())
    });
    // This overlay is a sibling of the scroll, not part of its extent. Fast
    // reads have no visual loading flash. Ending a request disposes its delay.
    let earlier = view()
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
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .h(px(26.0))
                            .px(px(space::MD))
                            .pointer_events(PointerEvents::None)
                            .rounded_full()
                            .bg(style::color(ColorRole::Overlay))
                            .border(px(dimension::BORDER))
                            .border_color(style::color(ColorRole::SoftBorder))
                            .shadow_sm()
                            .accessible(true)
                            .role(AccessibilityRole::Progressbar)
                            .label(move || {
                                copy.with(|i18n| {
                                    i18n.borrow_mut().tr(MessageId::SessionHistoryLoading, &[])
                                })
                            })
                            .child(
                                style::wave_dots(3.8, 12.0, || true)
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
                nsh_base::button()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .flex_none()
                    .h(px(26.0))
                    .px(px(space::MD))
                    .gap(px(space::XS + 2.0))
                    .rounded_full()
                    .bg(style::color(ColorRole::Overlay))
                    .border(px(dimension::BORDER))
                    .border_color(style::tint(ColorRole::Warning, 0.28))
                    .shadow_sm()
                    .text_color(style::color(ColorRole::Body))
                    .modern_type(typography::TOOL_META)
                    .hover(|s| {
                        s.bg(style::color(ColorRole::Raised))
                            .border_color(style::tint(ColorRole::Warning, 0.45))
                    })
                    .active(|s| s.bg(style::color(ColorRole::Hover)))
                    .on_press(move || retry())
                    .child(
                        style::icon("refresh-cw")
                            .w(px(12.0))
                            .h(px(12.0))
                            .text_color(style::color(ColorRole::Warning))
                            .accessibility_elements_hidden(true),
                    )
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::SessionHistoryFailed, &[])
                            })
                        })
                        .modern_type(typography::TOOL_META)
                        .text_color(style::color(ColorRole::Body)),
                    )
            },
        ));
    let newer = view()
        .absolute()
        .bottom(px(space::SM))
        .left(px(0.0))
        .right(px(0.0))
        .flex_row()
        .justify_center()
        .pointer_events(PointerEvents::BoxNone)
        .child(when(
            move || at_newer_edge.get() && has_newer.is_some_and(|has| has.get()),
            move || {
                let load_newer = load_newer.clone();
                nsh_base::button()
                    .h(px(26.0))
                    .px(px(space::MD))
                    .rounded_full()
                    .bg(style::color(ColorRole::Overlay))
                    .disabled(move || {
                        status
                            .and_then(|s| s.get())
                            .is_some_and(|s| s.load.is_loading())
                    })
                    .on_press(move || load_newer())
                    .child(
                        text(move || {
                            let id = match status.and_then(|s| s.get()).map(|s| s.load) {
                                Some(HistoryLoad::LoadingNewer) => MessageId::SessionHistoryLoading,
                                Some(HistoryLoad::Failed(_)) => MessageId::SessionHistoryFailed,
                                _ => MessageId::SessionHistoryLoadNewer,
                            };
                            copy.with(|i18n| i18n.borrow_mut().tr(id, &[]))
                        })
                        .modern_type(typography::TOOL_META),
                    )
            },
        ));
    view()
        .absolute()
        .inset(px(0.0))
        .pointer_events(PointerEvents::BoxNone)
        .child(earlier)
        .child(newer)
}
