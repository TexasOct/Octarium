//! Per-window locale selection and the persistent shell menu.

use crate::domain::settings::locale::{LocalePreference, SupportedLocale};
use crate::i18n::{I18n, message::MessageId};
use crate::persistence::UiStateV3;
use crate::settings::{locale::select_preference, os_locale::SystemLocales};
use crate::ui::app::AppView;
use gpui_kit::{Context, Window};
use std::{cell::RefCell, rc::Rc};

mod menu;
mod selection_guard;
#[cfg(test)]
pub(in crate::ui) use selection_guard::LocaleSelectionGuard;
pub(in crate::ui) use selection_guard::register as register_locale_selection_guard;

/// One window's resolved language. A pending choice wins over the asynchronous
/// metadata load, including an explicit choice of System (represented by None
/// in the persisted field).
pub(in crate::ui) struct LocaleUiState {
    pub(in crate::ui) preference: LocalePreference,
    pub(in crate::ui) i18n: I18n,
    pub(in crate::ui) pending_override: Option<LocalePreference>,
    menu: Rc<RefCell<menu::MenuState>>,
}

impl LocaleUiState {
    pub(super) fn reset_selector(&mut self) {
        self.menu.borrow_mut().reset();
    }

    pub(in crate::ui) fn new() -> Self {
        let (preference, locale) = select_preference(LocalePreference::System, &SystemLocales);
        Self {
            preference,
            i18n: I18n::new(locale),
            pending_override: None,
            menu: Rc::default(),
        }
    }

    /// Called after startup has replaced `saved.metadata`, before scheduling a
    /// merged snapshot. No unsupported stored tag is erased unless the user
    /// actually selected another preference during the load.
    pub(in crate::ui) fn apply_loaded_metadata(&mut self, metadata: &mut UiStateV3) -> bool {
        let pending = self.pending_override.take();
        if let Some(preference) = pending {
            metadata.locale_override = preference.persisted_override().map(str::to_owned);
        }
        let preference = LocalePreference::from_persisted(metadata.locale_override.as_deref());
        let (_, locale) = select_preference(preference, &SystemLocales);
        self.preference = preference;
        self.i18n.set_locale(locale);
        pending.is_some()
    }

    pub(in crate::ui) fn text(&mut self, id: MessageId) -> String {
        self.i18n.tr(id, &[])
    }

    pub(in crate::ui) fn resolved_locale(&self) -> SupportedLocale {
        self.i18n.locale()
    }
}

impl AppView {
    #[cfg(test)]
    pub(in crate::ui) fn locale_menu_probe(
        &self,
    ) -> Option<
        gpui_kit::WeakEntity<
            gpui_kit::component::select::SelectState<
                crate::ui::components::selector::Choices<LocalePreference>,
            >,
        >,
    > {
        self.locale.menu.borrow().menu_handle()
    }
    #[cfg(test)]
    pub(in crate::ui) fn locale_selector_open(&self, cx: &gpui_kit::App) -> bool {
        self.locale.menu.borrow().is_open(cx)
    }

    pub(in crate::ui) fn select_locale(
        &mut self,
        preference: LocalePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        let (preference, resolved) = select_preference(preference, &SystemLocales);
        let changed = self.locale.preference != preference;
        let persisted = preference.persisted_override().map(str::to_owned);
        let persisted_changed = self.saved.metadata.locale_override != persisted;
        if !self.saved.metadata_ready || self.saved.client_preferences.is_none() {
            self.locale.pending_override = Some(preference);
        }
        self.locale.preference = preference;
        self.locale.i18n.set_locale(resolved);
        self.saved.metadata.locale_override = persisted;
        self.apply_locale_to_retained(window, cx);
        if self.saved.metadata_ready
            && (changed || persisted_changed)
            && let Err(error) = self.schedule_client_preferences()
        {
            self.show_settings_save_error(error);
        }
        // The AppView, dock, Pi supervisor and retained panel/scroller entities
        // remain in place. The integration hook refreshes each owner's copy.
        window.refresh();
        cx.notify();
    }

    /// The trigger is always rendered in the center shell, independent of
    /// whether either side panel is visible. gpui-kit owns the popover's
    /// placement, focus restoration and dismiss behavior.
    pub(in crate::ui) fn render_locale_selector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement + use<> {
        let accessibility = self.locale.text(MessageId::LocaleAccessibility);
        let entries = [
            (
                LocalePreference::System,
                self.locale.text(MessageId::LocaleSystemDefault),
            ),
            (
                LocalePreference::Explicit(SupportedLocale::EnUs),
                self.locale.text(MessageId::LocaleEnglish),
            ),
            (
                LocalePreference::Explicit(SupportedLocale::ZhCn),
                self.locale.text(MessageId::LocaleChinese),
            ),
        ];
        let selected = self.locale.preference;
        menu::render(
            self.locale.menu.clone(),
            accessibility,
            entries,
            selected,
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_merges_early_system_selection_over_stored_explicit() {
        let mut ui = LocaleUiState::new();
        let mut metadata = UiStateV3 {
            locale_override: Some("zh-CN".into()),
            ..UiStateV3::default()
        };
        ui.pending_override = Some(LocalePreference::System);
        assert!(ui.apply_loaded_metadata(&mut metadata));
        assert_eq!(metadata.locale_override, None);
        assert_eq!(ui.preference, LocalePreference::System);
        assert_eq!(ui.pending_override, None);
    }

    #[test]
    fn unsupported_stored_value_does_not_rewrite_metadata() {
        let mut ui = LocaleUiState::new();
        let mut metadata = UiStateV3 {
            locale_override: Some("future-Latn".into()),
            ..UiStateV3::default()
        };
        assert!(!ui.apply_loaded_metadata(&mut metadata));
        assert_eq!(metadata.locale_override.as_deref(), Some("future-Latn"));
        assert_eq!(ui.preference, LocalePreference::System);
    }

    #[test]
    fn early_explicit_choice_overrides_stored_language_without_losing_other_settings() {
        let mut ui = LocaleUiState::new();
        let mut metadata = UiStateV3 {
            locale_override: Some("en-US".into()),
            ..UiStateV3::default()
        };
        let appearance = metadata.appearance;
        ui.pending_override = Some(LocalePreference::Explicit(SupportedLocale::ZhCn));
        assert!(ui.apply_loaded_metadata(&mut metadata));
        assert_eq!(metadata.locale_override.as_deref(), Some("zh-CN"));
        assert_eq!(ui.resolved_locale(), SupportedLocale::ZhCn);
        assert_eq!(metadata.appearance, appearance);
    }
}
