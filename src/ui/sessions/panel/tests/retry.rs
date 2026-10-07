use super::{Rc, RefCell, TestAppContext, activate, focus_composer, paint, setup, visible_draft};
use crate::sessions::resource::settings::{SettingsFailureKind, SettingsIntent, SettingsStage};
use crate::theme::{self, AppearancePreference, ThemePreset};
use gpui_kit::test::TestWindowExt as _;
use std::time::Instant;

#[gpui_kit::test]
fn retry_footer_aligns_with_composer_insets_and_keeps_a_compact_action(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    resource.update(cx, |resource, cx| {
        resource
            .settings
            .fail(SettingsFailureKind::Read, "connection unavailable");
        cx.notify();
    });
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for width in [400., 1200.] {
            cx.update(|window, cx| {
                theme::register_themes(cx);
                theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
            });
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(800.)));
            paint(&panel, cx);
            cx.update(|window, _| {
                let frame = window.find("session-composer-column").bounds();
                let status = window.find("session-settings-status");
                let icon = window.find("session-settings-error-icon").bounds();
                let message = window.find("session-settings-message").bounds();
                let retry = window.find("session-settings-retry");
                assert_eq!(status.role(), Some(gpui_kit::Role::Alert));
                assert_eq!(retry.role(), Some(gpui_kit::Role::Button));
                assert_eq!(retry.label(), Some("Retry"));
                assert_ne!(retry.disabled(), Some(true));
                assert!(retry.bounds().size.width <= gpui_kit::px(120.));
                assert!(retry.bounds().size.height <= gpui_kit::px(32.));
                assert!(icon.origin.x >= frame.origin.x + theme::spacing::MD);
                assert!(message.origin.x > icon.origin.x);
                assert!(message.right() <= retry.bounds().origin.x);
                assert!(retry.bounds().right() <= frame.right() - theme::spacing::MD);
                assert!(retry.bounds().bottom() <= frame.bottom());
                assert!(
                    (message.origin.y + message.size.height / 2.
                        - retry.bounds().origin.y
                        - retry.bounds().size.height / 2.)
                        .abs()
                        <= gpui_kit::px(1.),
                    "status and retry share a centered row at {width}px in {appearance:?}"
                );
            });
        }
    }
}

#[gpui_kit::test]
fn retry_uses_the_originating_settings_intent_without_submitting_or_losing_draft(
    cx: &mut TestAppContext,
) {
    let (resource, panel, cx) = setup(cx, 0);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    let submissions = Rc::new(std::cell::Cell::new(0));
    let submitted = submissions.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |id, intent, _| {
            received.borrow_mut().push((id.clone(), intent));
        }));
        panel.set_submit_sink(Rc::new(move |_, _, _| {
            submitted.set(submitted.get() + 1);
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("keep this draft", cx));
    resource.update(cx, |resource, cx| {
        resource.settings.fail(SettingsFailureKind::Read, "offline");
        cx.notify();
    });
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-settings-retry", cx));
    cx.run_until_parked();
    assert_eq!(intents.borrow().len(), 1);
    assert_eq!(intents.borrow()[0].0.0, "session-probe");
    assert_eq!(intents.borrow()[0].1, SettingsIntent::Retry);
    assert_eq!(submissions.get(), 0);
    assert_eq!(visible_draft(&panel, cx), "keep this draft");
}

#[gpui_kit::test]
fn pending_retry_is_disabled_and_loading_status_stays_neutral(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }));
    });
    resource.update(cx, |resource, cx| {
        resource
            .settings
            .begin(SettingsStage::Loading, Instant::now());
        resource.settings.failure = Some(crate::sessions::resource::settings::SettingsFailure {
            kind: SettingsFailureKind::Read,
            detail: "earlier failure".into(),
        });
        cx.notify();
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("session-settings-status").role(),
            Some(gpui_kit::Role::Status)
        );
        assert!(window.try_find("session-settings-error-icon").is_none());
        // The locked Button omits its native disabled flag; clicking proves suppression.
        window.click("session-settings-retry", cx);
    });
    cx.run_until_parked();
    assert!(intents.borrow().is_empty());
}
