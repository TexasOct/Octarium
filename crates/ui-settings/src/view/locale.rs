//! Language page leaves: retained locale selector, menu open state and reset.
use std::rc::Rc;

#[cfg(test)]
use gpui_kit::App;
#[cfg(test)]
use gpui_kit::component::select::SelectState;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window,
    component::StyledExt as _, div, px,
};
#[cfg(test)]
use octarium_component::selector::Choices;
use octarium_component::{selector::Choice, settings::value_select};
use octarium_domain::settings::locale::{LocalePreference, SupportedLocale};
use octarium_i18n::message::MessageId;

use super::SettingsView;
use crate::SettingsIntent;

/// Language selection uses the same retained Kit Select as other value controls.
pub(super) fn page(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let tokens = octarium_ui_theme::MaterialTokens::current(cx);
    let hint = view.i18n.tr(MessageId::SettingsLanguageHint, &[]);
    let note = view.i18n.tr(MessageId::SettingsLanguageNote, &[]);
    let accessibility = view.i18n.tr(MessageId::LocaleAccessibility, &[]);
    let mut entries = Vec::new();
    for (index, (preference, key)) in [
        (LocalePreference::System, MessageId::LocaleSystemDefault),
        (
            LocalePreference::Explicit(SupportedLocale::EnUs),
            MessageId::LocaleEnglish,
        ),
        (
            LocalePreference::Explicit(SupportedLocale::ZhCn),
            MessageId::LocaleChinese,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        entries.push(Choice::new(
            format!("locale-{index}"),
            preference,
            view.i18n.tr(key, &[]),
        ));
    }
    let weak = cx.weak_entity();
    let selected = LocalePreference::from_persisted(view.preferences().locale_override.as_deref());
    let selector = view.locale_selector.sync(
        entries,
        Some(selected),
        true,
        Rc::new(move |preference, window, cx| {
            // Commit after the popup's own event dispatch releases the view, so
            // closing it can restore focus without re-entering this entity.
            let weak = weak.clone();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.select(SettingsIntent::Locale(preference), window, cx);
                    view.close_locale_menu(window, cx);
                });
            });
        }),
        window,
        cx,
    );
    // The trigger itself owns focus; space opens the popup like a list box.
    let keyboard = cx.weak_entity();
    let trigger = div()
        .w_full()
        .max_w(px(360.))
        .min_w_0()
        .on_key_down(move |event: &gpui_kit::KeyDownEvent, window, cx| {
            if event.keystroke.key == "space" {
                let _ = keyboard.update(cx, |view, cx| {
                    if !view.locale_selector.is_open(cx) {
                        view.locale_selector.open(window, cx);
                        cx.stop_propagation();
                    }
                });
            }
        })
        // Opening the popup dispatches Confirm at the trigger. It must not
        // reach the host dialog's default action.
        .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
        .child(value_select(
            "locale-selector",
            &selector,
            accessibility,
            cx,
        ));
    div()
        .v_flex()
        .gap(octarium_ui_theme::spacing::LG)
        .text_size(octarium_ui_theme::typography::BODY_SMALL.size)
        .line_height(octarium_ui_theme::typography::BODY_SMALL.line_height)
        .text_color(tokens.on_surface_variant)
        .child(hint)
        .child(trigger)
        .child(
            div()
                .text_size(octarium_ui_theme::typography::BODY_SMALL.size)
                .line_height(octarium_ui_theme::typography::BODY_SMALL.line_height)
                .text_color(tokens.on_surface_variant)
                .child(note),
        )
}

impl SettingsView {
    /// Commit already dismissed the popup; the trigger keeps keyboard access.
    pub(super) fn close_locale_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.locale_selector.close(window, cx);
    }

    #[cfg(test)]
    pub(super) fn locale_menu_open(&self, cx: &App) -> bool {
        self.locale_selector.is_open(cx)
    }

    #[cfg(test)]
    pub(super) fn locale_menu_handle(
        &self,
    ) -> Option<gpui_kit::WeakEntity<SelectState<Choices<LocalePreference>>>> {
        self.locale_selector
            .state
            .as_ref()
            .map(|state| state.downgrade())
    }
}

pub(super) fn reset(view: &mut SettingsView) {
    view.locale_selector = Default::default();
}
