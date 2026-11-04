//! Duplicate, missing, and non-operation pairing boundaries.

use super::*;

#[test]
fn missing_empty_whitespace_duplicate_and_preceding_ids_never_associate() {
    for items in [
        vec![call(""), result("")],
        vec![call(" "), result(" ")],
        vec![result("a"), call("a")],
        vec![call("a"), call("a"), result("a")],
        vec![call("a"), result("a"), result("a")],
        vec![call("a"), result("A")],
        vec![call(" a"), result("a")],
    ] {
        let count = items.len();
        let r = resource(items);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 0);
        assert_eq!(p.rows.len(), count);
        for source in 0..count {
            assert!(p.source_location(source, 0).is_some());
        }
    }
    let r = resource(vec![call(" a"), result(" a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1, "exact original nonempty strings remain valid");
}

#[test]
fn every_nonoperation_kind_is_a_boundary_even_inside_a_message() {
    let blocks = [
        ContentBlock::Text("prose".into()),
        ContentBlock::Thinking("thought".into()),
        ContentBlock::Thinking(String::new()),
        ContentBlock::Thinking(" \n\t".into()),
        ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: None,
        },
        ContentBlock::Unknown(json!({"x":1})),
    ];
    let mut boundaries: Vec<_> = blocks
        .into_iter()
        .map(|block| {
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![block],
                json!({"role":"assistant"}),
            ))
        })
        .collect();
    for role in [
        MessageRole::User,
        MessageRole::System,
        MessageRole::BashExecution,
        MessageRole::Custom("custom".into()),
    ] {
        boundaries.push(TimelineItem::Message(NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("boundary".into())],
            json!({"role":"boundary"}),
        )));
    }
    boundaries.extend([
        TimelineItem::Notification {
            message: "notice".into(),
            level: ExtensionNotificationLevel::Info,
        },
        TimelineItem::Diagnostic {
            message: "error".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        TimelineItem::Unknown(UnknownTimelineItem {
            source_entry_id: None,
            label: "raw".into(),
            raw: json!({}),
            source: TimelineSource::Live,
        }),
        TimelineItem::Marker(TimelineMarker {
            id: "marker".into(),
            kind: MarkerKind::ModelChange,
            title: "changed".into(),
            detail: None,
            state: None,
            raw: None,
            source: TimelineSource::Live,
        }),
    ]);
    for boundary in boundaries {
        let r = resource(vec![
            call("a"),
            boundary,
            result("a"),
            call("b"),
            result("b"),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 1, "unrelated valid b pair stays available");
        assert_ne!(
            p.source_location(0, 0).unwrap().0,
            p.source_location(2, 0).unwrap().0
        );
    }
    let TimelineItem::Message(mut mixed) = call("a") else {
        unreachable!()
    };
    mixed
        .blocks
        .push(ContentBlock::Text("intervening prose".into()));
    mixed.blocks.extend(match call("b") {
        TimelineItem::Message(m) => m.blocks.clone(),
        _ => unreachable!(),
    });
    let r = resource(vec![TimelineItem::Message(mixed), result("a"), result("b")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    assert_eq!(p.source_location(0, 2), Some((2, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(2, 0),
        Some((2, Some(SectionKind::Output)))
    );
    assert!(recovered(&p).contains("intervening prose"));
}

#[test]
fn duplicates_anywhere_in_visible_projection_invalidate_immediately() {
    let mut r = resource(vec![call("a"), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let input_key = p.rows[0].key;
    r.conversation_mut().timeline.extend([
        TimelineItem::Diagnostic {
            message: "boundary".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        call("a"),
    ]);
    p.update(&r, |_, _| false);
    assert_eq!(pairs(&p), 0);
    assert_eq!(p.rows.len(), 4);
    assert_eq!(p.rows[0].key, input_key);
    assert!(recovered(&p).contains("output a"));
    let mut hidden = match call("a") {
        TimelineItem::Message(m) => m,
        _ => unreachable!(),
    };
    hidden.visibility = MessageVisibility::Hidden;
    let r = resource(vec![call("a"), result("a"), TimelineItem::Message(hidden)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
}

#[test]
fn boundary_role_duplicate_calls_invalidate_existing_pairs() {
    for role in [
        MessageRole::User,
        MessageRole::System,
        MessageRole::Custom("provider".into()),
        MessageRole::ToolResult,
    ] {
        let mut r = resource(vec![call("a"), result("a")]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 1);
        let TimelineItem::Message(mut duplicate) = call("a") else {
            unreachable!()
        };
        duplicate.role = role;
        r.conversation_mut()
            .timeline
            .push(TimelineItem::Message(duplicate));
        p.update(&r, |_, _| false);
        assert_eq!(pairs(&p), 0, "duplicate calls count even on boundary roles");
        assert!(p.source_location(1, 0).is_some());
        assert!(p.source_location(2, 0).is_some());
        assert!(recovered(&p).contains("output a"));
    }
}

#[test]
fn streamed_boundary_duplicate_invalidates_pair_on_sparse_content_update() {
    let mut r = resource(vec![call("a")]);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("first".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(&mut r, (PiEvent::MessageStart { message: start }).into());
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 7,
                id: "a".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| false);
    assert_eq!(pairs(&p), 0);
    assert_eq!(p.rows.len(), 2);
    assert!(recovered(&p).contains("first"));
    assert!(p.rows[1].sources.iter().any(|s| s.block_index == 7));
}

#[test]
fn deferred_pairing_keeps_all_content_and_revalidates_at_latest() {
    let r = resource(vec![call("a"), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| false);
    assert!(p.pending);
    assert_eq!(p.rows.len(), 2);
    assert!(recovered(&p).contains("output a"));
    p.update(&r, |_, _| true);
    assert!(!p.pending);
    assert_eq!(p.rows.len(), 1);
}
