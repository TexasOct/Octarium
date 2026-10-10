use super::{
    Rc, RefCell, SessionPanel, SessionResource, TestAppContext, TimelineItem, VisualTestContext,
    activate, focus_composer, paint, setup, visible_draft,
};
use crate::domain::DiagnosticOrigin;
use crate::sessions::{SettingsFailureKind, SettingsIntent, SettingsStage};
use crate::theme::{self, AppearancePreference, ThemePreset};
use gpui_kit::Entity;
use gpui_kit::test::TestWindowExt as _;
use std::time::Instant;

/// Installs one typed Stream diagnostic to exercise its actual retry control.
fn install_diagnostic(
    resource: &Entity<SessionResource>,
    message: &str,
    origin: DiagnosticOrigin,
    cx: &mut VisualTestContext,
) {
    resource.update(cx, |resource, cx| {
        resource.conversation_mut().timeline = vec![TimelineItem::Diagnostic {
            message: message.into(),
            origin,
        }];
        cx.notify();
    });
    cx.run_until_parked();
}

/// Disclosure key of the first projected row, matching the id the diagnostic
/// retry control is built from.
fn row_key(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel, _| {
        let projection = panel.presentation.borrow();
        let (index, _) = projection
            .source_location(0, 0)
            .expect("visible source location");
        projection.rows[index].key.disclosure()
    })
}

/// The compact retry control remains inside the diagnostic's reading area.
#[gpui_kit::test]
fn diagnostic_retry_aligns_with_reading_column_and_keeps_a_compact_action(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    install_diagnostic(
        &resource,
        "model discovery failed",
        DiagnosticOrigin::ModelDiscovery,
        cx,
    );
    activate(&panel, true, cx);
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for width in [400., 1200.] {
            cx.update(|window, cx| {
                theme::register_themes(cx);
                theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
            });
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(800.)));
            paint(&panel, cx);
            let key = row_key(&panel, cx);
            cx.update(|window, _| {
                let row = window.within(key.clone());
                let retry = row.find(format!("{key}-diagnostic-retry"));
                assert_eq!(retry.role(), Some(gpui_kit::Role::Button));
                assert_eq!(retry.label(), Some("Retry"));
                assert_ne!(retry.disabled(), Some(true));
                let bounds = retry.bounds();
                assert!(bounds.size.width <= gpui_kit::px(120.));
                assert!(bounds.size.height <= gpui_kit::px(32.));
                let content = row.find("session-diagnostic-content").bounds();
                assert!(bounds.left() >= content.left() - gpui_kit::px(1.));
                assert!(bounds.right() <= content.right() + gpui_kit::px(1.));
                assert!(bounds.top() >= content.top() - gpui_kit::px(1.));
                assert!(bounds.bottom() <= content.bottom() + gpui_kit::px(1.));
                let text = row.find("session-detail-expanded-content").bounds();
                assert!(
                    bounds.top() >= text.bottom() - gpui_kit::px(1.),
                    "retry {:?} overlaps diagnostic text {:?} at {width}px in {appearance:?}",
                    bounds,
                    text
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
    install_diagnostic(
        &resource,
        "model discovery failed",
        DiagnosticOrigin::ModelDiscovery,
        cx,
    );
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("keep this draft", cx));
    paint(&panel, cx);
    let key = row_key(&panel, cx);
    cx.update(|window, cx| window.click(format!("{key}-diagnostic-retry"), cx));
    cx.run_until_parked();
    // Model discovery refreshes the originating session without submitting.
    assert_eq!(intents.borrow().len(), 1);
    assert_eq!(intents.borrow()[0].0.0, "session-probe");
    assert_eq!(intents.borrow()[0].1, SettingsIntent::Refresh);
    assert_eq!(submissions.get(), 0);
    assert_eq!(visible_draft(&panel, cx), "keep this draft");
}

/// Pending retry preserves the operation and its existing failure identity.
#[gpui_kit::test]
fn pending_diagnostic_retry_is_disabled_without_new_errors(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }));
    });
    install_diagnostic(
        &resource,
        "model discovery failed",
        DiagnosticOrigin::ModelDiscovery,
        cx,
    );
    resource.update(cx, |resource, cx| {
        resource
            .settings
            .begin(SettingsStage::Loading, Instant::now());
        resource.settings.failure = Some(crate::sessions::SettingsFailure {
            kind: SettingsFailureKind::Read,
            detail: "earlier failure".into(),
        });
        cx.notify();
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    let key = row_key(&panel, cx);
    // The locked Button omits its native disabled flag; activation proves
    // suppression without dispatching a duplicate read.
    cx.update(|window, cx| window.click(format!("{key}-diagnostic-retry"), cx));
    cx.run_until_parked();
    assert!(intents.borrow().is_empty());
    let (stage, diagnostics, failure) = resource.read_with(cx, |resource, _| {
        (
            resource.settings.operation.as_ref().map(|op| op.stage),
            resource
                .conversation()
                .timeline
                .iter()
                .filter(|item| matches!(item, TimelineItem::Diagnostic { .. }))
                .count(),
            resource.settings.failure.as_ref().map(|failure| {
                (
                    matches!(failure.kind, SettingsFailureKind::Read),
                    failure.detail.clone(),
                )
            }),
        )
    });
    // The pending operation is untouched and the failure identity is not
    // duplicated into a fresh error or a second diagnostic row.
    assert_eq!(stage, Some(SettingsStage::Loading));
    assert_eq!(diagnostics, 1);
    assert_eq!(failure, Some((true, "earlier failure".into())));
}
