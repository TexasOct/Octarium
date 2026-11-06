use std::time::Instant;

use gpui_kit::{Entity, test::TestWindowExt as _};
use octarium_api::commands::{ModelChoice, SettingsIntent};

use super::{
    Rc, RefCell, SessionPanel, SessionResource, TestAppContext, TimelineItem, VisualTestContext,
    activate, focus_composer, paint_revealed as paint, visible_draft,
};
use crate::{
    domain::DiagnosticOrigin,
    resource::fixture::PresentationSource,
    sessions::{SettingsFailureKind, SettingsStage},
    theme::{self, AppearancePreference, ThemePreset},
};

#[gpui_kit::test]
fn provider_errors_are_directly_visible_and_copy_exactly_in_live_and_saved_streams(
    cx: &mut TestAppContext,
) {
    use serde_json::json;

    use crate::{
        domain::HistoryApplyMode,
        pi::{
            history::entry::decode_history_batch,
            protocol::{PiEvent, normalize_message},
        },
    };
    let source = "\tUpstream HTTP/2 stream failed\n# literal error details\n";
    for history in [false, true] {
        let (_root, mut presentation_source, resource, panel, cx) = super::setup_with_source(cx, 0);
        let raw = json!({"role":"assistant","content":[{"type":"thinking","thinking":""}],
            "stopReason":"error","errorMessage":source});
        {
            let resource = &mut presentation_source.resource;
            if history {
                resource.conversation_mut().apply_history_batch(
                    decode_history_batch(json!({"entries":[{"type":"message","id":"failure","message":raw}],"leafId":"failure"})),
                    HistoryApplyMode::Full,
                );
            } else {
                resource.apply_session_event(
                    (PiEvent::MessageEnd {
                        message: normalize_message(raw),
                    })
                    .into(),
                );
                resource.apply_session_event((PiEvent::AgentSettled).into());
            }
        }
        presentation_source.publish(&resource, cx);
        activate(&panel, true, cx);
        for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
            for width in [400., 1200.] {
                cx.update(|window, cx| {
                    theme::register_themes(cx);
                    theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                });
                cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(800.)));
                paint(&panel, cx);
                let key = panel.read_with(cx, |panel, _| {
                    panel.transcript.presentation.borrow().rows[0]
                        .key
                        .disclosure()
                });
                cx.update(|window, cx| {
                    let row = window.within(key.clone());
                    let body = row.find("session-message-error-content");
                    assert!(body.bounds().size.height > gpui_kit::px(0.));
                    assert_eq!(
                        row.find("session-detail-expanded-content").label(),
                        Some(source)
                    );
                    assert!(
                        body.bounds().right()
                            <= window.find(key.clone()).bounds().right() + gpui_kit::px(1.)
                    );
                    window.click(format!("{key}-payload-0-0-copy-control"), cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some(source.into())
                    );
                });
            }
        }
    }
}

#[gpui_kit::test]
fn provider_error_without_details_has_a_localized_visible_fallback(cx: &mut TestAppContext) {
    use serde_json::json;

    use crate::{
        domain::settings::locale::SupportedLocale,
        pi::protocol::{PiEvent, normalize_message},
    };
    let (_root, mut presentation_source, resource, panel, cx) = super::setup_with_source(cx, 0);
    {
        let resource = &mut presentation_source.resource;
        resource.apply_session_event(
            (PiEvent::MessageEnd {
                message: normalize_message(
                    json!({"role":"assistant","content":[],"stopReason":"error"}),
                ),
            })
            .into(),
        );
        resource.apply_session_event((PiEvent::AgentSettled).into());
    }
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    for (locale, expected) in [
        (SupportedLocale::EnUs, "error"),
        (SupportedLocale::ZhCn, "错误"),
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        paint(&panel, cx);
        cx.update(|window, _| {
            let body = window.within("session-message-error-content");
            assert_eq!(
                body.find("session-detail-action-label").label(),
                Some(expected)
            );
            assert!(
                window
                    .find("session-message-error-content")
                    .bounds()
                    .size
                    .height
                    > gpui_kit::px(0.)
            );
        });
    }
}

