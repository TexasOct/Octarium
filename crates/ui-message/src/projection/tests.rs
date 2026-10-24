//! Private cache invariants use borrowed domain inputs without a session host.
use super::{DisplayBody, InformationKind, Presentation};
use crate::domain::session::message::{ContentBlock, MessageRole, NormalizedMessage};
use crate::domain::{ActivityItem, ConversationPhase, TimelineItem};
use crate::transcript_input::{TranscriptRead, TranscriptRevision};
use serde_json::json;
use std::collections::BTreeMap;

fn read<'a>(
    timeline: &'a [TimelineItem],
    activities: &'a BTreeMap<String, ActivityItem>,
) -> TranscriptRead<'a> {
    TranscriptRead {
        timeline,
        streaming: None,
        streaming_hidden: false,
        phase: &ConversationPhase::Settled,
        activities,
        sources: TranscriptRevision::Canonical(0),
        stream: TranscriptRevision::NoStream,
        active: None,
        retained: None,
        completed: &[],
        work_started_at: None,
    }
}

#[test]
fn compaction_summary_has_stable_disclosure_and_preserves_full_text() {
    let summary = "## Context\n\nKeep every detail.\n\t中文 summary\n".repeat(30);
    let timeline = vec![
        TimelineItem::Message(NormalizedMessage::new(
            MessageRole::CompactionSummary,
            vec![ContentBlock::Text(summary.clone())],
            json!({"role":"compactionSummary", "summary":summary, "tokensBefore":8192}),
        )),
        TimelineItem::Notification {
            message: "Auto-compacted context during team run".into(),
            level: crate::domain::session::message::ExtensionNotificationLevel::Info,
        },
    ];
    let activities = BTreeMap::new();
    let mut presentation = Presentation::default();
    presentation.update_read(read(&timeline, &activities), |_, _| true);
    assert_eq!(presentation.rows.len(), 2);
    let key = presentation.rows[0].key;
    let DisplayBody::Information(info) = &presentation.rows[0].body else {
        panic!("summary must be informational");
    };
    assert_eq!(
        info.kind,
        InformationKind::Message(MessageRole::CompactionSummary)
    );
    assert!(info.kind.supports_disclosure());
    assert!(info.expandable);
    assert_eq!(info.sections[0].contents[0].text.as_ref(), summary);
    let DisplayBody::Information(notice) = &presentation.rows[1].body else {
        panic!("notification must remain informational");
    };
    assert!(!notice.kind.supports_disclosure());
    presentation.update_read(read(&timeline, &activities), |_, _| true);
    assert_eq!(presentation.rows[0].key, key);
}

#[test]
fn reply_workflow_sibling_text_invalidates_cached_designation() {
    let first = "```js\nactual();\n```\n";
    let mut timeline = vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Text(first.into()),
            ContentBlock::ToolCall {
                id: "native".into(),
                name: "subagent".into(),
                arguments: json!({"workflow":true}),
                argument_buffer: String::new(),
            },
            ContentBlock::Text("explanation".into()),
        ],
        json!({}),
    ))];
    let activities = BTreeMap::new();
    let mut p = Presentation::default();
    p.update_read(read(&timeline, &activities), |_, _| true);
    assert_eq!(
        p.rows
            .iter()
            .filter(|row| matches!(&row.body,
                DisplayBody::Information(info) if info.kind == InformationKind::ExecutionCode
            ))
            .count(),
        1
    );
    let atom = p.committed[0].atoms[0].clone();
    let TimelineItem::Message(message) = &mut timeline[0] else {
        unreachable!()
    };
    message.blocks[2] = ContentBlock::Text("```js\nsecond();\n```".into());
    let folded = p.fold_execution(vec![atom], read(&timeline, &activities));
    assert!(
        matches!(folded[0].row.body, DisplayBody::Prose { .. }),
        "same original row and calls cannot hide sibling ambiguity"
    );
}
