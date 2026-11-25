//! Dock status decoration. The host owns the status; this only draws it.
use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, StatusLight, dimension};

/// A session or terminal agent tab's status, in the same grammar as a
/// workspace row: nothing while normal, a pulsing accent light while a turn is
/// open, a red light once it failed. A normal tab draws no mark and reserves no
/// slot, so quiet tabs stay as compact as their brand alone.
pub fn activity_dot(status: Memo<StatusLight>) -> impl IntoElement {
    when(
        move || status.get() != StatusLight::Normal,
        move || {
            view()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(dimension::TAB_STATUS_SLOT))
                .h(px(dimension::TAB_STATUS_SLOT))
                .child(style::status_light(status))
        },
    )
}
