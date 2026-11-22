use super::{Page, matches_caption};

#[test]
fn category_search_trims_and_matches_current_caption_case_insensitively() {
    assert!(matches_caption("Code highlighting", "  coDE  "));
    assert!(matches_caption("代码高亮", " 高亮 "));
    assert!(matches_caption("Language", "  "));
    assert!(!matches_caption("代码高亮", "code"));
    assert!(!matches_caption("Appearance", "font"));
}

#[test]
fn groups_expose_only_existing_categories_with_stable_typed_titles() {
    use octarium_i18n::message::MessageId as T;
    let pages = Page::INTERFACE
        .into_iter()
        .chain(Page::PREFERENCES)
        .collect::<Vec<_>>();
    assert_eq!(
        pages,
        [
            Page::Appearance,
            Page::Fonts,
            Page::Syntax,
            Page::Language,
            Page::Shortcuts
        ]
    );
    assert_eq!(
        pages.into_iter().map(Page::caption).collect::<Vec<_>>(),
        [
            T::SettingsAppearance,
            T::SettingsFonts,
            T::SettingsCodeHighlighting,
            T::LocaleAccessibility,
            T::SettingsShortcuts,
        ]
    );
}
