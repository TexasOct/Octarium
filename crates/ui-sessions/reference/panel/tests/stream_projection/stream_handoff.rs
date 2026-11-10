//! Streamed tokens, live thinking visibility, and output handoff.

use super::*;

#[test]
fn streaming_tokens_do_not_visit_or_format_committed_history() {
    let mut r = resource((0..2_000).map(|i| call(&i.to_string())).collect());
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 4,
                delta: "text".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let visits = p.committed_visits();
    let formatted = p.formatted_atoms();
    for _ in 0..40 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 4,
                    delta: " token".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.committed_visits(), visits);
    assert_eq!(p.formatted_atoms() - formatted, 40);
    assert!(recovered(&p).ends_with(&" token".repeat(40)));
}

#[test]
fn streamed_result_pairs_with_committed_input_and_hands_off_its_source() {
    let mut r = resource(vec![call("a")]);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("first".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: start.clone(),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    let row_key = p.rows[0].key;
    let output_source = p.rows[0].sources.last().unwrap().key;
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: " later".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, row_key);
    assert!(recovered(&p).contains("first later"));
    start.blocks = vec![ContentBlock::Text("first later".into())];
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: start }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, row_key);
    assert_eq!(p.rows[0].sources.last().unwrap().key, output_source);
    assert_eq!(
        p.source_location(1, 0),
        Some((0, Some(SectionKind::Output)))
    );
}

#[test]
fn paired_stream_output_tokens_do_not_rematch_committed_operations() {
    let mut items = (0..2000)
        .map(|i| {
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(format!("prose {i}"))],
                json!({"role":"assistant"}),
            ))
        })
        .collect::<Vec<_>>();
    items.push(call("a"));
    let mut r = resource(items);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("start".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(&mut r, (PiEvent::MessageStart { message: start }).into());
    p.update(&r, |_, _| true);
    let matched = p.matched_atoms();
    let visited = p.committed_visits();
    let key = p.rows.last().unwrap().key;
    for _ in 0..40 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 0,
                    delta: " token".into(),
                },
            })
            .into(),
        );
        assert!(p.update(&r, |_, _| true));
        assert_eq!(p.changed_rows, Some(vec![2000]));
        assert!(p.previous_rows.is_none());
        assert_eq!(p.rows.last().unwrap().key, key);
    }
    assert_eq!(p.matched_atoms(), matched);
    assert_eq!(p.committed_visits(), visited);
    assert_eq!(pairs(&p), 1);
    assert!(recovered(&p).contains(&format!("start{}", " token".repeat(40))));
}

#[test]
fn retained_partial_output_keeps_its_presentation_but_cannot_handoff_after_exit() {
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("partial output".into())],
        json!({"role":"toolResult"}),
    );
    message.tool_call_id = Some("a".into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: message.clone(),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let key = p.rows[0].key;
    r.note_exit(Some(1));
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, key);
    assert!(
        matches!(&p.rows[0].body,DisplayBody::Information(info) if info.sections[0].kind==SectionKind::Output)
    );
    assert!(r.transcript_revision().active.is_none());
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message }).into());
    p.update(&r, |_, _| true);
    assert_ne!(p.rows[0].key, key);
    assert!(r.transcript_revision().completed.is_empty());
}

#[test]
fn mixed_stream_thinking_visibility_rebuilds_rows_without_placeholder_changes() {
    let mut r = resource(vec![call("committed")]);
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    for delta in [
        MessageDelta::TextEnd {
            index: 2,
            content: "before".into(),
        },
        MessageDelta::ThinkingEnd {
            index: 7,
            content: " \n\t".into(),
        },
        MessageDelta::TextEnd {
            index: 11,
            content: "after".into(),
        },
    ] {
        apply_pi_event(&mut r, (PiEvent::MessageUpdate { delta }).into());
    }
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let prose_keys = [p.rows[1].key, p.rows[2].key];
    let thought_key = p.test_stream_rows()[1].key;
    let visits = p.committed_visits();
    for text in ["  real\n\tthought", "", "thought again", " \n\t"] {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ThinkingEnd {
                    index: 7,
                    content: text.into(),
                },
            })
            .into(),
        );
        assert!(p.update(&r, |_, _| true));
        let visible = !text.trim().is_empty();
        assert_eq!(p.rows.len(), if visible { 5 } else { 4 });
        assert!(matches!(
            p.rows.last().unwrap().body,
            DisplayBody::LiveWorkTimer
        ));
        assert!(!p.test_projected_placeholder());
        assert!(
            p.previous_rows.is_some(),
            "visibility changes require row reconciliation"
        );
        assert_eq!(p.committed_visits(), visits);
        assert_eq!(p.test_stream_rows().len(), 3);
        assert_eq!(p.test_stream_rows()[1].key, thought_key);
        assert_eq!(p.test_stream_rows()[1].sources[0].block_index, 7);
        assert_eq!(p.rows[1].key, prose_keys[0]);
        let last_content = &p.rows[p.rows.len() - 2];
        assert_eq!(last_content.key, prose_keys[1]);
        assert_eq!(p.rows[1].sources[0].block_index, 2);
        assert_eq!(last_content.sources[0].block_index, 11);
        if visible {
            assert_eq!(p.rows[2].key, thought_key);
            assert!(recovered(&p).contains(text));
        }
        assert_eq!(
            r.conversation().streaming.as_ref().unwrap().blocks[&7],
            ContentBlock::Thinking(text.into())
        );
    }
}

