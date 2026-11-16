use octarium_ui_message::transcripts::Transcripts;

use super::*;

#[test]
fn fixed_source_content_and_identities_are_deterministic() {
    let first = build(1000).unwrap();
    let second = build(1000).unwrap();
    assert_eq!(first.service, second.service);
    assert_eq!(first.snapshot.key, second.snapshot.key);
    assert_eq!(first.stats, second.stats);
    assert_eq!(first.snapshot.conversation.timeline.len(), 1000);
    for (index, (left, right)) in first
        .snapshot
        .conversation
        .timeline
        .iter()
        .zip(&second.snapshot.conversation.timeline)
        .enumerate()
    {
        let (TimelineItem::HistoryMessage(left), TimelineItem::HistoryMessage(right)) =
            (left, right)
        else {
            panic!("S1 must contain only committed messages");
        };
        assert_eq!(left, right);
        assert_eq!(
            left.source_entry_id.as_deref(),
            Some(format!("scroll-memory-s1-entry-{index:04}").as_str())
        );
        assert_eq!(left.observation_sequence, Some(index as u64 + 1));
        assert_eq!(
            first.snapshot.conversation.timeline_sequences[index],
            left.observation_sequence
        );
        assert_eq!(
            left.role,
            if index % 2 == 0 {
                MessageRole::User
            } else {
                MessageRole::Assistant
            }
        );
        assert!(matches!(&left.blocks[..], [ContentBlock::Text(_)]));
    }
}

#[test]
fn fixture_is_detached_from_ambient_configuration() {
    // Do not mutate process environment (tests run concurrently). The builder
    // accepts only a count and supplies every identity/metadata value itself.
    let fixture = build(1).unwrap();
    let snapshot = fixture.snapshot;
    assert_eq!(fixture.service.backend.as_str(), "scroll-memory-s1");
    assert_eq!(fixture.service.epoch, 1);
    assert_eq!(
        snapshot.key.workspace.workspace.as_str(),
        "scroll-memory-s1-workspace"
    );
    assert_eq!(snapshot.key.session.0, "scroll-memory-s1-session");
    assert!(snapshot.summary.session_file.is_none());
    assert!(snapshot.summary.workspace_root.as_os_str().is_empty());
    assert_eq!(snapshot.summary.last_activity, 0);
    assert!(snapshot.generation.is_none());
    assert!(snapshot.conversation.current_provider.is_none());
    assert!(snapshot.conversation.current_model.is_none());
    assert!(snapshot.conversation.work_started_at.is_none());
    assert!(snapshot.settings.agent.is_none());
    assert_eq!(snapshot.transcript.sources, REVISION);
    assert_eq!(snapshot.transcript.stream, 0);
    assert_eq!(snapshot.opening.unwrap().incarnation, 1);
}

#[test]
fn size_bounds_checksum_and_payload_counts() {
    assert!(build(0).is_err());
    assert!(build(5001).is_err());
    let small = build(1000).unwrap();
    let large = build(5000).unwrap();
    assert_ne!(small.stats.checksum_fnv1a64, large.stats.checksum_fnv1a64);
    assert_eq!(
        large.stats.source_text_bytes,
        5 * small.stats.source_text_bytes
    );
    assert_eq!(
        large.stats.source_entry_id_bytes,
        5 * small.stats.source_entry_id_bytes
    );
    assert_eq!(
        large.stats.source_raw_json_bytes,
        5 * small.stats.source_raw_json_bytes
    );
    assert_eq!(
        small.stats.source_text_bytes,
        500 * (USER_TEXT.len() + ASSISTANT_TEXT.len())
    );
}

#[test]
fn real_projector_consumes_snapshot_and_reuses_unchanged_revision() {
    let fixture = build(1000).unwrap();
    let mut transcripts = Transcripts::default();
    let rows = transcripts.project(&fixture.service, &fixture.snapshot);
    assert_eq!(rows.len(), 1000);
    let repeated = transcripts.project(&fixture.service, &fixture.snapshot);
    assert!(std::sync::Arc::ptr_eq(&rows, &repeated));
    // Separate owners deliberately avoid same-scope stale revisions when size changes.
    let large = build(5000).unwrap();
    let rows = Transcripts::default().project(&large.service, &large.snapshot);
    assert_eq!(rows.len(), 5000);
}
