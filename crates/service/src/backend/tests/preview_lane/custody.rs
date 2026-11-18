//! Composed production-pump custody of original preview bodies.
//!
//! These tests drive the real worker pump through FIFO preview admission. They
//! count bodies in production containers only: admitted drafts, timeline
//! messages and the original events still owned by the runtime service queue.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    time::Duration,
};

use octarium_domain::session::{conversation::TimelineItem, projection::StreamingMessage};

use super::*;

const START_COUNT: usize = 130;
const PREVIEW_COUNT_LIMIT: usize = 128;

fn start_envelope(
    key: &octarium_api::SessionKey,
    generation: u64,
    index: usize,
    body: String,
) -> AgentEnvelope {
    let mut start = message(&body);
    start.producer_message_id = Some(format!("producer-{index}"));
    preview_envelope(
        key,
        generation,
        SessionEvent::MessageStart { message: start },
    )
}

fn push_starts(
    h: &mut Harness,
    key: &octarium_api::SessionKey,
    generation: u64,
    bodies: &[String],
) {
    let mut trace = h.trace.lock().unwrap();
    for (index, body) in bodies.iter().enumerate() {
        trace
            .neutral_events
            .push(start_envelope(key, generation, index, body.clone()));
    }
}

fn push_settled(h: &mut Harness, key: &octarium_api::SessionKey, generation: u64) {
    h.trace
        .lock()
        .unwrap()
        .neutral_events
        .push(preview_envelope(
            key,
            generation,
            SessionEvent::AgentSettled,
        ));
}

fn preview_count(h: &Harness, key: &octarium_api::SessionKey) -> usize {
    let conversation = h.worker.state.sessions.sessions[&key.session].conversation();
    conversation.streaming.iter().count() + conversation.suspended_streams.len()
}

/// Each admitted preview body lives in exactly one sparse draft; blocked or
/// sufficed previews retain the original envelope in the service FIFO. Ordinary
/// timeline messages are included because a completed or history-owned body is
/// also a real holder.
fn text_owners<'a>(h: &'a Harness, key: &octarium_api::SessionKey) -> HashMap<&'a str, usize> {
    fn count_message<'a>(
        owners: &mut HashMap<&'a str, usize>,
        message: &'a octarium_domain::session::message::NormalizedMessage,
    ) {
        for block in &message.blocks {
            if let ContentBlock::Text(text) = block {
                *owners.entry(text.as_str()).or_insert(0) += 1;
            }
        }
    }

    let mut owners = HashMap::new();
    let conversation = h.worker.state.sessions.sessions[&key.session].conversation();
    for draft in conversation
        .streaming
        .iter()
        .chain(conversation.suspended_streams.iter())
    {
        for block in draft.blocks.values() {
            if let ContentBlock::Text(text) = block {
                *owners.entry(text.as_str()).or_insert(0) += 1;
            }
        }
    }
    for item in &conversation.timeline {
        match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                count_message(&mut owners, message);
            }
            _ => {}
        }
    }
    for event in h.worker.state.services.runtime.test_retained_events() {
        if event.session_id != key.session {
            continue;
        }
        if let crate::runtime::RuntimeEventKind::Session(SessionEvent::MessageStart { message }) =
            &event.kind
        {
            count_message(&mut owners, message);
        }
    }
    owners
}

fn assert_each_body_owned_once(bodies: &[String], owners: &HashMap<&str, usize>) {
    let mut mismatched = Vec::new();
    for (index, body) in bodies.iter().enumerate() {
        let actual = owners.get(body.as_str()).copied().unwrap_or(0);
        if actual != 1 {
            mismatched.push((index, actual, body.len()));
        }
    }
    assert!(
        mismatched.is_empty(),
        "every original text body must have exactly one production owner; \
         mismatched (producer_index, owner_count, body_len) = {mismatched:?}; \
         total_body_owners = {}",
        owners.values().sum::<usize>()
    );
}

