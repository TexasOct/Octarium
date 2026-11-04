//! Diagnostic rows and their settings retry behavior.
use super::*;

#[gpui_kit::test]
fn raw_unknown_and_long_diagnostics_are_complete_without_disclosure(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let raw = "raw secret detail ".repeat(30);
    let diag = "diagnostic long detail ".repeat(30);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            TimelineItem::Unknown(crate::domain::UnknownTimelineItem {
                source_entry_id: None,
                label: "raw event".into(),
                raw: json!({"payload":raw}),
                source: crate::domain::TimelineSource::Live,
            }),
            diagnostic(diag.clone(), DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(1800.)));
    draw(&p, cx);
    for i in 0..2 {
        reveal_child(&p, i, 0, cx);
        let id = key(&p, i, 0, cx);
        cx.update(|w, _| {
            let row = w.within(id.clone());
            assert!(row.try_find(format!("{id}-header")).is_none());
            assert!(row.try_find("session-detail-leading-chevron").is_none());
            let full = row.find("session-detail-expanded-content");
            assert!(
                full.label()
                    .unwrap()
                    .contains(if i == 0 { &raw } else { &diag })
            );
        });
        cx.update(|w, cx| w.click(format!("{id}-payload-0-0"), cx));
        draw(&p, cx);
        assert!(!expanded(&p, i, 0, cx));
    }
}

#[gpui_kit::test]
fn long_tools_expand_while_long_diagnostics_are_always_complete(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            call("a", json!({"payload":"tool argument\n".repeat(60)})),
            diagnostic(
                "diagnostic line\n".repeat(60),
                DiagnosticOrigin::Unspecified,
            ),
        ],
        cx,
    );
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(2400.)));
    draw(&p, cx);
    for _ in 0..2 {
        let before = cx.update(|w, _| w.find("session-row-0").bounds().size.height);
        click(&p, 0, 0, cx);
        draw(&p, cx);
        let after = cx.update(|w, _| w.find("session-row-0").bounds().size.height);
        assert!(after > before);
        click(&p, 0, 0, cx);
        draw(&p, cx);
        assert!(!expanded(&p, 0, 0, cx));
    }
    cx.update(|w, _| {
        let row = w.within("session-row-1");
        assert!(row.try_find("session-detail-leading-chevron").is_none());
        assert_eq!(
            row.find("session-detail-expanded-content").label(),
            Some("diagnostic line\n".repeat(60).as_str())
        );
    });
}

#[gpui_kit::test]
fn diagnostic_retry_is_only_rendered_for_a_retryable_origin(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            diagnostic("model discovery failed", DiagnosticOrigin::ModelDiscovery),
            diagnostic("malformed record", DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let retryable = key(&p, 0, 0, cx);
    let plain = key(&p, 1, 0, cx);
    cx.update(|w, _| {
        {
            let row = w.within(retryable.clone());
            let retry = row.find(format!("{retryable}-diagnostic-retry"));
            assert_eq!(retry.role(), Some(gpui_kit::Role::Button));
            assert_eq!(retry.label(), Some("Retry"));
            // The payload keeps its own single copy affordance; retry does not
            // replace or duplicate it.
            assert_eq!(
                row.find(format!("{retryable}-payload-0-0-copy")).label(),
                Some("Copy payload")
            );
        }
        // The plain origin gets no control at all.
        assert!(
            w.within(plain.clone())
                .try_find(format!("{plain}-diagnostic-retry"))
                .is_none()
        );
    });
}

#[gpui_kit::test]
fn diagnostic_retry_dispatches_the_settings_refresh_intent(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    let intents = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = intents.clone();
    let submissions = std::rc::Rc::new(std::cell::Cell::new(0));
    let submitted = submissions.clone();
    p.update(cx, |panel, _| {
        panel.set_settings_sink(std::rc::Rc::new(move |id, intent, _| {
            received.borrow_mut().push((id.clone(), intent));
        }));
        panel.set_submit_sink(std::rc::Rc::new(move |_, _, _| {
            submitted.set(submitted.get() + 1);
            true
        }));
    });
    install_source(
        &mut source,
        &r,
        vec![diagnostic(
            "model discovery failed",
            DiagnosticOrigin::ModelDiscovery,
        )],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let retry = key(&p, 0, 0, cx);
    cx.update(|window, cx| window.click(format!("{retry}-diagnostic-retry"), cx));
    cx.run_until_parked();
    assert_eq!(intents.borrow().len(), 1);
    assert_eq!(intents.borrow()[0].0.0, "session-probe");
    assert_eq!(intents.borrow()[0].1, SettingsIntent::Refresh);
    assert_eq!(submissions.get(), 0);
}

#[gpui_kit::test]
fn diagnostic_retry_is_disabled_while_a_settings_operation_is_pending(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    let intents = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = intents.clone();
    p.update(cx, |panel, _| {
        panel.set_settings_sink(std::rc::Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }));
    });
    install_source(
        &mut source,
        &r,
        vec![diagnostic(
            "model discovery failed",
            DiagnosticOrigin::ModelDiscovery,
        )],
        cx,
    );
    source
        .resource
        .settings
        .begin(SettingsStage::Loading, std::time::Instant::now());
    source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    let retry = key(&p, 0, 0, cx);
    // The locked Button omits its native disabled flag; activation proves
    // suppression, as with the settings footer's pending retry.
    cx.update(|window, cx| window.click(format!("{retry}-diagnostic-retry"), cx));
    cx.run_until_parked();
    assert!(intents.borrow().is_empty());
}
