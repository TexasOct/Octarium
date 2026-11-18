//! History demand follows upward reading intent; its feedback never occupies a
//! message row or changes the list's measured prepend anchor.
use nsh_core::{element::timer, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, space};

use super::HistoryPaging;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct EdgeAnchor {
    pub row: octarium_ui_message::rows::RowId,
    pub intra: f32,
    pub scroll_y: f32,
    pub revision: u64,
    /// JumpLatest epoch observed when the request was issued. A newer epoch
    /// invalidates the anchor without relying on wheel generation counters.
    pub latest_revision: u64,
    /// Latest request that adopted this anchor. A restore from an older page
    /// must not clear an anchor that a newer in-flight request still needs.
    pub request: u64,
}

pub(super) fn loading(load: crate::HistoryLoad) -> bool {
    matches!(
        load,
        crate::HistoryLoad::LoadingTail | crate::HistoryLoad::LoadingOlder
    )
}

pub(super) fn can_request(
    has_earlier: bool,
    load: Option<crate::HistoryLoad>,
    explicit_retry: bool,
) -> bool {
    has_earlier
        && !load.is_some_and(|load| {
            loading(load) || (!explicit_retry && matches!(load, crate::HistoryLoad::Failed(_)))
        })
}

/// Start before the reader reaches the hard edge, without treating size-only
/// callbacks (including a completed prepend) as another request.
pub(super) fn should_prefetch(
    stable_geometry: bool,
    previous_y: f32,
    y: f32,
    viewport_height: f32,
    has_earlier: bool,
    load: Option<crate::HistoryLoad>,
) -> bool {
    stable_geometry
        && y < previous_y
        && y <= (viewport_height * 0.75).max(space::LG * 4.0)
        && has_earlier
        && !load.is_some_and(|load| loading(load) || matches!(load, crate::HistoryLoad::Failed(_)))
}

pub(super) fn feedback(
    paging: Option<HistoryPaging>,
    at_start: Signal<bool>,
    retry: std::rc::Rc<dyn Fn()>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let status = paging.as_ref().map(|paging| paging.status);
    let pending = computed(move || {
        at_start.get()
            && status
                .and_then(|status| status.get())
                .is_some_and(|status| loading(status.load))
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
        .child(when(
            move || {
                at_start.get()
                    && status
                        .and_then(|status| status.get())
                        .is_some_and(|status| matches!(status.load, crate::HistoryLoad::Failed(_)))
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
                                i18n.borrow_mut().tr(MessageId::SessionHistoryFailed, &[])
                            })
                        })
                        .modern_secondary(),
                    )
            },
        ))
}

#[cfg(test)]
mod tests;