/// Visits every production-held message, including original queued envelopes.
fn visit_messages<'a>(
    h: &'a Harness,
    key: &octarium_api::SessionKey,
    mut visit: impl FnMut(&'a octarium_domain::session::message::NormalizedMessage),
) {
    let conversation = h.worker.state.sessions.sessions[&key.session].conversation();
    for draft in conversation
        .streaming
        .iter()
        .chain(conversation.suspended_streams.iter())
    {
        if let Some(message) = draft.message.as_ref() {
            visit(message);
        }
    }
    for item in &conversation.timeline {
        if let TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) = item {
            visit(message);
        }
    }
    for event in h.worker.state.services.runtime.test_retained_events() {
        if event.session_id != key.session {
            continue;
        }
        if let crate::runtime::RuntimeEventKind::Session(SessionEvent::MessageStart { message }) =
            &event.kind
        {
            visit(message);
        }
    }
}

fn assert_no_canonical_source_identity(h: &Harness, key: &octarium_api::SessionKey) {
    let mut inspected = 0;
    visit_messages(h, key, |message| {
        inspected += 1;
        assert!(
            message.source_entry_id.is_none(),
            "a synthetic preview must not be assigned a canonical source entry id"
        );
    });
    assert!(inspected > 0, "expected production-held preview messages");
}

fn assert_no_artificial_history(h: &Harness, key: &octarium_api::SessionKey) {
    let conversation = h.worker.state.sessions.sessions[&key.session].conversation();
    assert!(
        conversation.history_entries.is_empty(),
        "starting previews must not fabricate history entries"
    );
    assert!(
        !conversation
            .timeline
            .iter()
            .any(|item| matches!(item, TimelineItem::HistoryMessage(_))),
        "starting previews must not fabricate history timeline bodies"
    );
}

#[derive(Debug, PartialEq)]
struct DraftFingerprint {
    producer: Option<String>,
    observation_sequence: Option<u64>,
    block_sequences: BTreeMap<usize, u64>,
    text: Option<String>,
}

fn oldest_draft<'a>(
    h: &'a Harness,
    key: &octarium_api::SessionKey,
) -> Option<&'a StreamingMessage> {
    let conversation = h.worker.state.sessions.sessions[&key.session].conversation();
    conversation
        .suspended_streams
        .first()
        .or(conversation.streaming.as_ref())
}

fn draft_fingerprint(draft: &StreamingMessage) -> DraftFingerprint {
    let message = draft.message.as_ref();
    DraftFingerprint {
        producer: message.and_then(|message| message.producer_message_id.clone()),
        observation_sequence: message.and_then(|message| message.observation_sequence),
        block_sequences: message
            .map(|message| message.block_sequences.clone())
            .unwrap_or_default(),
        text: draft.blocks.values().find_map(|block| match block {
            ContentBlock::Text(text) => Some(text.clone()),
            _ => None,
        }),
    }
}

#[test]
fn count_pressure_control_keeps_every_original_body_owned_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-control");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..START_COUNT)
        .map(|index| format!("custody-control-{index}"))
        .collect();

    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();

    assert_eq!(
        preview_count(&h, &key),
        PREVIEW_COUNT_LIMIT,
        "the admitted preview subset stays at its count bound"
    );
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        START_COUNT - PREVIEW_COUNT_LIMIT,
        "the rejected starts remain in the service FIFO"
    );
    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);

    let before = draft_fingerprint(oldest_draft(&h, &key).expect("oldest retained draft"));
    assert_eq!(before.producer.as_deref(), Some("producer-0"));
    assert!(
        before.observation_sequence.is_some(),
        "the oldest draft has a local observation sequence"
    );
    assert!(
        before.block_sequences.contains_key(&0),
        "the oldest draft retains its sparse block sequence"
    );
    assert_eq!(before.text.as_deref(), Some(bodies[0].as_str()));

    for _ in 0..2 {
        h.drain_runtime();
    }
    let after = draft_fingerprint(oldest_draft(&h, &key).expect("oldest retained draft"));
    assert_eq!(
        before, after,
        "extra pump turns must not change the oldest draft identity or sequences"
    );
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        START_COUNT - PREVIEW_COUNT_LIMIT,
        "extra pump turns retain the blocked service FIFO"
    );
    assert_eq!(
        h.worker.state.services.runtime.queued_events(),
        START_COUNT - PREVIEW_COUNT_LIMIT,
        "extra pumps make no queue progress while the same head is blocked"
    );
    let query = h.backend.query(octarium_api::Query::Registry).unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        query.try_poll().unwrap(),
        octarium_api::RequestPoll::Ready(Ok(_))
    ));
}

