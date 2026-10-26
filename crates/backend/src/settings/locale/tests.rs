use std::cell::Cell;

use super::{resolve_locale, select_preference};
use crate::{
    domain::settings::locale::{LocalePreference, SupportedLocale},
    settings::os_locale::OsLocaleSource,
};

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
