use std::{
    num::NonZeroUsize,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use octarium_api::{
    Backend, BackendError, BackendHandle, Cancellation, Capabilities, Command, CommandResult,
    ErrorCode, LocalLifetimePolicy, Query, QueryResult, RequestHandle, RequestId, ServiceId,
    SessionHistoryPage, SessionKey, SnapshotSubscription, Wake,
    identity::ResourceKey,
    requests::{AdmittedRequest, RequestQueue, RequestReceiver},
};
use octarium_domain::{
    SessionId,
    session::{
        history::{EntryMeta, SessionEntry, SessionEntryKind},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
    workspace::WorkspaceId,
};
use octarium_logging::{Level, Logger, LoggingGuard, LoggingOptions};
use octarium_ui_message::{
    navigation::{Navigation, NavigationIntent, NavigationView},
    rows::TranscriptRow,
};
use serde_json::{Value, json};

use super::{super::HistoryPager, *};

fn test_logger() -> (tempfile::TempDir, LoggingGuard, Logger) {
    test_logger_with_filter("octarium=debug")
}

fn test_logger_with_filter(filter: &str) -> (tempfile::TempDir, LoggingGuard, Logger) {
    let root = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        LoggingOptions::new()
            .with_directory(root.path())
            .unwrap()
            .with_stderr(false)
            .with_filter(filter)
            .unwrap(),
    )
    .unwrap();
    let logger = guard.logger();
    (root, guard, logger)
}

fn finish(guard: LoggingGuard, logger: &Logger) -> (String, String) {
    assert_eq!(logger.health().invalid_fields(), 0);
    let directory = logger.directory().unwrap().to_owned();
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let json = std::fs::read_to_string(directory.join("segment-00000001.jsonl")).unwrap();
    let text = std::fs::read_to_string(directory.join("segment-00000001.log")).unwrap();
    (json, text)
}

fn records<'a>(json: &'a str, event: &str) -> Vec<Value> {
    json.lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["event"] == event)
        .collect()
}

fn identity() -> (ServiceId, SessionKey) {
    let service = ServiceId {
        backend: octarium_api::BackendId::parse("paging").unwrap(),
        epoch: 1,
    };
    let key = SessionKey {
        workspace: octarium_api::WorkspaceKey {
            backend: service.backend.clone(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId("session".into()),
    };
    (service, key)
}

fn secret_identity() -> (ServiceId, SessionKey) {
    let service = ServiceId {
        backend: octarium_api::BackendId::parse("SECRET-backend").unwrap(),
        epoch: 1,
    };
    let key = SessionKey {
        workspace: octarium_api::WorkspaceKey {
            backend: service.backend.clone(),
            workspace: WorkspaceId::parse("SECRET-workspace").unwrap(),
        },
        session: SessionId("SECRET-session".into()),
    };
    (service, key)
}

fn entry(id: &str, parent: Option<&str>) -> SessionEntry {
    let mut message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text(format!("SECRET-body-{id}"))],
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
    view: &str,
    entries: Vec<SessionEntry>,
    next_older: Option<&str>,
) -> SessionHistoryPage {
    SessionHistoryPage {
        session: key.clone(),
        service: service.clone(),
        incarnation,
        view: view.into(),
        entries,
        next_older: next_older.map(str::to_owned),
        source_bytes: 11,
        scanned_bytes: 22,
    }
}

struct TestBackend {
    service: ServiceId,
    queue: RequestQueue<Query, QueryResult>,
    receiver: Mutex<RequestReceiver<Query, QueryResult>>,
    refuse: AtomicBool,
}

impl TestBackend {
    fn start(service: &ServiceId) -> Arc<Self> {
        let (queue, receiver) =
            RequestQueue::bounded(service.clone(), NonZeroUsize::new(8).unwrap());
        Arc::new(Self {
            service: service.clone(),
            queue,
            receiver: Mutex::new(receiver),
            refuse: AtomicBool::new(false),
        })
    }

    fn refuse(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    fn answer(&self, result: Result<QueryResult, BackendError>) {
        let admitted: AdmittedRequest<Query, QueryResult> =
            self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(admitted.completion.begin_execution().unwrap());
        admitted.completion.complete(result).unwrap();
    }
}

impl Backend for TestBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: false,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: false,
            request_capacity: NonZeroUsize::new(8).unwrap(),
            subscription_capacity: NonZeroUsize::new(1).unwrap(),
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }

    fn command(&self, _: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "history fixture has no commands",
        ))
    }

    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(BackendError::new(
                ErrorCode::ReadFailed,
                "SECRET-error-request",
            ));
        }
        self.queue.submit(query)
    }

    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        _: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "history fixture has no snapshots",
        ))
    }

    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "history fixture has no cancellation",
        ))
    }
}

