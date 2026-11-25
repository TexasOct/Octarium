use std::collections::HashSet;

use octarium_api::{BackendId, ServiceId, SessionHistoryPage};
use octarium_domain::{
    SessionId,
    session::{
        history::{EntryMeta, SessionEntry, SessionEntryKind},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
    workspace::WorkspaceId,
};
use serde_json::json;

use super::*;

fn identity() -> (ServiceId, SessionKey) {
    let backend = BackendId::parse("paging").unwrap();
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 1,
    };
    let key = SessionKey {
        workspace: octarium_api::WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId("session".into()),
    };
    (service, key)
}

fn entry(id: &str, parent: Option<&str>) -> SessionEntry {
    let mut message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text(id.into())],
        json!({"id": id}),
    );
    message.source_entry_id = Some(id.into());
    SessionEntry {
        meta: EntryMeta::new(
            Some(id.into()),
            parent.map(str::to_owned),
            None,
            json!({"id": id}),
        ),
        kind: SessionEntryKind::Message(message),
    }
}

fn page(
    key: &SessionKey,
    service: &ServiceId,
    incarnation: u64,
    entries: Vec<SessionEntry>,
    next_older: Option<&str>,
) -> SessionHistoryPage {
    SessionHistoryPage {
        session: key.clone(),
        service: service.clone(),
        incarnation,
        view: "view".into(),
        entries,
        next_older: next_older.map(str::to_owned),
        source_bytes: 0,
        scanned_bytes: 0,
    }
}

fn lane(key: &SessionKey, service: &ServiceId) -> PagedSession {
    PagedSession::new(key.clone(), service.clone(), 1, 7)
}

fn ids(session: &PagedSession) -> Vec<&str> {
    session
        .entries
        .iter()
        .map(|entry| entry.meta.id.as_deref().unwrap())
        .collect()
}

#[test]
fn tail_page_installs_and_advances_the_cursor() {
    let (service, key) = identity();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", Some("zero")), entry("two", Some("one"))],
        Some("older"),
    ))
    .unwrap();

    assert_eq!(ids(&lane), ["one", "two"]);
    assert_eq!(lane.next_older.as_deref(), Some("older"));
    assert_eq!(lane.pages, 1);
}

#[test]
fn older_page_prepends_without_duplicating_the_overlap() {
    let (service, key) = identity();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", Some("zero")), entry("two", Some("one"))],
        Some("older"),
    ))
    .unwrap();
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("zero", None), entry("one", Some("zero"))],
        None,
    ))
    .unwrap();

    assert_eq!(ids(&lane), ["zero", "one", "two"]);
    assert_eq!(lane.next_older, None);
    assert_eq!(lane.pages, 2);
}

#[test]
fn a_page_from_another_reader_never_replaces_the_prefix() {
    let (service, key) = identity();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", None)],
        Some("older"),
    ))
    .unwrap();

    assert!(
        lane.apply_page(page(&key, &service, 2, vec![entry("intruder", None)], None,))
            .is_err()
    );
    assert_eq!(ids(&lane), ["one"]);
    assert_eq!(lane.next_older.as_deref(), Some("older"));
}

#[test]
fn projection_joins_the_paged_prefix_to_the_snapshot() {
    let (service, key) = identity();
    let mut snapshot = crate::controller::drafts::composer::test_snapshot(&key);
    snapshot.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 0,
        omitted_entries: 2,
    });
    snapshot.conversation.leaf_id = Some("two".into());
    let mut pager = HistoryPager::default();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", None), entry("two", Some("one"))],
        None,
    ))
    .unwrap();
    pager.sessions.insert(key.clone(), lane);

    let (rows, namespace) = pager.project(&key, &service, &snapshot).unwrap();

    assert!(!rows.is_empty());
    assert_ne!(namespace, 0);
}

#[test]
fn retain_discards_removed_sessions() {
    let (service, key) = identity();
    let mut pager = HistoryPager::default();
    pager.sessions.insert(key.clone(), lane(&key, &service));

    pager.retain(&HashSet::new());

    assert!(pager.sessions.is_empty());
}

