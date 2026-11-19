//! One bounded, independently scrolling shelf outside the native editor/actions.
use nsh_core::prelude::*;
use octarium_ui_theme::style::space;

use super::{Translations, permissions, selectors};
use crate::composer::state::{Composer, ComposerModel};

pub(super) fn controls<M: ComposerModel>(
    state: Composer<M>,
    available_height: Signal<f32>,
    short: Memo<bool>,
    copy: Translations,
) -> impl IntoElement {
    let current = state.current();
    let feedback = selectors::settings_feedback(state.clone());
    super::observe_feedback(move || {
        (
            current.get().map(|row| row.key.clone()),
            vec![(octarium_i18n::message::UiText::verbatim(feedback.get()), {
                use octarium_ui_theme::design::FeedbackLevel;
                current.get().map_or(FeedbackLevel::Info, |row| {
                    if row
                        .session_settings
                        .connect
                        .as_ref()
                        .is_some_and(|c| c.error.is_some())
                        || [&row.session_settings.model, &row.session_settings.thinking]
                            .into_iter()
                            .flatten()
                            .any(|c| c.error.is_some())
                    {
                        FeedbackLevel::Error
                    } else {
                        FeedbackLevel::Info
                    }
                })
            })],
        )
    });
    octarium_ui_theme::style::quiet_scroll()
        .flex_none()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
        .max_h(move || {
            px((available_height.get() * 0.20).min(if short.get() { 80.0 } else { 160.0 }))
        })
        .style_when(
            move || {
                current.get().is_none_or(|row| {
                    row.permissions.is_empty() && row.session_settings.connect.is_none()
                })
            },
            |s| s.hidden(),
        )
        .child(
            view()
                .flex_col()
                .min_w(px(0.0))
                .gap(px(space::XS))
                .px(px(space::XS))
                .pb(px(space::XS))
                .child(selectors::session_controls(state.clone(), copy))
                .child(permissions::permissions(state, copy)),
        )
}