#[test]
fn count_pressure_barrier_keeps_every_original_body_owned_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-count-barrier");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..START_COUNT)
        .map(|index| format!("custody-count-{index}"))
        .collect();

    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        START_COUNT - PREVIEW_COUNT_LIMIT
    );

    push_settled(&mut h, &key, generation);
    h.drain_runtime();

    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);
}

#[test]
fn byte_pressure_barrier_keeps_every_original_body_owned_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-byte-barrier");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies = vec!["p".repeat(8 * 1024 * 1024), "x".to_owned(), "y".to_owned()];

    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert!(
        h.worker.pending_preview_count(&key.session) > 0,
        "the byte-excessive start is held rather than admitted"
    );

    push_settled(&mut h, &key, generation);
    h.drain_runtime();

    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);
}

#[test]
fn same_source_release_takes_the_blocked_original_start_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-release");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..=PREVIEW_COUNT_LIMIT)
        .map(|index| format!("custody-release-{index}"))
        .collect();
    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);

    // Controlled prerequisite only: free one preview slot outside this FIFO.
    let mut released = message(&bodies[0]);
    released.producer_message_id = Some("producer-0".into());
    let released = preview_envelope(
        &key,
        generation,
        SessionEvent::MessageEnd { message: released },
    );
    assert_eq!(
        h.worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .route_runtime_event(released),
        crate::sessions::resource::RoutedEvent::Applied
    );

    h.drain_runtime();
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);
    assert_eq!(h.worker.pending_preview_count(&key.session), 0);
    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_eq!(
        owners.get(bodies[PREVIEW_COUNT_LIMIT].as_str()),
        Some(&1),
        "the original blocked Start is admitted exactly once after capacity returns"
    );
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);
}

#[test]
fn source_change_or_close_never_reinterprets_the_blocked_original() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-source");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..=PREVIEW_COUNT_LIMIT)
        .map(|index| format!("custody-source-{index}"))
        .collect();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .adopt_native_session_id(octarium_domain::SessionId::new("source-a"));
    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);

    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .adopt_native_session_id(octarium_domain::SessionId::new("source-b"));
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);

    // Return to the same observed source value: the marker is still new.
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .adopt_native_session_id(octarium_domain::SessionId::new("source-a"));
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);
    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_no_canonical_source_identity(&h, &key);

    let resource = h.worker.state.sessions.get_mut(&key.session).unwrap();
    let request = resource.request_close(std::time::Instant::now());
    let _ = request;
    if matches!(
        resource.close_phase(),
        crate::sessions::resource::ClosePhase::Decision { .. }
    ) {
        let _ = resource.confirm_stop_and_close(std::time::Instant::now());
    }
    if let crate::sessions::resource::ClosePhase::Stopping { generation, .. } =
        resource.close_phase()
    {
        let _ = resource.note_stopped(generation);
    }
    assert!(matches!(
        resource.close_phase(),
        crate::sessions::resource::ClosePhase::Closed
    ));

    h.drain_runtime();
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        0,
        "closed resources follow ordinary rejection and do not retain queue pressure"
    );
    let owners = text_owners(&h, &key);
    assert_eq!(
        owners.get(bodies[PREVIEW_COUNT_LIMIT].as_str()),
        None,
        "the blocked original is never resurrected into the changed source"
    );
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);
    assert_no_canonical_source_identity(&h, &key);
}