#[test]
fn live_projection_creates_a_lane_before_any_page() {
    let (service, key) = identity();
    let snapshot = crate::controller::drafts::composer::test_snapshot(&key);
    let mut pager = HistoryPager::default();

    let (rows, namespace) = pager.project(&key, &service, &snapshot).unwrap();

    assert!(rows.is_empty());
    assert_ne!(namespace, 0);
    assert_eq!(pager.view(&key).unwrap().pages, 0);
    assert!(!pager.view(&key).unwrap().has_older);

    let snapshot = paging_snapshot(&key);
    assert!(pager.project(&key, &service, &snapshot).is_some());
    assert!(pager.view(&key).unwrap().has_older);

    let lane = pager.sessions.get_mut(&key).unwrap();
    lane.apply_page(page(&key, &service, 1, vec![entry("oldest", None)], None))
        .unwrap();
    assert!(pager.project(&key, &service, &snapshot).is_some());
    assert!(
        !pager.view(&key).unwrap().has_older,
        "the cursor is exhausted"
    );
}

#[test]
fn a_changed_source_view_preserves_the_prefix_until_a_connected_tail_arrives() {
    let (service, key) = identity();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", None)],
        Some("older"),
    ))
    .unwrap();

    let mut changed = page(&key, &service, 1, vec![entry("other", None)], None);
    changed.view = "rewritten".into();

    assert_eq!(
        lane.apply_page(changed.clone()).unwrap_err().code,
        ErrorCode::HistoryResetRequired
    );
    assert_eq!(
        lane.install_page(changed, true).unwrap_err().code,
        ErrorCode::HistoryResetRequired
    );
    let mut reused_id = page(
        &key,
        &service,
        1,
        vec![entry("one", Some("different-parent"))],
        None,
    );
    reused_id.view = "rewritten".into();
    assert_eq!(
        lane.install_page(reused_id, true).unwrap_err().code,
        ErrorCode::HistoryResetRequired,
        "a reused native ID is not proof of an unchanged record"
    );
    assert_eq!(ids(&lane), ["one"]);
    assert_eq!(lane.pages, 1);
    assert_eq!(lane.revision, 1);
    assert_eq!(lane.next_older.as_deref(), Some("older"));

    let mut recovered = page(&key, &service, 1, vec![entry("one", None)], None);
    recovered.view = "rewritten".into();
    lane.install_page(recovered, true).unwrap();
    assert_eq!(ids(&lane), ["one"]);
    assert_eq!(lane.view.as_deref(), Some("rewritten"));
    assert_eq!(lane.next_older, None);
}

