//! Presentation budgets must not collapse the retained native editor.
use octarium_ui_theme::style::dimension;

use super::{native_textarea_height, textarea_height};
#[test]
fn native_wrapper_preserves_total_budget_and_asymmetric_insets() {
    assert_eq!(
        dimension::COMPOSER_NATIVE_TOP + dimension::COMPOSER_INSET_BOTTOM,
        dimension::COMPOSER_INSET_TOP
    );
    for height in [
        0.0,
        64.0,
        120.0,
        240.0,
        900.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        for short in [false, true] {
            for extras in [0.0, 64.0, 180.0] {
                let total = textarea_height(Some(100.0), height, short, extras);
                let native = native_textarea_height(total);
                assert!(native.is_finite() && native >= 0.0);
                assert_eq!(native + dimension::COMPOSER_NATIVE_TOP, total);
                assert!(native >= dimension::COMPOSER_LINE_MIN - dimension::COMPOSER_NATIVE_TOP);
            }
        }
    }
    assert_eq!(native_textarea_height(0.0), 0.0);
    assert_eq!(native_textarea_height(-1.0), 0.0);
    assert_eq!(native_textarea_height(66.0), 60.0);
}
#[test]
fn native_font_updates_keep_the_shared_size_and_paragraph_defaults() {
    // Contract guard complements the real AppKit setString probe. Font-family
    // changes remain in the original marked/quarantine-deferred setter.
    let source = include_str!("../../macos.rs");
    assert_eq!(source.matches("typography::COMPOSER.size").count(), 3);
    assert!(source.contains("paragraph.setMinimumLineHeight(line_height)"));
    assert!(source.contains("paragraph.setMaximumLineHeight(line_height)"));
    assert!(source.contains("view.setDefaultParagraphStyle(Some(&paragraph))"));
    assert!(!source.contains("systemFontOfSize(14.0)"));
}

#[test]
fn measured_native_content_grows_shrinks_and_caps_without_fake_line_counts() {
    let measure = |content| textarea_height(Some(content), 900.0, false, 15.0);
    let small = measure(38.0);
    let wrapped = measure(118.0);
    let capped = measure(800.0);
    assert!(small < wrapped && wrapped < capped);
    assert_eq!(wrapped, 118.0 + dimension::COMPOSER_NATIVE_TOP);
    assert_eq!(capped, dimension::COMPOSER_TEXTAREA_MAX);
    assert_eq!(
        measure(38.0),
        small,
        "deletion/unwrapping shrinks immediately"
    );
    for invalid in [None, Some(f32::NAN), Some(-1.0)] {
        assert_eq!(
            textarea_height(invalid, 900.0, false, 0.0),
            dimension::COMPOSER_LINE_MIN
        );
    }
}

#[test]
fn explicit_send_hint_has_truthful_bilingual_copy() {
    use octarium_domain::settings::locale::SupportedLocale;
    use octarium_i18n::{I18n, message::MessageId};
    for (locale, newline, submit) in [
        (SupportedLocale::EnUs, "Enter for a new line", "Click Send"),
        (SupportedLocale::ZhCn, "Enter 换行", "点击发送"),
    ] {
        let hint = I18n::new(locale).tr(MessageId::SessionExplicitSendHint, &[]);
        assert!(hint.contains(newline), "{hint}");
        assert!(hint.contains(submit), "{hint}");
        assert!(!hint.contains("modern-composer-"), "{hint}");
    }
}

#[test]
fn short_textarea_reserves_measured_attachments_queue_and_keeps_one_native_line() {
    for height in [0.0, 64.0, 120.0, 180.0, 240.0, 400.0, 599.0] {
        let bare = textarea_height(Some(900.0), height, true, 15.0);
        let attachments = textarea_height(Some(900.0), height, true, 79.0);
        let queue_and_attachments = textarea_height(Some(900.0), height, true, 179.0);
        assert!((dimension::COMPOSER_LINE_MIN..=dimension::COMPOSER_TEXTAREA_MAX).contains(&bare));
        assert!(queue_and_attachments <= attachments && attachments <= bare);
        assert!(bare <= textarea_height(Some(900.0), height, false, 15.0));
    }
    assert_eq!(
        textarea_height(Some(900.0), 0.0, true, 100.0),
        dimension::COMPOSER_LINE_MIN
    );
    assert!(
        textarea_height(Some(900.0), 599.0, true, 15.0)
            > textarea_height(Some(900.0), 599.0, true, 79.0)
    );
}
