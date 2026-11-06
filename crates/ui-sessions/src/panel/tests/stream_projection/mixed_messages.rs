//! Mixed message metadata, envelopes, and committed thinking blocks.

use super::*;

#[test]
fn mixed_message_metadata_does_not_create_an_operation_boundary_or_hide_prose() {
    let arguments = json!({"path":"/repo/main.rs"});
    let message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Text("intro".into()),
            ContentBlock::ToolCall {
                id: "a".into(),
                name: "read".into(),
                arguments: arguments.clone(),
                argument_buffer: String::new(),
            },
        ],
        json!({"role":"assistant","content":[{"type":"text","text":"intro","textSignature":"signature"},{"type":"toolCall","id":"a","name":"read","arguments":arguments}],"timestamp":7}),
    );
    let r = resource(vec![TimelineItem::Message(message), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    assert_eq!(p.rows.len(), 2);
    assert_eq!(p.source_location(0, 0), Some((0, None)));
    assert_eq!(p.source_location(0, 1), Some((1, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(1, 0),
        Some((1, Some(SectionKind::Output)))
    );
    assert_eq!(recovered(&p).matches("intro").count(), 1);
    assert!(!recovered(&p).contains("signature"));
}

#[test]
fn ordinary_mixed_messages_hide_envelopes_and_preserve_authored_blocks() {
    for role in [
        MessageRole::User,
        MessageRole::Assistant,
        MessageRole::System,
    ] {
        let blocks = vec![
            ContentBlock::Text("{\"authored\":true}".into()),
            ContentBlock::Thinking("  thought\n\t{\"literal\":true}".into()),
            ContentBlock::ToolCall {
                id: "tool".into(),
                name: "read".into(),
                arguments: json!({"path":"complete.rs"}),
                argument_buffer: String::new(),
            },
        ];
        let raw = json!({"role":"mismatched-envelope","content":{"unproven":true},"protocol-secret":"hidden"});
        let mut message = NormalizedMessage::new(role, blocks.clone(), raw.clone());
        message.details = Some(json!({"protocol-details":"hidden"}));
        let r = resource(vec![TimelineItem::Message(message)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(p.rows.len(), 3);
        let text = recovered(&p);
        assert!(text.contains("{\"authored\":true}"));
        assert!(text.contains("  thought\n\t{\"literal\":true}"));
        assert!(text.contains("complete.rs"));
        assert!(!text.contains("protocol-"));
        let DisplayBody::Information(info) = &p.rows[1].body else {
            panic!("Thinking row")
        };
        assert!(info.expandable);
        assert!(!info.kind.is_tool());
        assert_eq!(info.sections.len(), 1);
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw);
        assert_eq!(source.blocks, blocks);
    }
}

#[test]
fn empty_committed_thinking_keeps_original_blocks_and_only_visible_source_positions() {
    for history in [false, true] {
        let blocks = vec![
            ContentBlock::Thinking(String::new()),
            ContentBlock::Text("before".into()),
            ContentBlock::Thinking(" \n\t".into()),
            ContentBlock::Thinking("  real\n\tthought".into()),
            ContentBlock::Text("after".into()),
            ContentBlock::Thinking("\u{2003}".into()),
        ];
        let raw = json!({"role":"assistant","content":"unchanged","signature":"retained"});
        let mut message =
            NormalizedMessage::new(MessageRole::Assistant, blocks.clone(), raw.clone());
        octarium_pi::tools::annotate(&mut message);
        let item = if history {
            TimelineItem::HistoryMessage(message)
        } else {
            TimelineItem::Message(message)
        };
        let r = resource(vec![item.clone()]);
        let mut p = Presentation::default();
        assert!(p.update(&r, |_, _| true));
        assert_eq!(p.rows.len(), 3);
        assert_eq!(recovered(&p), "before\n  real\n\tthought\nafter");
        assert_eq!(p.source_location(0, 1), Some((0, None)));
        assert_eq!(
            p.source_location(0, 3),
            Some((1, Some(SectionKind::Detail)))
        );
        assert_eq!(p.source_location(0, 4), Some((2, None)));
        for position in [0, 2, 5] {
            assert_eq!(p.source_location(0, position), None);
            assert!(!p.test_committed_source(0).1[position]);
        }
        assert_eq!(p.test_committed_source(0).1.len(), blocks.len());
        assert_eq!(*p.test_committed_source(0).0, item);
        assert_eq!(r.conversation().timeline, vec![item]);
    }
    let r = resource(vec![TimelineItem::HistoryMessage(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking(String::new()),
            ContentBlock::Thinking(" \n\t".into()),
        ],
        json!({"original":true}),
    ))]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert!(p.rows.is_empty());
    assert_eq!(p.test_committed_source(0).1.len(), 2);
}

#[test]
fn empty_thinking_inside_a_message_keeps_call_and_result_unpaired() {
    for text in ["", " \n\t"] {
        let TimelineItem::Message(mut mixed) = call("a") else {
            unreachable!()
        };
        mixed.blocks.push(ContentBlock::Thinking(text.into()));
        let r = resource(vec![TimelineItem::Message(mixed), result("a")]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 0);
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.source_location(0, 0), Some((0, Some(SectionKind::Input))));
        assert_eq!(p.source_location(0, 1), None);
        assert_eq!(
            p.source_location(1, 0),
            Some((1, Some(SectionKind::Output)))
        );
        assert!(recovered(&p).contains("output a"));
    }
}

#[test]
fn custom_unknown_and_tool_metadata_stay_primary_only() {
    for role in [
        MessageRole::Custom("custom".into()),
        MessageRole::Unknown("unknown".into()),
        MessageRole::ToolResult,
    ] {
        let raw = json!({"role":role.label(),"content":[{"type":"text","text":"payload"}],"distinct":{"complete":[1,2,3]}});
        let r = resource(vec![TimelineItem::Message(NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("payload".into())],
            raw.clone(),
        ))]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        let text = recovered(&p);
        assert!(text.contains("payload"), "primary content must remain");
        assert!(
            !text.contains("distinct"),
            "secondary structured metadata must be omitted"
        );
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw);
    }
}

