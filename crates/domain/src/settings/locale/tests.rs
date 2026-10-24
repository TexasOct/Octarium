use super::{LocalePreference, SupportedLocale};

#[test]
fn candidates_are_narrow_and_case_insensitive() {
    for candidate in ["en", "EN_us", "en-GB", "zh", "ZH_cn", "zh-SG", "zh-Hans-CN"] {
        assert!(
            SupportedLocale::from_candidate(candidate).is_some(),
            "{candidate}"
        );
    }
    for candidate in [
        "zh-TW",
        "zh-HK",
        "zh-MO",
        "zh-Hant",
        "zh-Hant-TW",
        "zh-Latn",
        "fr",
        "zh--CN",
        "zh_CN.UTF-8",
    ] {
        assert_eq!(
            SupportedLocale::from_candidate(candidate),
            None,
            "{candidate}"
        );
    }
    assert_eq!(
        SupportedLocale::from_candidate("en-GB"),
        Some(SupportedLocale::EnUs)
    );
    assert_eq!(SupportedLocale::from_candidate("zh-Hans-TW"), None);
}

#[test]
fn invalid_override_is_system_without_mutating_source() {
    assert_eq!(
        LocalePreference::from_persisted(Some("future-Latn")),
        LocalePreference::System
    );
    assert_eq!(
        LocalePreference::Explicit(SupportedLocale::ZhCn).persisted_override(),
        Some("zh-CN")
    );
}