#[test]
fn real_pump_warns_once_and_resumes_once_without_logging_payload() {
    let (_logs, guard, logger, directory) = preview_logger();
    let mut h = harness();
    h.worker
        .state
        .services
        .runtime
        .set_test_logger(logger.clone());
    let key = open_and_attach(&mut h, "PRIVATE_SESSION_SENTINEL");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..=PREVIEW_COUNT_LIMIT)
        .map(|index| format!("PRIVATE_PREVIEW_BODY_{index}"))
        .collect();

    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);
    for _ in 0..3 {
        h.worker.pump();
    }
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        1,
        "repeated real pumps keep the unchanged head refused"
    );

    // Controlled prerequisite only: free producer-0 through the existing
    // resource routing seam, outside the FIFO.
    let mut released = message(&bodies[0]);
    released.producer_message_id = Some("producer-0".into());
    let released = preview_envelope(
        &key,
        generation,
        SessionEvent::MessageEnd { message: released },
    );
    assert_eq!(
        h.worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .route_runtime_event(released),
        crate::sessions::resource::RoutedEvent::Applied
    );
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 0);
    assert_eq!(preview_count(&h, &key), PREVIEW_COUNT_LIMIT);
    assert_eq!(h.worker.state.services.runtime.queued_events(), 0);
    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);

    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let (data, records) = read_log_records(&directory);
    assert!(
        !data.contains("PRIVATE_"),
        "no body, session or path sentinel may reach the log"
    );
    let blocked = event_records(&records, "preview.admission.blocked");
    assert_eq!(
        blocked.len(),
        1,
        "one WARN for the original blocked head, no per-pump spam"
    );
    let resumed = event_records(&records, "preview.admission.queue_resumed");
    assert_eq!(resumed.len(), 1, "the controlled release resumes once");
    assert_eq!(blocked[0]["level"], "WARN");
    assert_eq!(resumed[0]["level"], "INFO");
    assert_eq!(blocked[0]["target"], "octarium::runtime");
    assert_eq!(resumed[0]["target"], "octarium::runtime");
    assert_admission_fields(
        blocked[0],
        &[
            "reason",
            "required_previews",
            "budget_previews",
            "required_payload_bytes",
            "budget_payload_bytes",
            "queued_events",
        ],
    );
    assert_admission_fields(resumed[0], &["queued_events"]);
    assert_eq!(blocked[0]["fields"]["reason"], "budget");
    assert_eq!(
        blocked[0]["fields"]["required_previews"],
        (PREVIEW_COUNT_LIMIT + 1) as u64
    );
    assert_eq!(
        blocked[0]["fields"]["budget_previews"],
        PREVIEW_COUNT_LIMIT as u64
    );
    assert!(blocked[0]["fields"]["required_payload_bytes"].is_u64());
    assert!(blocked[0]["fields"]["budget_payload_bytes"].is_u64());
    assert_eq!(blocked[0]["fields"]["queued_events"], 1);
    assert_eq!(resumed[0]["fields"]["queued_events"], 0);
    assert_eq!(
        blocked[0]["context"], resumed[0]["context"],
        "the resumed record keeps the original observation context"
    );
    assert_eq!(blocked[0]["context"]["generation"], generation);
    assert!(blocked[0]["context"]["session_ref"].is_string());
    assert!(blocked[0]["context"]["observation"].is_object());
}