#[test]
fn full_window_slides_older_by_evicting_newer_and_slides_back_down() {
    let (service, key) = identity();
    let mut lane = lane(&key, &service);
    use super::admission::MAX_WINDOW_ENTRIES;

    lane.entries = (1..=MAX_WINDOW_ENTRIES)
        .map(|i| entry(&i.to_string(), Some(&(i - 1).to_string())))
        .collect();
    lane.view = Some(page(&key, &service, 1, Vec::new(), None).view);
    lane.next_older = Some("before-one".into());
    lane.tail_anchor = Some((MAX_WINDOW_ENTRIES + 1).to_string());
    lane.pages = 8;
    lane.revision = 8;
    let older = page(
        &key,
        &service,
        1,
        vec![entry("0", None), entry("1", Some("0"))],
        None,
    );

    // Loading older at the window ceiling evicts from the newer end instead of
    // failing with Backpressure.
    lane.apply_page(older).unwrap();
    assert_eq!(lane.next_older, None);
    assert_eq!(lane.revision, 9);
    assert_eq!(lane.entries.len(), MAX_WINDOW_ENTRIES);
    assert_eq!(ids(&lane)[0], "0");
    assert_eq!(
        ids(&lane)[MAX_WINDOW_ENTRIES - 1],
        (MAX_WINDOW_ENTRIES - 1).to_string()
    );
    assert!(lane.has_newer(), "evicted newer slice must be reloadable");
    assert!(!lane.has_older(), "older cursor reached root");
    assert_eq!(
        lane.newer_anchors.last().unwrap().anchor.as_deref(),
        Some((MAX_WINDOW_ENTRIES + 1).to_string().as_str())
    );

    // Loading the evicted newer slice back appends it and evicts the oldest
    // entry from the front, re-enabling upward loading via anchored reopen.
    let newer = page(
        &key,
        &service,
        1,
        vec![
            entry(
                &(MAX_WINDOW_ENTRIES - 1).to_string(),
                Some(&(MAX_WINDOW_ENTRIES - 2).to_string()),
            ),
            entry(
                &MAX_WINDOW_ENTRIES.to_string(),
                Some(&(MAX_WINDOW_ENTRIES - 1).to_string()),
            ),
        ],
        None,
    );
    let revision = lane.revision;
    assert_eq!(
        lane.install_newer_page(newer.clone(), &["0".into()])
            .unwrap_err()
            .code,
        ErrorCode::Backpressure
    );
    assert_eq!(lane.revision, revision);
    assert_eq!(ids(&lane)[0], "0");
    assert!(
        lane.has_newer(),
        "a denied slide must keep the newer boundary"
    );
    assert!(!lane.install_newer_page(newer, &[]).unwrap());
    assert_eq!(lane.entries.len(), MAX_WINDOW_ENTRIES);
    assert_eq!(ids(&lane)[0], "1");
    assert_eq!(
        ids(&lane)[MAX_WINDOW_ENTRIES - 1],
        MAX_WINDOW_ENTRIES.to_string()
    );
    assert!(!lane.has_newer(), "back at live boundary");
    assert!(
        lane.has_older(),
        "evicting oldest entries must re-enable older loading"
    );
    assert!(lane.older_evicted);
    assert_eq!(lane.next_older, None);
    assert_eq!(lane.view, None);

    // Scrolling back up reopens under a fresh view anchored before entries[1]
    // and proves exact overlap with entries[0].
    let mut reopened = page(
        &key,
        &service,
        1,
        vec![entry("0", None), entry("1", Some("0"))],
        None,
    );
    reopened.view = "reopened-view".into();
    lane.install_older_page(reopened, false, &[], |_| None)
        .unwrap();
    assert_eq!(lane.entries.len(), MAX_WINDOW_ENTRIES);
    assert_eq!(ids(&lane)[0], "0");
    assert!(!lane.older_evicted);
    assert!(lane.has_newer());
}

#[test]
fn parking_and_opening_epoch_changes_keep_the_reading_but_drop_pending_io() {
    let (service, key) = identity();
    let mut pager = HistoryPager::default();
    let mut snapshot = paging_snapshot(&key);
    snapshot.summary.session_file = Some("first.jsonl".into());
    let (_, namespace) = pager.project(&key, &service, &snapshot).unwrap();
    let session = pager.sessions.get_mut(&key).unwrap();
    session.read = ReadState::Waiting {
        due: pager.clock.now(),
        generation: 1,
        direction: HistoryRequest::Tail,
        retry_spent: false,
    };
    pager.park(&key);
    assert!(matches!(pager.sessions[&key].read, ReadState::Idle));
    assert_eq!(pager.parked(&key, &service).unwrap().1, namespace);

    snapshot.opening = Some(octarium_api::snapshots::OpeningSnapshot {
        incarnation: 2,
        history_loading: false,
        history_error: None,
        source_revision: 0,
    });
    pager.fence_source(&snapshot);
    pager.fence_read(&snapshot);
    assert_eq!(pager.sessions[&key].incarnation, 2);
    assert_eq!(
        pager.project(&key, &service, &snapshot).unwrap().1,
        namespace
    );

    snapshot.summary.session_file = Some("replacement.jsonl".into());
    pager.fence_source(&snapshot);
    assert!(pager.parked(&key, &service).is_none());
    assert_ne!(
        pager.project(&key, &service, &snapshot).unwrap().1,
        namespace
    );
}

#[test]
fn locale_reaches_the_saved_history_projector() {
    let mut pager = HistoryPager::default();
    let locale = octarium_domain::settings::locale::SupportedLocale::ZhCn;

    assert!(pager.set_locale(locale));
    assert!(!pager.set_locale(locale));
}

