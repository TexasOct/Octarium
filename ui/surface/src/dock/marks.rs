//! Dock activity decoration. The host decides which results are unread.
use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, dimension};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivityMark {
    pub active: bool,
    pub waiting: bool,
    pub flash: bool,
    /// The color of a retained result, if any.
    pub result: Option<ColorRole>,
}

fn result_dot(mark: Memo<ActivityMark>) -> impl IntoElement + Styled {
    view()
        .flex_none()
        .w(px(dimension::TAB_STATUS_DOT))
        .h(px(dimension::TAB_STATUS_DOT))
        .rounded_full()
        .bg(move || style::color(mark.get().result.unwrap_or(ColorRole::Accent)))
}

/// Session-style dot with an animated halo around ongoing or recent activity.
pub fn activity_dot(mark: Memo<ActivityMark>) -> impl IntoElement {
    when(
        move || {
            let mark = mark.get();
            mark.active || mark.flash || mark.result.is_some()
        },
        move || {
            view()
                .flex_none()
                .relative()
                .items_center()
                .justify_center()
                .w(px(dimension::TAB_STATUS_SLOT))
                .h(px(dimension::TAB_STATUS_SLOT))
                .child(when(
                    move || {
                        let mark = mark.get();
                        mark.flash || (mark.active && mark.result.is_some())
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
                .child(result_dot(mark).style_when(
                    move || {
                        let mark = mark.get();
                        mark.result.is_none() && mark.active && !reduce_motion()
                    },
                    |s| s.animate_pulse(),
                ))
        },
    )
}

/// A tinted activity glyph with a result dot, independent of any brand art.
pub fn activity_glyph(icon: &'static str, mark: Memo<ActivityMark>) -> impl IntoElement {
    view()
        .flex_none()
        .relative()
        .child(
            style::icon(icon)
                .text_color(move || {
                    let mark = mark.get();
                    style::color(if mark.active || mark.flash {
                        ColorRole::Accent
                    } else if mark.waiting {
                        ColorRole::Warning
                    } else {
                        ColorRole::Text
                    })
                })
                .style_when(
                    move || {
                        let mark = mark.get();
                        (mark.active || mark.flash) && !reduce_motion()
                    },
                    |s| s.animate_pulse(),
                ),
        )
        .child(when(
            move || mark.get().result.is_some(),
            move || result_dot(mark).absolute().right(px(0.0)).bottom(px(0.0)),
        ))
}