#[test]
fn unproven_envelope_renders_primary_once_and_suppresses_secondary_details() {
    for role in [
        MessageRole::Custom("custom".into()),
        MessageRole::Unknown("unknown".into()),
    ] {
        // An unfamiliar envelope (no role/type) that still owns a content
        // payload, plus an independent secondary details field.
        let raw = json!({
            "content": [{"type": "text", "text": "payload"}],
            "distinct": {"complete": [1, 2, 3]}
        });
        let mut message = NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("payload".into())],
            raw.clone(),
        );
        message.details = Some(json!({"secondary": "metadata"}));
        // A source adapter supplies this proof; the renderer does not infer it
        // from unfamiliar JSON keys. Pi adapter correspondence has its own tests.
        message.coverage = PayloadCoverage::source_envelope();
        let r = resource(vec![TimelineItem::Message(message)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        let text = recovered(&p);
        assert!(
            text.contains("payload"),
            "primary envelope content must remain"
        );
        assert!(
            !text.contains("secondary"),
            "independent secondary metadata must be omitted"
        );
        let contents = p
            .rows
            .iter()
            .flat_map(|row| match &row.body {
                DisplayBody::Information(info) => info
                    .sections
                    .iter()
                    .flat_map(|section| section.contents.iter())
                    .collect::<Vec<_>>(),
                _ => vec![],
            })
            .collect::<Vec<_>>();
        assert_eq!(
            contents.len(),
            1,
            "an unproven envelope renders its primary payload exactly once"
        );
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw, "raw source must remain byte-identical");
        assert_eq!(
            source.details,
            Some(json!({"secondary": "metadata"})),
            "domain details must remain untouched"
        );
    }
}

#[test]
fn metadata_only_messages_omit_rows_but_keep_pairing_boundaries() {
    for role in [
        MessageRole::Assistant,
        MessageRole::System,
        MessageRole::User,
        MessageRole::Custom("metadata".into()),
        MessageRole::ToolResult,
        MessageRole::BashExecution,
    ] {
        let raw = json!({"role": role.label(), "content": [], "timestamp": 42, "details": {"secondary": true}});
        let mut message = NormalizedMessage::new(role, vec![], raw.clone());
        message.details = Some(json!({"secondary": true}));
        let r = resource(vec![
            call("hidden-boundary"),
            TimelineItem::Message(message),
            result("hidden-boundary"),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(
            p.rows.len(),
            2,
            "metadata-only message must have no visible row or gap"
        );
        assert_eq!(
            pairs(&p),
            0,
            "the omitted source remains a segment boundary"
        );
        assert!(p.source_location(1, 0).is_none());
        assert!(p.source_location(0, 0).is_some());
        assert!(p.source_location(2, 0).is_some());
        let TimelineItem::Message(message) = &r.conversation().timeline[1] else {
            unreachable!()
        };
        assert_eq!(message.raw, raw);
        assert_eq!(message.details, Some(json!({"secondary": true})));
    }
}

#[test]
fn unknown_message_without_typed_blocks_preserves_primary_raw_once() {
    let raw = json!({"futurePayload": {"complete": [1, 2, 3]}});
    let r = resource(vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Unknown("future".into()),
        vec![],
        raw.clone(),
    ))]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 1);
    assert_eq!(recovered(&p), serde_json::to_string_pretty(&raw).unwrap());
    assert_eq!(
        p.source_location(0, 0),
        Some((0, Some(SectionKind::Detail)))
    );
}