#[test]
fn new_session_first_message_with_omitted_headers_or_markers_has_no_earlier_history() {
    let (service, key) = identity();
    let mut pager = HistoryPager::default();

    // Case 1: Brand-new session on first live message before canonical commit.
    let mut live_only = crate::controller::drafts::composer::test_snapshot(&key);
    live_only.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 0,
        omitted_entries: 2,
    });
    live_only.conversation.timeline = vec![octarium_domain::TimelineItem::Message(
        NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text("hello".into())],
            json!({}),
        ),
    )];
    pager.project(&key, &service, &live_only).unwrap();
    assert!(!pager.view(&key).unwrap().has_older);

    // Case 2: First committed message chained back to model_change (root) via metadata.
    let mut rooted = crate::controller::drafts::composer::test_snapshot(&key);
    rooted.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 0,
        omitted_entries: 1,
    });
    let first_msg = entry("user-1", Some("thinking-1"));
    let SessionEntryKind::Message(message) = first_msg.kind else {
        unreachable!();
    };
    rooted.conversation.timeline = vec![octarium_domain::TimelineItem::HistoryMessage(message)];
    rooted.conversation.history_entries = vec![
        EntryMeta::new(Some("model-1".into()), None, None, json!({})),
        EntryMeta::new(
            Some("thinking-1".into()),
            Some("model-1".into()),
            None,
            json!({}),
        ),
        first_msg.meta,
    ];
    pager.project(&key, &service, &rooted).unwrap();
    assert!(!pager.view(&key).unwrap().has_older);
}

#[test]
fn detached_slid_tail_seeds_newer_anchors_and_joins_when_bridged() {
    let (service, key) = identity();
    let mut pager = HistoryPager::default();
    let mut lane = lane(&key, &service);
    lane.apply_page(page(
        &key,
        &service,
        1,
        vec![entry("one", None), entry("two", Some("one"))],
        None,
    ))
    .unwrap();
    pager.sessions.insert(key.clone(), lane);

    // First project while connected at "three" (parent = "two"), establishing verified trail.
    let mut connected_snap = crate::controller::drafts::composer::test_snapshot(&key);
    connected_snap.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 2,
        omitted_entries: 2,
    });
    let three = entry("three", Some("two"));
    let SessionEntryKind::Message(three_msg) = three.kind else {
        unreachable!();
    };
    connected_snap.conversation.timeline =
        vec![octarium_domain::TimelineItem::HistoryMessage(three_msg)];
    connected_snap.conversation.history_entries = vec![three.meta];
    connected_snap.conversation.leaf_id = Some("three".into());
    pager.project(&key, &service, &connected_snap).unwrap();

    // Live window slid forward to "four" (leaving "three" missing in between).
    let mut snapshot = crate::controller::drafts::composer::test_snapshot(&key);
    snapshot.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 3,
        omitted_entries: 3,
    });
    let four = entry("four", Some("three"));
    let SessionEntryKind::Message(four_msg) = four.kind else {
        unreachable!();
    };
    snapshot.conversation.timeline = vec![octarium_domain::TimelineItem::HistoryMessage(four_msg)];
    snapshot.conversation.history_entries = vec![four.meta];
    snapshot.conversation.leaf_id = Some("four".into());

    let (rows, _) = pager.project(&key, &service, &snapshot).unwrap();
    assert_eq!(rows.len(), 2, "only the detached one–two range is proven");
    let view = pager.view(&key).unwrap();
    assert!(
        view.has_newer,
        "a detached range must expose a real downward read before the live boundary"
    );

    // Bridging with the missing entry closes the gap and clears has_newer.
    let lane = pager.sessions.get_mut(&key).unwrap();
    assert!(
        !lane
            .install_newer_page(
                page(
                    &key,
                    &service,
                    1,
                    vec![entry("two", Some("one")), entry("three", Some("two"))],
                    None,
                ),
                &[]
            )
            .unwrap()
    );
    let (rows, _) = pager.project(&key, &service, &snapshot).unwrap();
    assert_eq!(rows.len(), 4, "verified bridge rejoins the live boundary");
    let bridged = pager.view(&key).unwrap();
    assert!(!bridged.has_newer);
}