#[test]
fn legacy_thinking_placeholder_tracks_visible_content_phase_and_hidden_streams() {
    use crate::domain::ConversationPhase;

    for (blocks, expected) in [
        (vec![], true),
        (vec![ContentBlock::Thinking(String::new())], true),
        (vec![ContentBlock::Thinking(" \n\t".into())], true),
        (vec![ContentBlock::Thinking(" \n\tthought".into())], false),
        (vec![ContentBlock::Text(" \n\t".into())], true),
        (
            vec![
                ContentBlock::Thinking(" \n\t".into()),
                ContentBlock::Text("visible".into()),
            ],
            false,
        ),
        (vec![ContentBlock::Unknown(json!({"raw":true}))], false),
    ] {
        let mut r = resource(vec![]);
        r.conversation_mut().apply(PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                blocks,
                json!({"role":"assistant"}),
            ),
        });
        // Construct legacy input without ever acquiring a real clock owner.
        assert!(r.conversation().work_started_at.is_none());
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(
            p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder)),
            expected
        );
        if expected {
            assert_eq!(p.rows.len(), 1, "empty streams expose only the placeholder");
        }
        r.conversation_mut().streaming_hidden = true;
        p.update(&r, |_, _| true);
        assert!(
            p.rows.is_empty(),
            "hidden streams expose no placeholder or body"
        );
        r.conversation_mut().streaming_hidden = false;
        r.conversation_mut().phase = ConversationPhase::Settled;
        p.update(&r, |_, _| true);
        assert!(
            !p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder))
        );
    }
}

#[test]
fn running_work_keeps_one_footer_while_content_visibility_changes() {
    for (blocks, empty) in [
        (vec![], true),
        (vec![ContentBlock::Thinking(String::new())], true),
        (vec![ContentBlock::Thinking(" \n\t".into())], true),
        (vec![ContentBlock::Thinking(" \n\tthought".into())], false),
        (vec![ContentBlock::Text(" \n\t".into())], true),
        (
            vec![
                ContentBlock::Thinking(" \n\t".into()),
                ContentBlock::Text("visible".into()),
            ],
            false,
        ),
        (vec![ContentBlock::Unknown(json!({"raw":true}))], false),
    ] {
        let mut r = resource(vec![]);
        apply_pi_event(&mut r, (PiEvent::AgentStart).into());
        apply_pi_event(
            &mut r,
            (PiEvent::MessageStart {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    blocks.clone(),
                    json!({"role":"assistant"}),
                ),
            })
            .into(),
        );
        let started = r.conversation().work_started_at;
        assert!(started.is_some());
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert!(
            !p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder))
        );
        assert_eq!(recovered(&p).trim().is_empty(), empty);
        assert_eq!(
            r.conversation()
                .streaming
                .as_ref()
                .unwrap()
                .blocks
                .values()
                .cloned()
                .collect::<Vec<_>>(),
            blocks
        );
        for block in &blocks {
            match block {
                ContentBlock::Text(text) | ContentBlock::Thinking(text)
                    if !text.trim().is_empty() =>
                {
                    assert!(recovered(&p).contains(text))
                }
                ContentBlock::Unknown(_) => assert!(recovered(&p).contains("raw")),
                _ => {}
            }
        }
        r.conversation_mut().streaming_hidden = true;
        p.update(&r, |_, _| true);
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(p.rows[0].body, DisplayBody::LiveWorkTimer));
        assert_eq!(r.conversation().work_started_at, started);
        apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
        p.update(&r, |_, _| true);
        assert_eq!(r.conversation().work_started_at, None);
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(p.rows[0].body, DisplayBody::WorkDuration(_)));
    }
}