fn request(
    pager: &mut HistoryPager,
    backend: &BackendHandle,
    key: &SessionKey,
    service: &ServiceId,
    incarnation: u64,
) -> Result<(), BackendError> {
    pager.request(backend, key, service, Some(incarnation))
}

#[test]
fn inventory_is_valid_and_uses_the_reviewed_levels() {
    assert!(octarium_logging::validate_inventory(inventory()).is_ok());
    let actual = inventory()
        .iter()
        .map(|spec| (spec.target(), spec.name(), spec.level()))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        vec![
            (
                "octarium::ui::history",
                "ui.history.lane.opened",
                Level::Info
            ),
            (
                "octarium::ui::history",
                "ui.history.lane.replaced",
                Level::Info
            ),
            (
                "octarium::ui::history",
                "ui.history.page.requested",
                Level::Debug
            ),
            (
                "octarium::ui::history",
                "ui.history.page.installed",
                Level::Debug
            ),
            (
                "octarium::ui::history",
                "ui.history.page.failed",
                Level::Warn
            ),
            (
                "octarium::ui::history",
                "ui.message_window.projected",
                Level::Debug
            ),
            (
                "octarium::ui::history",
                "ui.message_window.join_degraded",
                Level::Warn
            ),
            (
                "octarium::ui::history",
                "ui.message_window.jump_latest",
                Level::Info
            ),
            (
                "octarium::ui::history",
                "ui.message_window.follow_changed",
                Level::Debug
            ),
        ]
    );
}

