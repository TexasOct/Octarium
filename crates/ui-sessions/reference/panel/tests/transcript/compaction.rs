//! Real compact observations render one independent, persistent information row.
use super::*;

fn event(source: &mut PresentationSource, value: serde_json::Value) {
    let crate::pi::protocol::DecodedRecord::Event(event) =
        crate::pi::protocol::decode_record(value)
    else {
        panic!("event")
    };
    source.resource.apply_session_event((*event).into());
}
fn compact_key(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel,_| panel.transcript.presentation.borrow().rows.iter().find_map(|row| {
        matches!(&row.body,crate::panel::presentation::DisplayBody::Information(info) if info.kind==crate::panel::presentation::InformationKind::Compaction).then(||row.key.disclosure())
    }).expect("compact stream item"))
}

#[gpui_kit::test]
fn compaction_stream_item_is_independent_and_keeps_key_summary_and_copy_after_confirmation(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    install_source(
        &mut source,
        &resource,
        vec![
            call("before", json!({"path":"a.rs"})),
            result("before", "done"),
        ],
        cx,
    );
    event(
        &mut source,
        json!({"type":"compaction_start","reason":"manual"}),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    let key = compact_key(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window.find("session-compaction-content").visible(),
            "running compact must be visible outside a collapsed action group"
        );
        assert_eq!(
            window
                .within(key.clone())
                .find("session-detail-action-label")
                .label(),
            Some("Compacting context")
        );
        assert!(window.try_find("session-notice").is_none());
        assert!(
            window.try_find(format!("{key}-header")).is_none(),
            "no empty summary disclosure while running"
        );
    });
    let summary = "## Context\n\nExact compact summary\n\tkeep whitespace\n";
    let report = json!({"summary":summary,"firstKeptEntryId":"kept","tokensBefore":12345});
    event(
        &mut source,
        json!({"type":"compaction_end","result":report,"aborted":false,"willRetry":false}),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(compact_key(&panel, cx), key);
    cx.update(|window, cx| {
        assert_eq!(
            window
                .within(key.clone())
                .find("session-detail-action-label")
                .label(),
            Some("Context compaction")
        );
        assert_eq!(
            window.find("session-compaction-state").label(),
            Some("done")
        );
        window.click(format!("{key}-header"), cx);
    });
    draw(&panel, cx);
    cx.update(|window, cx| window.click(format!("{key}-payload-0-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some(summary)
    );
    for (appearance, width) in [
        (crate::theme::AppearancePreference::Dark, 420.),
        (crate::theme::AppearancePreference::Light, 1200.),
    ] {
        theme(appearance, cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(1400.)));
        panel.update_in(cx, |panel, window, cx| {
            panel.set_locale(
                crate::domain::settings::locale::SupportedLocale::ZhCn,
                window,
                cx,
            )
        });
        draw(&panel, cx);
        cx.update(|window, _| {
            assert_eq!(
                window
                    .within(key.clone())
                    .find("session-detail-action-label")
                    .label(),
                Some("上下文压缩")
            );
            assert_eq!(
                window.find("session-compaction-state").label(),
                Some("已完成")
            );
            assert!(window.find("session-compaction-content").visible());
        });
    }
    let mut entry = report;
    entry["type"] = json!("compaction");
    entry["id"] = json!("saved-compact");
    source.resource.apply_labeled_history_batch(
        crate::pi::history::entry::decode_history_batch(
            json!({"entries":[entry],"leafId":"saved-compact"}),
        ),
        crate::domain::HistoryApplyMode::Incremental,
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(compact_key(&panel, cx), key);
    panel.read_with(cx,|panel,cx| {
        assert!(panel.resource.read(cx).is_expanded(&key));
        let rows=panel.transcript.presentation.borrow();
        assert_eq!(rows.rows.iter().filter(|r|matches!(&r.body,crate::panel::presentation::DisplayBody::Information(info) if info.kind==crate::panel::presentation::InformationKind::Compaction)).count(),1);
        let groups=panel.transcript.activity_groups.borrow();
        assert!(groups.headers.values().all(|g|g.children.iter().all(|r|!matches!(&r.body,crate::panel::presentation::DisplayBody::Information(info) if info.kind==crate::panel::presentation::InformationKind::Compaction))));
    });
    cx.update(|window, cx| window.click(format!("{key}-payload-0-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some(summary)
    );
}

#[gpui_kit::test]
fn compaction_stream_item_cancellation_does_not_show_done(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    event(&mut source, json!({"type":"compaction_start"}));
    source.publish(&resource, cx);
    draw(&panel, cx);
    let key = compact_key(&panel, cx);
    event(
        &mut source,
        json!({"type":"compaction_end","aborted":true,"willRetry":false}),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(compact_key(&panel, cx), key);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-compaction-state").label(),
            Some("cancelled")
        )
    });
}
