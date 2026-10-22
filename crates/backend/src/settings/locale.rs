//! Preference policy: explicit override, ordered OS candidates, then English.

use super::os_locale::OsLocaleSource;
use crate::domain::settings::locale::{LocalePreference, SupportedLocale};

pub fn resolve_locale<'a>(
    preference: LocalePreference,
    candidates: impl IntoIterator<Item = &'a str>,
) -> SupportedLocale {
    if let LocalePreference::Explicit(locale) = preference {
        return locale;
    }
    candidates
        .into_iter()
        .find_map(SupportedLocale::from_candidate)
        .unwrap_or(SupportedLocale::EnUs)
}

pub fn resolve_with_source(
    preference: LocalePreference,
    source: &impl OsLocaleSource,
) -> SupportedLocale {
    let candidates = source.preferred_locales();
    resolve_locale(preference, candidates.iter().map(String::as_str))
}

/// Selecting System clears the override. Resolve against *fresh* OS preferences
/// rather than reusing a cached locale from an earlier selection.
pub fn select_preference(
    preference: LocalePreference,
    source: &impl OsLocaleSource,
) -> (LocalePreference, SupportedLocale) {
    (preference, resolve_with_source(preference, source))
}

#[cfg(test)]
mod tests {
    use super::{resolve_locale, select_preference};
    use crate::domain::settings::locale::{LocalePreference, SupportedLocale};
    use crate::settings::os_locale::OsLocaleSource;
    use std::cell::Cell;

    struct Candidates(Cell<usize>);
    impl OsLocaleSource for Candidates {
        fn preferred_locales(&self) -> Vec<String> {
            self.0.set(self.0.get() + 1);
            vec!["zh-Hant-TW".into(), "fr-FR".into(), "ZH_sg".into()]
        }
    }

    #[test]
    fn ordered_candidates_and_fallback() {
        assert_eq!(
            resolve_locale(LocalePreference::System, ["zh-TW", "zh-Hans-CN"]),
            SupportedLocale::ZhCn
        );
        assert_eq!(
            resolve_locale(LocalePreference::System, ["fr", "zh-HK"]),
            SupportedLocale::EnUs
        );
        assert_eq!(
            resolve_locale(LocalePreference::Explicit(SupportedLocale::EnUs), ["zh-CN"]),
            SupportedLocale::EnUs
        );
    }

    #[test]
    fn clearing_override_rereads_os() {
        let source = Candidates(Cell::new(0));
        let (preference, locale) = select_preference(LocalePreference::System, &source);
        assert_eq!(preference.persisted_override(), None);
        assert_eq!(locale, SupportedLocale::ZhCn);
        assert_eq!(source.0.get(), 1);
    }
}