#[gpui_kit::test]
fn provider_error_keeps_model_picker_usable_after_settlement(cx: &mut TestAppContext) {
    use serde_json::json;

    use super::decode_agent_model as decode_model;
    use crate::pi::protocol::{PiEvent, normalize_message};
    let (_root, mut presentation_source, resource, panel, cx) = super::setup_with_source(cx, 0);
    let model =
        decode_model(json!({"provider":"p","id":"b","name":"Model B","reasoning":true})).unwrap();
    {
        let resource = &mut presentation_source.resource;
        resource.settings.models = vec![model.clone()];
        resource.apply_session_event(
            (PiEvent::MessageEnd {
                message: normalize_message(json!({
            "role":"assistant","content":[],"stopReason":"error","errorMessage":"stream failed"})),
            })
            .into(),
        );
        resource.apply_session_event((PiEvent::AgentSettled).into());
    }
    presentation_source.publish(&resource, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent)
        }))
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-model-context", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-model-option-1-p-b", cx));
    cx.run_until_parked();
    assert_eq!(
        *intents.borrow(),
        vec![
            SettingsIntent::Refresh,
            SettingsIntent::Model(ModelChoice {
                provider: model.provider.clone(),
                id: model.id.clone(),
            })
        ]
    );
}

/// Installs one typed Stream diagnostic to exercise its actual retry control.
fn install_diagnostic(
    source: &mut PresentationSource,
    resource: &Entity<SessionResource>,
    message: &str,
    origin: DiagnosticOrigin,
    cx: &mut VisualTestContext,
) {
    source.resource.conversation_mut().timeline = vec![TimelineItem::Diagnostic {
        message: message.into(),
        origin,
    }];
    source.publish(resource, cx);
    cx.run_until_parked();
}

/// Disclosure key of the first projected row, matching the id the diagnostic
/// retry control is built from.
fn row_key(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection
            .source_location(0, 0)
            .expect("visible source location");
        projection.rows[index].key.disclosure()
    })
}

/// The compact retry control remains inside the diagnostic's reading area.
#[gpui_kit::test]
fn diagnostic_retry_aligns_with_reading_column_and_keeps_a_compact_action(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = super::setup_source(cx, 0);
    install_diagnostic(
        &mut source,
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
    let (mut source, resource, panel, cx) = super::setup_source(cx, 0);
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
        &mut source,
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
    let (mut source, resource, panel, cx) = super::setup_source(cx, 0);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }));
    });
    install_diagnostic(
        &mut source,
        &resource,
        "model discovery failed",
        DiagnosticOrigin::ModelDiscovery,
        cx,
    );
    {
        let resource = &mut source.resource;
        resource
            .settings
            .begin(SettingsStage::Loading, Instant::now());
        resource.settings.failure = Some(crate::sessions::SettingsFailure {
            kind: SettingsFailureKind::Read,
            detail: "earlier failure".into(),
        });
    }
    source.publish(&resource, cx);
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
            resource
                .settings()
                .unwrap()
                .operation
                .as_ref()
                .map(|op| op.stage),
            resource
                .conversation()
                .unwrap()
                .timeline
                .iter()
                .filter(|item| matches!(item, TimelineItem::Diagnostic { .. }))
                .count(),
            resource
                .settings()
                .unwrap()
                .failure
                .as_ref()
                .map(|failure| {
                    (
                        matches!(failure.code, octarium_api::ErrorCode::ReadFailed),
                        failure.detail.clone(),
                    )
                }),
        )
    });
    // The pending operation is untouched and the failure identity is not
    // duplicated into a fresh error or a second diagnostic row.
    assert_eq!(stage, Some(octarium_api::snapshots::SettingsStage::Loading));
    assert_eq!(diagnostics, 1);
    assert_eq!(failure, Some((true, "earlier failure".into())));
}
