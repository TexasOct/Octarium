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
fn a_changed_source_view_resets_the_prefix_for_a_fresh_tail() {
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

    assert!(lane.apply_page(changed).is_err());
    assert!(lane.entries.is_empty());
    assert_eq!(lane.pages, 0);
    assert_eq!(lane.next_older, None);
}

#[test]
fn locale_reaches_the_saved_history_projector() {
    let mut pager = HistoryPager::default();
    let locale = octarium_domain::settings::locale::SupportedLocale::ZhCn;

    assert!(pager.set_locale(locale));
    assert!(!pager.set_locale(locale));
}
