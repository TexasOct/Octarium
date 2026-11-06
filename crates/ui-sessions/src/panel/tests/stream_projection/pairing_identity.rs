//! Exact-id tool pairing and stable row identities across history changes.

use super::*;

#[test]
fn exact_id_pairs_recover_full_input_output_and_source_locations() {
    let r = resource(vec![
        call("a"),
        call("b"),
        result("b"),
        result("a"),
        result("absent"),
    ]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 3);
    assert_eq!(pairs(&p), 2);
    assert_eq!(p.source_location(0, 0), Some((0, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(3, 0),
        Some((0, Some(SectionKind::Output)))
    );
    assert_eq!(
        p.source_location(2, 0),
        Some((1, Some(SectionKind::Output)))
    );
    let recovered = recovered(&p);
    for text in ["/repo/a.rs", "/repo/b.rs", "output b", "output absent"] {
        assert_eq!(recovered.matches(text).count(), 1, "{text}");
    }
    assert_eq!(
        recovered.lines().filter(|line| *line == "output a").count(),
        1
    );
    assert_ne!(p.rows[0].key, p.rows[1].key);
}

#[test]
fn unique_history_correspondence_survives_insertion_and_live_history_origin() {
    let mut r = resource(vec![call("a"), call("b")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let old: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    r.conversation_mut().timeline = normalize_items(vec![
        TimelineItem::Diagnostic {
            message: "new".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        match call("b") {
            TimelineItem::Message(m) => TimelineItem::HistoryMessage(m),
            _ => unreachable!(),
        },
        call("a"),
    ]);
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[1].key, old[1]);
    assert_eq!(p.rows[2].key, old[0]);
    let source_keys: std::collections::HashSet<_> = p
        .rows
        .iter()
        .flat_map(|r| r.sources.iter().map(|s| s.key))
        .collect();
    assert_eq!(source_keys.len(), 3);
}

#[test]
fn repeated_replacement_candidates_get_fresh_collapsed_identities() {
    let mut r = resource(vec![call("same"), call("same"), call("unique")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let keys: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    r.conversation_mut().timeline =
        normalize_items(vec![call("unique"), call("same"), call("same")]);
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, keys[2]);
    assert!(!keys.contains(&p.rows[1].key));
    assert!(!keys.contains(&p.rows[2].key));
}

#[test]
fn sparse_stream_indexes_id_changes_and_batched_settlement_preserve_only_verified_keys() {
    let mut r = resource(vec![]);
    r.attach_runtime(1).unwrap();
    let mut p = Presentation::default();
    apply_pi_event(&mut r, (PiEvent::AgentStart).into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Thinking {
                index: 3,
                delta: "thought".into(),
            },
        })
        .into(),
    );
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
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].sources[0].block_index, 3);
    assert_eq!(p.rows[1].sources[0].block_index, 7);
    let thinking = p.rows[0].key;
    let call_a = p.rows[1].key;
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 7,
                id: "b".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, thinking);
    assert_ne!(p.rows[1].key, call_a);
    let before: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    let final_message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking("thought".into()),
            ContentBlock::ToolCall {
                id: "b".into(),
                name: "read".into(),
                arguments: json!({}),
                argument_buffer: String::new(),
            },
        ],
        json!({"role":"assistant"}),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageEnd {
            message: final_message,
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::TurnEnd { raw: json!({}) }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    p.update(&r, |_, _| true);
    assert!(
        p.rows.iter().all(|r| !before.contains(&r.key)),
        "reindexed final Vec gets fresh identities"
    );
    assert!(matches!(
        p.rows.last().unwrap().body,
        DisplayBody::WorkDuration(_)
    ));
    let preceding_rows = p.rows.clone();
    assert_eq!(preceding_rows.len(), 3);
    let preceding = r.conversation().timeline.clone();
    assert_eq!(preceding.len(), 2);
    let TimelineItem::WorkDuration(first_elapsed) = preceding[1] else {
        unreachable!()
    };
    assert_eq!(
        preceding_rows[2].body,
        DisplayBody::WorkDuration(first_elapsed)
    );
    apply_pi_event(&mut r, (PiEvent::AgentStart).into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![
                    ContentBlock::Thinking("visible".into()),
                    ContentBlock::Text("text".into()),
                ],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 6);
    assert!(matches!(p.rows[5].body, DisplayBody::LiveWorkTimer));
    let active_prefix = preceding_rows.clone();
    let DisplayBody::Information(tool) = &active_prefix[1].body else {
        unreachable!()
    };
    assert_eq!(tool.state, None);
    assert_eq!(&p.rows[..3], active_prefix.as_slice());
    let completed_thinking = p.rows[3].clone();
    let mut completed_text_sources = p.rows[4].sources.clone();
    let stream_key = p.rows[4].key;
    let mut end = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking("visible".into()),
            ContentBlock::Text("settled text".into()),
        ],
        json!({"role":"assistant"}),
    );
    octarium_pi::tools::annotate(&mut end);
    let completed_index = r.conversation().timeline.len();
    let expected_end = end.clone();
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: end }).into());
    apply_pi_event(&mut r, (PiEvent::TurnEnd { raw: json!({}) }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    apply_pi_event(
        &mut r,
        (PiEvent::ExtensionNotification {
            message: "later".into(),
            level: ExtensionNotificationLevel::Info,
            raw: json!({}),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let timeline = &r.conversation().timeline;
    assert_eq!(completed_index, 2);
    assert_eq!(timeline.len(), completed_index + 3);
    assert_eq!(&timeline[..completed_index], preceding.as_slice());
    let TimelineItem::Message(actual_end) = &timeline[completed_index] else {
        panic!("completed message");
    };
    assert!(actual_end.observation_sequence.is_some());
    let mut source_message = actual_end.clone();
    source_message.observation_sequence = None;
    source_message.block_sequences.clear();
    assert_eq!(source_message, expected_end);
    assert_eq!(
        timeline[completed_index + 2],
        TimelineItem::Notification {
            message: "later".into(),
            level: ExtensionNotificationLevel::Info
        }
    );
    assert_eq!(p.rows.len(), 7);
    assert_eq!(&p.rows[..3], preceding_rows.as_slice());
    assert_eq!(p.rows[3].key, completed_thinking.key);
    let mut sources = completed_thinking.sources.clone();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].timeline_index, None);
    assert!(sources[0].epoch.is_some());
    assert_eq!(completed_text_sources.len(), 1);
    assert_eq!(completed_text_sources[0].timeline_index, None);
    assert_eq!(completed_text_sources[0].epoch, sources[0].epoch);
    sources[0].timeline_index = Some(completed_index);
    sources[0].epoch = None;
    completed_text_sources[0].timeline_index = Some(completed_index);
    completed_text_sources[0].epoch = None;
    let mut body = completed_thinking.body.clone();
    let DisplayBody::Information(thinking) = &mut body else {
        unreachable!()
    };
    assert_eq!(thinking.sections.len(), 1);
    assert_eq!(thinking.sections[0].sources, completed_thinking.sources);
    thinking.sections[0].sources = sources.clone();
    assert_eq!(thinking.state, Some(crate::domain::ActivityState::Running));
    thinking.state = Some(crate::domain::ActivityState::Succeeded);
    assert_eq!(p.rows[3].sources, sources);
    assert_eq!(p.rows[3].body, body);
    assert_eq!(p.rows[4].sources, completed_text_sources);
    assert!(
        matches!(&p.rows[4].body, DisplayBody::Prose { role: MessageRole::Assistant, blocks } if blocks.len() == 1 && blocks[0].text.as_deref() == Some("settled text"))
    );
    let layout: Vec<_> = p
        .rows
        .iter()
        .map(|row| {
            assert_eq!(row.sources.len(), 1);
            assert!(row.sources[0].epoch.is_none());
            (row.sources[0].timeline_index, row.sources[0].block_index)
        })
        .collect();
    assert_eq!(
        layout,
        vec![
            (Some(0), 0),
            (Some(0), 1),
            (Some(1), 0),
            (Some(2), 0),
            (Some(2), 1),
            (Some(3), 0),
            (Some(4), 0)
        ]
    );
    let TimelineItem::WorkDuration(elapsed) = timeline[completed_index + 1] else {
        unreachable!()
    };
    assert_eq!(p.rows[5].body, DisplayBody::WorkDuration(elapsed));
    let DisplayBody::Information(note) = &p.rows[6].body else {
        unreachable!()
    };
    assert_eq!(
        note.kind,
        projection::InformationKind::Notice(ExtensionNotificationLevel::Info)
    );
    assert_eq!(note.label, None);
    assert_eq!(note.summary.target, None);
    assert_eq!(note.summary.preview, "later");
    assert_eq!(note.sections.len(), 1);
    assert_eq!(note.sections[0].kind, SectionKind::Detail);
    assert_eq!(note.sections[0].contents.len(), 1);
    assert_eq!(note.sections[0].contents[0].text, "later");
    assert!(!note.expandable);
    assert!(!note.error);
    assert_eq!(note.state, None);
    assert_eq!(
        p.rows
            .iter()
            .map(|row| row.key)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        7
    );
    let settled = p.rows.iter().position(|row| matches!(&row.body, DisplayBody::Prose { blocks, .. }
        if blocks.iter().any(|block| block.text.as_ref().is_some_and(|text| text.as_ref() == "settled text")))).unwrap();
    assert_eq!(p.rows[settled].key, stream_key);
    assert_eq!(p.rows[settled].sources[0].timeline_index, Some(2));
    assert!(matches!(
        p.rows[settled + 1].body,
        DisplayBody::WorkDuration(_)
    ));
    assert!(
        matches!(&p.rows[settled + 2].body, DisplayBody::Information(info) if info.summary.preview == "later")
    );
    assert_eq!(settled + 3, p.rows.len());
}
