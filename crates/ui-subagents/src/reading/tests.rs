use octarium_domain::session::{
    history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageRole, NormalizedMessage},
};
use serde_json::json;

use super::*;

fn inspection(sequence: u64) -> ObservationInspection {
    let history = json!({"version":1,"sessionId":"child","leafId":"active","entries":[], 
        "truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
    let raw = json!({
        "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"request","revision":sequence,
        "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "history":history,
        "stream":{"attempt":"attempt","sequence":sequence,"sessionId":"child","messages":[
            {"key":"live","role":"assistant","kind":"text","text":"same text","phase":"streaming"}]}
    });
    let entry = |id: &str, parent: Option<&str>, text: &str| SessionEntry {
        meta: EntryMeta::new(
            Some(id.into()),
            parent.map(str::to_owned),
            None,
            json!({"id":id}),
        ),
        kind: SessionEntryKind::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(text.into())],
            json!({"role":"assistant"}),
        )),
    };
    let mut reply: octarium_domain::session::subagents::observation::ObservationInspectReply =
        serde_json::from_value(raw.clone()).unwrap();
    reply.stream.as_mut().unwrap().messages[0].normalized = Some(Box::new(
        octarium_domain::session::subagents::ChildMessageEvidence {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("same text".into())],
                json!({"role":"assistant"}),
            ),
            execution: vec![],
            append_message: true,
        },
    ));
    ObservationInspection {
        reply,
        history: Some(HistoryBatch {
            entries: vec![
                entry("root", None, "root"),
                entry("active", Some("root"), "same text"),
                entry("sibling", Some("root"), "must not appear"),
            ],
            leaf_id: Some("active".into()),
            usage: None,
            hooks: vec![],
            hook_retention: None,
        }),
        source: raw.to_string(),
    }
}

#[test]
fn canonical_child_user_send_time_reaches_shared_rows_without_tagging_live_tail() {
    let mut input = inspection(1);
    let entry = &mut input.history.as_mut().unwrap().entries[0];
    entry.meta.timestamp = Some("2026-11-12T23:05:00Z".into());
    let SessionEntryKind::Message(message) = &mut entry.kind else {
        unreachable!()
    };
    message.role = MessageRole::User;
    let mut reader = Reader::default();
    assert!(reader.adopt(&input));
    let reading = reader.reading().unwrap();
    assert_eq!(
        reading.rows[0].sent_at,
        octarium_i18n::format::SentAt::parse("2026-11-12T23:05:00Z")
    );
    assert!(reading.rows[1..].iter().all(|row| row.sent_at.is_none()));
}

#[test]
fn canonical_active_ancestry_plus_live_tail_do_not_text_deduplicate() {
    let mut reader = Reader::default();
    assert!(reader.adopt(&inspection(1)));
    let reading = reader.reading().unwrap();
    assert!(matches!(
        reading.status,
        ReadingStatus::Canonical {
            ancestry: 2,
            tail: 1
        }
    ));
    assert_eq!(reading.rows.len(), 3);
    let contents: Vec<_> = reading
        .rows
        .iter()
        .flat_map(|row| row.sections.iter().map(|section| section.text.as_ref()))
        .collect();
    assert_eq!(
        contents.iter().filter(|text| **text == "same text").count(),
        2
    );
    assert!(!contents.iter().any(|text| text.contains("must not appear")));
}

#[test]
fn refresh_retains_source_keys_and_identical_current_reply_settles_carried_reading() {
    let mut reader = Reader::default();
    let inspection = inspection(1);
    reader.adopt(&inspection);
    let before = reader.reading().unwrap();
    let keys: Vec<_> = before.rows.iter().map(|row| row.id).collect();
    assert!(reader.mark_refreshing());
    assert!(reader.reading().unwrap().last_good);
    assert!(!reader.mark_refreshing());
    assert!(reader.settle());
    let after = reader.reading().unwrap();
    assert!(!after.last_good);
    assert_eq!(
        keys,
        after.rows.iter().map(|row| row.id).collect::<Vec<_>>()
    );
    assert!(Arc::ptr_eq(&before.rows, &after.rows));
    assert!(!reader.settle());
    let mut replacement = Reader::default();
    replacement.adopt(&inspection);
    assert_ne!(
        keys,
        replacement
            .reading()
            .unwrap()
            .rows
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn locale_switch_reprojects_the_reading() {
    let mut reader = Reader::default();
    let inspection = inspection(1);
    reader.adopt(&inspection);
    let before = reader.reading().unwrap();
    assert!(reader.set_locale(SupportedLocale::ZhCn));
    let after = reader.reading().unwrap();
    assert!(
        !Arc::ptr_eq(&before.rows, &after.rows),
        "projected rows must be rebuilt under the new locale"
    );
    assert_eq!(before.status, after.status, "status is not a projection");
    assert!(!reader.set_locale(SupportedLocale::ZhCn));
}