#[test]
fn paging_diagnostics_are_bounded_scoped_and_never_serialize_source_data() {
    let (_root, guard, logger) = test_logger();
    let (service, key) = secret_identity();
    let service2 = ServiceId {
        epoch: 2,
        ..service.clone()
    };
    let backend = TestBackend::start(&service);
    let handle: BackendHandle = backend.clone();
    let mut pager = HistoryPager::default().with_logger(Some(logger.clone()));

    request(&mut pager, &handle, &key, &service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service,
        1,
        "view",
        vec![entry("one", Some("zero")), entry("two", Some("one"))],
        Some("SECRET-cursor"),
    )))));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service,
        1,
        "view",
        vec![entry("zero", None), entry("one", Some("zero"))],
        None,
    )))));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service2, 2).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service2,
        2,
        "view",
        vec![entry("one", Some("zero")), entry("two", Some("one"))],
        Some("SECRET-cursor-2"),
    )))));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service2, 2).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service2,
        2,
        "SECRET-view",
        vec![entry("other", None)],
        None,
    )))));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service2, 2).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service2,
        1,
        "view",
        vec![entry("intruder", None)],
        None,
    )))));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service2, 2).unwrap();
    backend.answer(Err(BackendError::new(
        ErrorCode::ReadFailed,
        "SECRET-error-poll",
    )));
    assert!(pager.poll(&key));

    request(&mut pager, &handle, &key, &service2, 2).unwrap();
    backend.answer(Ok(QueryResult::Sessions(Vec::new())));
    assert!(pager.poll(&key));

    backend.refuse(true);
    assert!(request(&mut pager, &handle, &key, &service2, 2).is_err());
    backend.refuse(false);

    let (json, text) = finish(guard, &logger);
    assert!(!json.contains("SECRET"));
    assert!(!text.contains("SECRET"));
    let json_events = json
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    let owner_events = json_events
        .iter()
        .filter(|record| record["target"] == TARGET)
        .collect::<Vec<_>>();
    // No owner event is dropped from the scoped set: 2 lane.opened +
    // 1 lane.replaced + 7 page.requested + 3 page.installed + 5 page.failed.
    assert_eq!(owner_events.len(), 18);
    assert!(owner_events.iter().all(|record| {
        record["context"]
            .as_object()
            .is_some_and(|context| !context.is_empty())
    }));

    let opened = records(&json, "ui.history.lane.opened");
    assert_eq!(opened.len(), 2);
    assert_ne!(opened[0]["context"], opened[1]["context"]);
    assert_eq!(opened[0]["level"], "INFO");
    assert_eq!(opened[1]["level"], "INFO");

    let replaced = records(&json, "ui.history.lane.replaced");
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0]["fields"]["reason"], "service");
    assert_eq!(replaced[0]["context"], opened[0]["context"]);

    let requested = records(&json, "ui.history.page.requested");
    // Admitted queries: tail+older on the first service; then tail, wrong
    // view, wrong incarnation, poll error and unexpected result on the second.
    // The immediate request refusal is not admitted and logs only page.failed.
    assert_eq!(requested.len(), 7);
    assert!(requested.iter().all(|record| record["level"] == "DEBUG"));
    assert_eq!(requested[0]["context"], opened[0]["context"]);
    assert_eq!(requested[2]["context"], opened[1]["context"]);
    assert_eq!(requested[0]["fields"]["direction"], "tail");
    assert_eq!(requested[1]["fields"]["direction"], "older");
    assert_eq!(requested[1]["fields"]["pages"], 1);
    assert_eq!(requested[1]["fields"]["entries"], 2);

    let installed = records(&json, "ui.history.page.installed");
    assert_eq!(installed.len(), 3);
    assert!(installed.iter().all(|record| record["level"] == "DEBUG"));
    assert_eq!(installed[0]["context"], opened[0]["context"]);
    assert_eq!(installed[0]["fields"]["received"], 2);
    assert_eq!(installed[0]["fields"]["retained"], 2);
    assert_eq!(installed[0]["fields"]["source_bytes"], 11);
    assert_eq!(installed[0]["fields"]["scanned_bytes"], 22);
    assert_eq!(installed[0]["fields"]["pages"], 1);
    assert_eq!(installed[0]["fields"]["revision"], 1);
    assert_eq!(installed[0]["fields"]["has_older"], true);
    assert_eq!(installed[1]["fields"]["retained"], 3);
    assert_eq!(installed[1]["fields"]["pages"], 2);
    assert_eq!(installed[1]["fields"]["revision"], 2);
    assert_eq!(installed[1]["fields"]["has_older"], false);

    let failed = records(&json, "ui.history.page.failed");
    // Wrong view/adopt, wrong incarnation/adopt, poll, unexpected result and
    // the immediate request refusal: five failures total.
    assert_eq!(failed.len(), 5);
    assert!(failed.iter().all(|record| record["level"] == "WARN"));
    let stages = failed
        .iter()
        .map(|record| record["fields"]["stage"].as_str().unwrap())
        .collect::<Vec<_>>();
    for stage in ["request", "poll", "adopt", "unexpected_result"] {
        assert!(stages.contains(&stage), "missing stage {stage}: {stages:?}");
    }
    assert_eq!(
        failed[0]["fields"]["error_code"], "read_failed",
        "request refusal maps its finite code"
    );
}

