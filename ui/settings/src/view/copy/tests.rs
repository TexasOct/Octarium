use super::*;

#[test]
fn fallback_does_not_construct_a_catalog_until_first_use_and_then_reuses_it() {
    let fallback = Fallback::default();
    assert!(fallback.catalog.get().is_none());
    assert_eq!(
        fallback.format(MessageId::LocaleTooltip, &[]),
        "Choose language"
    );
    let initial = fallback.catalog.get().unwrap().as_ptr();
    assert_eq!(
        fallback.format(MessageId::SettingsFontEntry, &[]),
        "Enter a family name"
    );
    assert_eq!(fallback.catalog.get().unwrap().as_ptr(), initial);
}
