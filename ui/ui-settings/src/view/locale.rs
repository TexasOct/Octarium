//! Interface language category. The selector emits the existing typed locale
//! intent; persistence and unsupported-tag handling remain with the store.
use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;
use octarium_domain::settings::locale::{LocalePreference, SupportedLocale};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

use super::{copy::MessageId as T, panel::SettingsPanel};

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let copy = panel.copy;
    let feedback = panel.feedback;
    let composing = panel.composing;
    let search_composing = panel.search_composing;
    let picker_open = panel.font_picker_open;
    let expanded = signal(false);
    let import_picker_open = panel.syntax_picker_open;
    let blocked =
        computed(move || composing.get() || search_composing.get() || import_picker_open.get());
    let choose = panel;
    view()
        .flex_col()
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(dimension::SETTINGS_ROW_GAP))
                .py(px(dimension::SETTINGS_ROW_INSET_Y))
                .style_when(
                    || window().width.0 <= dimension::SETTINGS_STACK_WINDOW,
                    |s| s.flex_col().items_stretch(),
                )
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            text(move || copy.text(T::LocaleAccessibility))
                                .modern_type(style::typography::SETTINGS_TITLE)
                                .font_weight(style::weight::EMPHASIS),
                        )
                        .child(
                            text(move || copy.text(T::SettingsLanguageHint))
                                .modern_type(style::typography::SETTINGS_INTRO)
                                .text_color(style::color(ColorRole::Muted))
                                .mt(px(space::XS)),
                        ),
                )
                .child(
                    style::settings_select()
                        .items(move || {
                            [LocalePreference::System]
                                .into_iter()
                                .chain(SupportedLocale::ALL.map(LocalePreference::Explicit))
                                .map(|value| SelectItem::new(key(value), copy.text(label(value))))
                                .collect::<Vec<_>>()
                        })
                        .value(move || {
                            SelectValue::Controlled(Some(
                                key(LocalePreference::from_persisted(
                                    feedback.get().preferences.locale_override.as_deref(),
                                ))
                                .into(),
                            ))
                        })
                        .disabled(move || blocked.get())
                        .accessibility_label(move || {
                            Some(copy.text(T::SettingsLanguageHint).into())
                        })
                        .on_open_change(move |event: &nsh_base::SelectEvent| {
                            if let nsh_base::SelectEvent::OpenChange(open, _) = event {
                                expanded.set(*open);
                                picker_open.set(*open);
                            }
                        })
                        .on_change(move |value: &Option<SharedString>| {
                            if blocked.get() {
                                return;
                            }
                            let locale = match value.as_deref() {
                                Some("system") => LocalePreference::System,
                                Some("en-US") => LocalePreference::Explicit(SupportedLocale::EnUs),
                                Some("zh-CN") => LocalePreference::Explicit(SupportedLocale::ZhCn),
                                _ => return,
                            };
                            choose.choose_locale(locale);
                        })
                        .trigger(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(space::SM))
                                .w_full()
                                .modern_value_field()
                                .hover(|s| s.border_color(style::color(ColorRole::Muted)))
                                .focus(|s| s.border_color(style::color(ColorRole::Focus)))
                                .style_when(
                                    move || expanded.get(),
                                    |s| {
                                        s.bg(style::color(ColorRole::Selection))
                                            .border_color(style::color(ColorRole::Accent))
                                    },
                                )
                                .child(
                                    style::icon("globe").text_color(style::color(ColorRole::Quiet)),
                                )
                                .child(
                                    text(move || {
                                        copy.text(label(LocalePreference::from_persisted(
                                            feedback.get().preferences.locale_override.as_deref(),
                                        )))
                                    })
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate(),
                                )
                                .child(style::icon("chevron-down")),
                        ),
                ),
        )
        .child(
            text(move || copy.text(T::SettingsLanguageNote))
                .modern_type(style::typography::SETTINGS_NOTE)
                .text_color(style::color(ColorRole::Muted)),
        )
}

fn key(value: LocalePreference) -> &'static str {
    match value {
        LocalePreference::System => "system",
        LocalePreference::Explicit(SupportedLocale::EnUs) => "en-US",
        LocalePreference::Explicit(SupportedLocale::ZhCn) => "zh-CN",
    }
}

fn label(value: LocalePreference) -> T {
    match value {
        LocalePreference::System => T::AppearanceSystem,
        LocalePreference::Explicit(SupportedLocale::EnUs) => T::LocaleEnglish,
        LocalePreference::Explicit(SupportedLocale::ZhCn) => T::LocaleChinese,
    }
}
