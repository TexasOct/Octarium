//! One bounded, independently scrolling shelf outside the native editor/actions.
use nsh_core::prelude::*;

use super::{permissions, queue};
use crate::nsh::ui::state::ViewState;

pub(super) fn controls(
    state: ViewState,
    available_height: Signal<f32>,
    short: Memo<bool>,
) -> impl IntoElement {
    let visible = state.clone();
    scroll()
        .flex_none()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
        .max_h(move || {
            px((available_height.get() * 0.20).min(if short.get() { 80.0 } else { 160.0 }))
        })
        .style_when(
            move || {
                visible.current.get().is_none_or(|row| {
                    row.permissions.is_empty()
                        && row.permission_timeout.is_none()
                        && row.recovery_status.is_empty()
                        && row.stop.status.is_empty()
                        && row.agent.control.is_none()
                        && row.session_settings.model.is_none()
                        && row.session_settings.thinking.is_none()
                })
            },
            |s| s.hidden(),
        )
        .child(
            view()
                .flex_col()
                .min_w(px(0.0))
                .gap_2()
                .px_2()
                .child(crate::nsh::ui::settings::session_controls::session_controls(state.clone()))
                .child(queue::status(state.clone()))
                .child(permissions::permissions(state)),
        )
}
