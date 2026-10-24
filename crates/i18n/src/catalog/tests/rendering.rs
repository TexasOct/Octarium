//! Runtime rendering: verbatim external text and deduplicated fallback diagnostics.

use crate::catalog::{Catalog, load};
use crate::message::{MessageId, UiText, UiValue};
use minipi_domain::settings::locale::SupportedLocale;

#[test]
fn external_text_is_not_looked_up_or_modified() {
    let mut catalog = Catalog::new();
    let payload = "用户 /tmp/🦀\nraw: { $not-a-key }";
    assert_eq!(
        catalog.render(SupportedLocale::ZhCn, &UiText::verbatim(payload)),
        payload
    );
    let wrapped = UiText::message(MessageId::CoreReadFailed)
        .with_arg("path", UiValue::Text(payload.into()))
        .with_arg("reason", UiValue::Text("ENOENT".into()));
    assert!(
        catalog
            .render(SupportedLocale::ZhCn, &wrapped)
            .contains(payload)
    );
}

#[test]
fn deduplicates_fallback_diagnostics() {
    let mut catalog = Catalog::new();
    catalog.chinese = load(SupportedLocale::ZhCn, "", &mut catalog.diagnostics);
    for _ in 0..2 {
        assert_eq!(
            catalog.tr(SupportedLocale::ZhCn, MessageId::LocaleTooltip, &[]),
            "Choose language"
        );
    }
    assert_eq!(
        catalog
            .diagnostics()
            .iter()
            .filter(|d| d.key == "locale-tooltip")
            .count(),
        1
    );
}