#[test]
fn projection_diagnostics_suppress_identical_structure_and_repeat_degradation() {
    let (_root, guard, logger) = test_logger();
    let (service, key) = identity();
    let backend = TestBackend::start(&service);
    let handle: BackendHandle = backend.clone();
    let mut pager = HistoryPager::default().with_logger(Some(logger.clone()));

    request(&mut pager, &handle, &key, &service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        &key,
        &service,
        1,
        "view",
        vec![
            entry("zero", None),
            entry("one", Some("zero")),
            // The later leaf exists but its parent is absent, so the join is
            // reported missing without falling back to the retained prefix.
            entry("missing", Some("absent")),
        ],
        None,
    )))));
    assert!(pager.poll(&key));

    let mut snapshot = crate::controller::drafts::composer::test_snapshot(&key);
    snapshot.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 0,
        omitted_entries: 3,
    });
    snapshot.conversation.leaf_id = Some("one".into());
    pager.project(&key, &service, &snapshot).unwrap();
    pager.project(&key, &service, &snapshot).unwrap();
    snapshot.transcript.stream = snapshot.transcript.stream.saturating_add(1);
    pager.project(&key, &service, &snapshot).unwrap();

    snapshot.conversation.leaf_id = Some("missing".into());
    pager.project(&key, &service, &snapshot).unwrap();
    pager.project(&key, &service, &snapshot).unwrap();

    let namespace = pager.sessions.get(&key).unwrap().namespace;
    assert!(
        pager
            .navigate(
                &key,
                NavigationIntent {
                    namespace,
                    sequence: 10,
                    action: Navigation::JumpLatest,
                },
            )
            .unwrap()
    );
    assert!(
        pager
            .navigate(
                &key,
                NavigationIntent {
                    namespace,
                    sequence: 11,
                    action: Navigation::Follow(false),
                },
            )
            .unwrap()
    );
    assert!(
        pager
            .navigate(
                &key,
                NavigationIntent {
                    namespace,
                    sequence: 12,
                    action: Navigation::Follow(false),
                },
            )
            .unwrap()
    );
    assert!(
        pager
            .navigate(
                &key,
                NavigationIntent {
                    namespace,
                    sequence: 13,
                    action: Navigation::Follow(true),
                },
            )
            .unwrap()
    );

    let (json, text) = finish(guard, &logger);
    assert!(!json.contains("SECRET"));
    assert!(!text.contains("SECRET"));

    let projected = records(&json, "ui.message_window.projected");
    assert_eq!(projected.len(), 2);
    assert!(projected.iter().all(|record| record["level"] == "DEBUG"));
    assert_eq!(projected[0]["fields"]["pages"], 1);
    assert_eq!(projected[0]["fields"]["entries"], 3);
    assert_eq!(projected[0]["fields"]["join"], "joined");
    assert_eq!(projected[0]["fields"]["missing"], false);
    assert_eq!(projected[1]["fields"]["join"], "joined");
    assert_eq!(projected[1]["fields"]["missing"], true);

    let degraded = records(&json, "ui.message_window.join_degraded");
    assert_eq!(degraded.len(), 1);
    assert_eq!(degraded[0]["level"], "WARN");
    assert_eq!(degraded[0]["fields"]["join"], "joined");
    assert_eq!(degraded[0]["fields"]["missing"], true);

    let jump = records(&json, "ui.message_window.jump_latest");
    assert_eq!(jump.len(), 1);
    assert_eq!(jump[0]["level"], "INFO");
    assert_eq!(jump[0]["fields"]["sequence"], 10);
    assert_eq!(jump[0]["fields"]["namespace"], namespace);
    assert_eq!(jump[0]["fields"]["pages"], 1);
    assert_eq!(jump[0]["fields"]["entries"], 3);

    let follow = records(&json, "ui.message_window.follow_changed");
    assert_eq!(follow.len(), 2);
    assert!(follow.iter().all(|record| record["level"] == "DEBUG"));
    assert_eq!(follow[0]["fields"]["following"], false);
    assert_eq!(follow[0]["fields"]["sequence"], 11);
    assert_eq!(follow[1]["fields"]["following"], true);
    assert_eq!(follow[1]["fields"]["sequence"], 13);
}

#[derive(Debug, PartialEq)]
struct ParityState {
    rows: Vec<(
        u64,
        String,
        String,
        String,
        String,
        bool,
        usize,
        Vec<(u64, u64)>,
    )>,
    namespace: u64,
    pages: u64,
    entries: usize,
    navigation: NavigationView,
    navigation_sequence: u64,
}