#[test]
fn real_pump_source_change_warns_once_without_a_false_resume() {
    let (_logs, guard, logger, directory) = preview_logger();
    let mut h = harness();
    h.worker
        .state
        .services
        .runtime
        .set_test_logger(logger.clone());
    let key = open_and_attach(&mut h, "PRIVATE_SESSION_SENTINEL_SOURCE");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..=PREVIEW_COUNT_LIMIT)
        .map(|index| format!("PRIVATE_PREVIEW_SOURCE_{index}"))
        .collect();
    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);

    // An actual session-file change rotates the history-source marker; it is
    // not reverted by sync_session_runtimes like an invented native identity.
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .set_session_file(Some(PathBuf::from("/PRIVATE_PREVIEW_PATH")));
    for _ in 0..3 {
        h.worker.pump();
    }
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        1,
        "the same blocked original stays at the FIFO front"
    );
    assert_eq!(
        preview_count(&h, &key),
        PREVIEW_COUNT_LIMIT,
        "the changed source never admits the blocked original"
    );
    let owners = text_owners(&h, &key);
    assert_each_body_owned_once(&bodies, &owners);
    assert_eq!(
        owners.get(bodies[PREVIEW_COUNT_LIMIT].as_str()),
        Some(&1),
        "the blocked original is still owned only by the service FIFO"
    );
    assert_no_canonical_source_identity(&h, &key);
    assert_no_artificial_history(&h, &key);

    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let (data, records) = read_log_records(&directory);
    assert!(
        !data.contains("PRIVATE_"),
        "no body, session or path sentinel may reach the log"
    );
    let blocked = event_records(&records, "preview.admission.blocked");
    assert_eq!(
        blocked.len(),
        2,
        "one budget WARN and one source_changed WARN, no per-pump spam"
    );
    let mut reasons: Vec<&str> = blocked
        .iter()
        .map(|record| record["fields"]["reason"].as_str().unwrap())
        .collect();
    reasons.sort_unstable();
    assert_eq!(reasons, vec!["budget", "source_changed"]);
    for record in &blocked {
        assert_eq!(record["level"], "WARN");
        assert_admission_fields(
            record,
            &[
                "reason",
                "required_previews",
                "budget_previews",
                "required_payload_bytes",
                "budget_payload_bytes",
                "queued_events",
            ],
        );
        assert!(record["fields"]["required_previews"].is_u64());
        assert!(record["fields"]["budget_previews"].is_u64());
        assert!(record["fields"]["required_payload_bytes"].is_u64());
        assert!(record["fields"]["budget_payload_bytes"].is_u64());
        assert!(record["fields"]["queued_events"].is_u64());
    }
    assert_eq!(
        blocked[0]["context"], blocked[1]["context"],
        "both reasons describe the same original observation"
    );
    assert_eq!(blocked[0]["context"]["generation"], generation);
    assert!(
        event_records(&records, "preview.admission.queue_resumed").is_empty(),
        "a still-blocked original must not report a false resume"
    );
}

fn preview_logger() -> (
    tempfile::TempDir,
    octarium_logging::LoggingGuard,
    octarium_logging::Logger,
    PathBuf,
) {
    let logs = tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("octarium=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    (logs, guard, logger, directory)
}

fn read_log_records(directory: &std::path::Path) -> (String, Vec<serde_json::Value>) {
    let mut data = String::new();
    let mut records = Vec::new();
    for entry in fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext == "log" || ext == "jsonl")
        {
            let text = fs::read_to_string(&path).unwrap();
            data.push_str(&text);
            if path.extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    (data, records)
}

fn event_records<'a>(records: &'a [serde_json::Value], event: &str) -> Vec<&'a serde_json::Value> {
    records
        .iter()
        .filter(|record| record["event"] == event)
        .collect()
}

fn assert_admission_fields(record: &serde_json::Value, expected: &[&str]) {
    let fields = record["fields"].as_object().unwrap();
    let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
    names.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(names, expected, "the owned admission schema is exact");
}

#[test]
fn real_release_acknowledges_stop_while_the_fifo_head_is_blocked() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-custody-stop");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bodies: Vec<String> = (0..=PREVIEW_COUNT_LIMIT)
        .map(|index| format!("custody-stop-{index}"))
        .collect();
    push_starts(&mut h, &key, generation, &bodies);
    h.drain_runtime();
    assert_eq!(h.worker.pending_preview_count(&key.session), 1);

    let lease = h.worker.state.services.runtime.lease(&key.session).unwrap();
    let release = h
        .backend
        .command(octarium_api::Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        release.try_poll().unwrap(),
        octarium_api::RequestPoll::Pending
    ));

    h.run_jobs();
    h.worker.pump();
    assert!(matches!(
        release.try_poll().unwrap(),
        octarium_api::RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(
        h.worker
            .state
            .services
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls,
        vec![(key.session.clone(), lease.generation)]
    );
}
