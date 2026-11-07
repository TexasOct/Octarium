//! Preference policy: explicit override, ordered OS candidates, then English.

use octarium_domain::settings::locale::{LocalePreference, SupportedLocale};

use crate::os_locale::OsLocaleSource;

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
mod tests;
