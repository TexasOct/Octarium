//! Interface language category. It emits the existing typed locale intent and
//! persists the same tag the store already validates; no catalog, message or
//! locale infrastructure is owned here.
use nsh_core::prelude::*;
use octarium_domain::settings::locale::{LocalePreference, SupportedLocale};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

use super::{
    copy::MessageId as T,
    panel::{self, Feedback, SettingsPanel},
};

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let copy = panel.copy;
    let mut options = view().flex_row().flex_wrap().gap(px(space::SM));
    options = options.child(option(panel.clone(), LocalePreference::System));
    for locale in SupportedLocale::ALL {
        options = options.child(option(panel.clone(), LocalePreference::Explicit(locale)));
    }
    view()
        .flex_col()
        .child(
            text(move || copy.text(T::SettingsLanguageHint))
                .modern_type(style::typography::SETTINGS_INTRO)
                .text_color(style::color(ColorRole::Muted))
                .mb(px(dimension::SETTINGS_PARAGRAPH_GAP)),
        )
        .child(options)
        .child(
            text(move || copy.text(T::SettingsLanguageNote))
                .modern_secondary()
                .mt(px(space::LG)),
        )
        .child(panel::footer(
            panel,
            |feedback| feedback.locale.clone(),
            T::LocaleAccessibility,
        ))
}

fn option(panel: SettingsPanel, value: LocalePreference) -> impl IntoElement {
    let feedback = panel.feedback;
    let copy = panel.copy;
    let composing = panel.interaction_blocked();
    let choose = panel;
    let name = label(value);
    style::label_action("globe")
        .disabled(move || composing.get())
        .flex_1()
        .min_w(px(dimension::CONTROL_HEIGHT * 3.0))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::Border))
        .text_color(style::color(ColorRole::Muted))
        .selected(move || selected(&feedback.get(), value))
        .selected_style(|s| {
            s.bg(style::color(ColorRole::Selection))
                .text_color(style::color(ColorRole::Accent))
                .border_color(style::color(ColorRole::SelectionBorder))
        })
        .accessibility_label(move || {
            Some(
                copy.text(if value == LocalePreference::System {
                    T::LocaleSystemDefault
                } else {
                    name
                })
                .into(),
            )
        })
        .on_press(move || {
            if !composing.get() {
                choose.choose_locale(value);
            }
        })
        .child(text(move || {
            format!(
                "{}{}",
                copy.text(name),
                if selected(&feedback.get(), value) {
                    " ✓"
                } else {
                    ""
                }
            )
        }))
}

fn selected(feedback: &Feedback, value: LocalePreference) -> bool {
    LocalePreference::from_persisted(feedback.preferences.locale_override.as_deref()) == value
}

fn label(value: LocalePreference) -> T {
    match value {
        LocalePreference::System => T::AppearanceSystem,
        LocalePreference::Explicit(SupportedLocale::EnUs) => T::LocaleEnglish,
        LocalePreference::Explicit(SupportedLocale::ZhCn) => T::LocaleChinese,
    }
}