fn row_signature(
    rows: &[TranscriptRow],
) -> Vec<(
    u64,
    String,
    String,
    String,
    String,
    bool,
    usize,
    Vec<(u64, u64)>,
)> {
    let base = rows.first().map_or(0, |row| row.id.namespace());
    rows.iter()
        .map(|row| {
            let id = format!("{:?}", row.id);
            let display = id
                .split_once(", ")
                .map_or(id.as_str(), |(_, display)| display)
                .to_owned();
            let sources = row
                .sources
                .iter()
                .map(|&(source, occurrence)| (source.saturating_sub(base), occurrence))
                .collect();
            (
                row.id.namespace().saturating_sub(base),
                display,
                row.title.clone(),
                row.summary.clone(),
                row.accessibility_label.clone(),
                row.error,
                row.sections.len(),
                sources,
            )
        })
        .collect()
}

fn run_parity_flow(
    pager: &mut HistoryPager,
    backend: &TestBackend,
    handle: &BackendHandle,
    service: &ServiceId,
    key: &SessionKey,
) -> ParityState {
    request(pager, handle, key, service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        key,
        service,
        1,
        "view",
        vec![entry("one", Some("zero")), entry("two", Some("one"))],
        Some("SECRET-cursor"),
    )))));
    assert!(pager.poll(key));

    request(pager, handle, key, service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        key,
        service,
        1,
        "view",
        vec![entry("zero", None)],
        None,
    )))));
    assert!(pager.poll(key));

    let mut snapshot = crate::controller::drafts::composer::test_snapshot(key);
    snapshot.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 0,
        omitted_entries: 3,
    });
    snapshot.conversation.leaf_id = Some("two".into());
    let (rows, _) = pager.project(key, service, &snapshot).unwrap();
    let before_jump = row_signature(&rows);

    let namespace = pager.sessions.get(key).unwrap().namespace;
    assert!(
        pager
            .navigate(
                key,
                NavigationIntent {
                    namespace,
                    sequence: 10,
                    action: Navigation::JumpLatest,
                },
            )
            .unwrap()
    );
    assert!(
        pager
            .navigate(
                key,
                NavigationIntent {
                    namespace,
                    sequence: 11,
                    action: Navigation::Follow(false),
                },
            )
            .unwrap()
    );
    assert!(
        pager
            .navigate(
                key,
                NavigationIntent {
                    namespace,
                    sequence: 12,
                    action: Navigation::Follow(true),
                },
            )
            .unwrap()
    );

    request(pager, handle, key, service, 1).unwrap();
    backend.answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
        key,
        service,
        1,
        "view",
        vec![
            entry("zero", None),
            entry("one", Some("zero")),
            entry("two", Some("one")),
        ],
        None,
    )))));
    assert!(pager.poll(key));
    let (rows, _) = pager.project(key, service, &snapshot).unwrap();
    assert_eq!(before_jump, row_signature(&rows));

    let session = pager.sessions.get(key).unwrap();
    let base = rows.first().map_or(0, |row| row.id.namespace());
    ParityState {
        rows: row_signature(&rows),
        namespace: session.namespace.saturating_sub(base),
        pages: session.pages,
        entries: session.entries.len(),
        navigation: session.navigation,
        navigation_sequence: session.navigation_sequence,
    }
}

#[test]
fn absent_and_filtered_off_loggers_leave_rows_and_navigation_identical() {
    let (_root, guard, logger) =
        test_logger_with_filter("octarium=debug,octarium::ui::history=off");
    let (service, key) = identity();
    let backend = TestBackend::start(&service);
    let handle: BackendHandle = backend.clone();

    let mut absent = HistoryPager::default();
    let absent_state = run_parity_flow(&mut absent, &backend, &handle, &service, &key);

    let mut filtered = HistoryPager::default().with_logger(Some(logger.clone()));
    let filtered_state = run_parity_flow(&mut filtered, &backend, &handle, &service, &key);
    assert_eq!(absent_state, filtered_state);

    let (json, text) = finish(guard, &logger);
    assert!(
        !json.trim().is_empty(),
        "filtered logger still wrote framework events"
    );
    assert!(!json.contains("SECRET"));
    assert!(!text.contains("SECRET"));
    assert!(
        json.lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .all(|record| record["target"] != TARGET)
    );
}
