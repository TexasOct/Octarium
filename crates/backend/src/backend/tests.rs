//! Headless integration tests for the composed [`LocalBackend`].
//!
//! These drive the real production composition: a [`RuntimeService`] over a
//! deterministic runtime adapter (so no Pi process is spawned), the real
//! contained [`FileServiceAdapter`] and the durable [`WorkspaceRegistryAdapter`]
//! built over an isolated metadata store, and the production [`EventHub`]. The
//! assertions cover the API contracts the desktop will rely on: bounded
//! admission, nonblocking completion, cancellation phases, atomic
//! snapshot+subscription bootstrap, scoped identity and retained outcomes.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use minipi_agent_protocol::RecordedSelection;
use minipi_api::{
    Backend, ErrorCode, QueryResult,
    commands::Command,
    identity::{BackendId, WorkspaceKey},
    queries::Query,
    requests::{Cancellation, RequestPoll},
};
use minipi_domain::workspace::{WorkspaceDefinition, WorkspaceFileId, WorkspaceId};
use tempfile::tempdir;

use super::{LocalBackend, LocalBackendConfig, LocalBackendWorker, REQUEST_CAPACITY};
use crate::{
    domain::SessionId,
    files::{WorkspaceService, api::FileServiceAdapter},
    persistence::{DraftStore, UiMetadataStore},
    pi::process::RuntimeEvent,
    runtime::{EventReadyWake, RuntimeCommandError, RuntimeStatus, RuntimeStopOutcome},
    sessions::service::{RuntimeAdapter, RuntimeService, WorkerJob, WorkerSpawner},
    workspaces::api::WorkspaceRegistryAdapter,
};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

mod attached_initialization;
mod controller_settings;
mod extension_resolution;
mod history_preview;
mod initialization;
mod inspection;
mod logging;
mod native_commands;
mod preparation;
mod preparation_admission;
mod presentation;
mod projection_history;
mod prompt_ownership;
mod queue_items;
mod rename;
mod rename_activity;
mod request_producer;
mod runtime_intent;
mod source_opening;
mod startup_projection;

#[test]
fn publication_shares_one_immutable_version_with_all_observers() {
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    let mut h = harness();
    let key = h.session_key("shared-snapshot");
    h.worker.open_session(key.clone()).unwrap();
    let a = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let b = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert!(Arc::ptr_eq(
        &a.snapshot.sessions[0],
        &b.snapshot.sessions[0]
    ));
    h.worker.publish_session(&key.session).unwrap();
    let event_snapshot = |reader: &minipi_api::events::Subscription<BackendEvent>| {
        let SubscriptionPoll::Event(event) = reader.try_poll().unwrap() else {
            panic!("publication")
        };
        let BackendEvent::SessionChanged(snapshot) = event.value else {
            panic!("session")
        };
        snapshot
    };
    let published_a = event_snapshot(&a.subscription);
    let published_b = event_snapshot(&b.subscription);
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert!(Arc::ptr_eq(&published_a, &published_b));
    assert!(Arc::ptr_eq(&published_a, &fresh.snapshot.sessions[0]));
    assert!(!Arc::ptr_eq(&published_a, &a.snapshot.sessions[0]));
}

#[test]
fn retained_bootstrap_after_publication_preserves_atomic_cursor_and_event_order() {
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    let mut h = harness();
    let first = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let key = h.session_key("bootstrap-retained");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let mut last = first.snapshot.cursor;
    while let SubscriptionPoll::Event(event) = first.subscription.try_poll().unwrap() {
        assert!(event.cursor.revision > last.revision);
        last = event.cursor;
    }
    assert!(last.revision > 0);
    drop(first.subscription);
    let resumed = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(resumed.snapshot.cursor, last);
    assert!(
        resumed
            .snapshot
            .sessions
            .iter()
            .any(|session| session.key == key)
    );
    assert!(matches!(
        resumed.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
    let later = h.session_key("bootstrap-later");
    let open_later = h
        .backend
        .command(Command::OpenSession {
            session: later.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open_later.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let mut publications = 0;
    while let SubscriptionPoll::Event(event) = resumed.subscription.try_poll().unwrap() {
        assert_eq!(event.cursor.service, last.service);
        assert_eq!(event.cursor.revision, last.revision + 1);
        last = event.cursor;
        if let BackendEvent::SessionChanged(session) = event.value {
            assert_eq!(session.key, later);
            publications += 1;
        }
    }
    assert!(publications > 0);
    assert_eq!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .cursor,
        last
    );
}

fn image_a_payload(data: &str) -> minipi_domain::session::PromptImage {
    minipi_domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: data.into(),
        display_name: Some("test.png".into()),
    }
}

#[test]
fn image_rpc_refusal_and_unconsumed_exit_restore_without_replay() {
    for refused in [true, false] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "image-returned");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let before = h.command_count("prompt");
        let image = image_a_payload("YWJj");
        let prompt = h
            .backend
            .command(Command::PromptWithImages {
                session: key.clone(),
                text: "held".into(),
                images: vec![image.clone()],
                mode: minipi_api::commands::PromptMode::Steer,
            })
            .unwrap();
        h.worker.inner.run_once();
        h.drain_runtime();
        assert!(matches!(
            prompt.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let request = h.issued("prompt");
        h.reply(
            &key,
            lease.generation,
            &request,
            !refused,
            Some(serde_json::json!({"disposition":"queued"})),
        );
        if !refused {
            h.trace.lock().unwrap().events.push(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: key.session.clone(),
                generation: lease.generation,
                kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(1) },
            });
            h.drain_runtime();
        }
        let drafts = h.worker.state.sessions[&key.session].drafts();
        assert_eq!(drafts.steer, "held");
        assert_eq!(drafts.steer_images, vec![image]);
        assert_eq!(h.command_count("prompt"), before + 1);
    }
}

#[test]
fn image_only_queued_payload_survives_empty_queue_update_and_correlated_clear() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "image-queue-clear");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let image = image_a_payload("YWJj");
    let prompt = h
        .backend
        .command(Command::PromptWithImages {
            session: key.clone(),
            text: String::new(),
            images: vec![image.clone()],
            mode: minipi_api::commands::PromptMode::Steer,
        })
        .unwrap();
    h.worker.inner.run_once();
    h.drain_runtime();
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
    ));
    let request = h.issued("prompt");
    let wire = h
        .trace
        .lock()
        .unwrap()
        .commands
        .iter()
        .find(|(_, id, _)| id == &request)
        .unwrap()
        .2
        .clone();
    assert_eq!(wire["message"], "");
    assert_eq!(
        wire["images"][0],
        serde_json::json!({"type":"image","data":&*image.data,"mimeType":image.mime_type})
    );
    assert_eq!(wire["streamingBehavior"], "steer");
    h.reply(
        &key,
        lease.generation,
        &request,
        true,
        Some(serde_json::json!({"disposition":"queued"})),
    );
    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let request = h.issued("clear_queue");
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"queue_update","steering":[],"followUp":[]}),
        )),
    });
    h.drain_runtime();
    assert!(matches!(clear.try_poll().unwrap(), RequestPoll::Pending));
    h.reply(
        &key,
        lease.generation,
        &request,
        true,
        Some(serde_json::json!({"steering":[""],"followUp":[]})),
    );
    let returned = queue_receipt(&clear).clear.unwrap();
    assert_eq!(returned.steering, vec![String::new()]);
    assert_eq!(returned.steering_images, vec![image]);
    assert!(returned.follow_up_images.is_empty());
}

#[test]
fn consumed_image_only_queue_is_not_restored_from_pi_stale_empty_text() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "image-consumption");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let image = image_a_payload("ZGVm");
    let prompt = h
        .backend
        .command(Command::PromptWithImages {
            session: key.clone(),
            text: String::new(),
            images: vec![image.clone()],
            mode: minipi_api::commands::PromptMode::FollowUp,
        })
        .unwrap();
    h.worker.inner.run_once();
    h.drain_runtime();
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let request = h.issued("prompt");
    h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation, kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"message_start","message":{"role":"user","content":[{"type":"text","text":""}, {"type":"image","data":&*image.data,"mimeType":image.mime_type}]}}))) });
    h.drain_runtime();
    h.reply(
        &key,
        lease.generation,
        &request,
        true,
        Some(serde_json::json!({"disposition":"queued"})),
    );
    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let request = h.issued("clear_queue");
    h.reply(
        &key,
        lease.generation,
        &request,
        true,
        Some(serde_json::json!({"steering":[],"followUp":[""]})),
    );
    assert!(
        queue_receipt(&clear)
            .clear
            .unwrap()
            .follow_up_images
            .is_empty()
    );
}

#[test]
fn image_changes_supersede_same_text_while_opening_delivery_is_held() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "image-intent-change");
    let before = h.command_count("prompt");
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let submit = |image| Command::PromptWithImages {
        session: key.clone(),
        text: "same".into(),
        images: vec![image],
        mode: minipi_api::commands::PromptMode::Prompt,
    };
    let first = h.backend.command(submit(image_a_payload("YWJj"))).unwrap();
    h.worker.inner.run_once();
    let second = h.backend.command(submit(image_a_payload("ZGVm"))).unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(first.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Cancelled)
    );
    assert!(matches!(second.try_poll().unwrap(), RequestPoll::Pending));
    drop(guard);
    h.drain_runtime();
    assert!(matches!(
        second.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let wire = h
        .trace
        .lock()
        .unwrap()
        .commands
        .iter()
        .rev()
        .find(|(_, _, c)| c["type"] == "prompt")
        .unwrap()
        .2
        .clone();
    assert_eq!(wire["images"][0]["data"], "ZGVm");
    assert_eq!(h.command_count("prompt"), before + 1);
}

#[test]
fn production_service_prefix_checks_time_width_zero_and_fixed_boundaries() {
    use std::time::UNIX_EPOCH;
    let fixed = UNIX_EPOCH + Duration::from_nanos(42);
    assert_eq!(super::checked_service_prefix(fixed, 7).unwrap(), 42 ^ 7);
    assert_eq!(super::checked_service_prefix(fixed, 7).unwrap(), 42 ^ 7);
    let cases = [
        (
            UNIX_EPOCH - Duration::from_nanos(1),
            7,
            "service epoch clock precedes UNIX epoch",
        ),
        (
            UNIX_EPOCH + Duration::from_nanos(u64::MAX) + Duration::from_nanos(1),
            7,
            "service epoch clock prefix exceeds u64",
        ),
        (
            UNIX_EPOCH + Duration::from_nanos(7),
            7,
            "service epoch clock/process prefix is zero",
        ),
    ];
    for (time, pid, detail) in cases {
        let error = super::checked_service_prefix(time, pid).unwrap_err();
        assert_eq!(error.code, ErrorCode::Closed);
        assert_eq!(error.detail, detail);
    }
    assert_eq!(
        super::checked_service_prefix(UNIX_EPOCH + Duration::from_nanos(u64::MAX), 0).unwrap(),
        u64::MAX
    );
    assert_eq!(super::checked_service_prefix(UNIX_EPOCH, 7).unwrap(), 7);
}

#[test]
fn production_service_prefix_failure_is_cached_without_spending_or_resetting_sequence() {
    use std::{
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
        },
        time::UNIX_EPOCH,
    };
    let backend = BackendId::parse("checked-prefix-cache").unwrap();
    let counter = AtomicU64::new(19);
    let cache = OnceLock::new();
    let first = super::allocate_service_epoch(
        &counter,
        &cache,
        || UNIX_EPOCH - Duration::from_nanos(1),
        7,
        backend.clone(),
    )
    .unwrap_err();
    let second = super::allocate_service_epoch(
        &counter,
        &cache,
        || panic!("cached failure must not reinitialize time"),
        7,
        backend.clone(),
    )
    .unwrap_err();
    assert_eq!(first.code, ErrorCode::Closed);
    assert_eq!(second.code, first.code);
    assert_eq!(second.detail, first.detail);
    assert_eq!(counter.load(Ordering::SeqCst), 19);
    let success_cache = OnceLock::new();
    let allocated = super::allocate_service_epoch(
        &counter,
        &success_cache,
        || UNIX_EPOCH + Duration::from_nanos(42),
        7,
        backend.clone(),
    )
    .unwrap();
    let next = super::allocate_service_epoch(
        &counter,
        &success_cache,
        || panic!("successful prefix must stay fixed"),
        99,
        backend,
    )
    .unwrap();
    assert_eq!(allocated.epoch, (u128::from(42_u64 ^ 7) << 64) | 20);
    assert_eq!(next.epoch, (u128::from(42_u64 ^ 7) << 64) | 21);
    assert_eq!(counter.load(Ordering::SeqCst), 21);
}

#[test]
fn host_retirement_waits_for_invalidated_removed_opening_producers_and_original_queues() {
    let mut h = harness();
    let key = h.session_key("retired-opening");
    h.saved_fixture(&key.session.0);
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.worker.pump();
    // The saved read and automatic catalog are now genuinely scheduled.
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert!(!held.is_empty());
    let preparation = exact_preparation(&mut h);
    exact_approve(&mut h, &preparation);
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(!h.worker.state.sessions.contains_key(&key.session));
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    h.worker.pump();
    assert!(
        !h.worker.inner.finish_retirement().unwrap(),
        "invalidated producers still own work after resource removal"
    );
    assert!(!h.worker.inner.finish_retirement().unwrap());
    for job in held {
        job();
    }
    h.run_jobs();
    h.worker.pump();
    assert!(h.worker.inner.finish_retirement().unwrap());
    assert!(
        h.backend
            .command(Command::OpenSession { session: key })
            .is_err()
    );
    assert!(open.try_poll().is_ok());
    let query = h
        .backend
        .query(Query::RequestOutcome {
            request: commit.id().clone(),
        })
        .unwrap();
    assert!(query.id().sequence > commit.id().sequence);
    assert!(matches!(
        query.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        )))
    ));
}

#[test]
fn host_retirement_fence_waits_for_real_held_poll_and_never_reschedules_it() {
    let mut h = harness();
    h.worker.pump();
    assert!(!h.jobs.lock().unwrap().is_empty());
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(!h.worker.state.runtime.retirement_ready().unwrap());
    assert!(!h.worker.inner.finish_retirement().unwrap());
    h.run_jobs();
    h.worker.pump();
    assert!(h.worker.state.runtime.retirement_ready().unwrap());
    assert!(h.worker.inner.finish_retirement().unwrap());
    h.worker.pump();
    assert!(h.jobs.lock().unwrap().is_empty());
}

#[test]
fn host_shared_epoch_allocation_is_checked_unique_with_a_frozen_zero_prefix() {
    let counter = std::sync::atomic::AtomicU64::new(0);
    let backend = BackendId::parse("checked-epochs").unwrap();
    let first = super::retirement::allocate_epoch(&counter, 0, backend.clone()).unwrap();
    let second = super::retirement::allocate_epoch(&counter, 0, backend.clone()).unwrap();
    assert_eq!(first.epoch, 1);
    assert_eq!(second.epoch, 2);
    counter.store(u64::MAX, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        super::retirement::allocate_epoch(&counter, 0, backend.clone())
            .unwrap_err()
            .code,
        ErrorCode::Closed
    );
    assert_eq!(counter.load(std::sync::atomic::Ordering::SeqCst), u64::MAX);
    assert!(super::retirement::allocate_epoch(&counter, 0, backend).is_err());
}

#[test]
fn host_retirement_keeps_a_panicked_catalog_producer_missing_result_after_invalidation() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| panic!("owned catalog producer panic"));
    let key = h.session_key("panic-catalog");
    let open = h
        .backend
        .command(Command::OpenSession { session: key })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.worker.inner.pump();
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.run_jobs()));
    assert!(panic.is_err());
    let preparation = exact_preparation(&mut h);
    exact_approve(&mut h, &preparation);
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    h.run_jobs();
    h.worker.pump();
    assert_eq!(
        h.worker.state.opening.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert!(open.try_poll().is_ok());
}

#[test]
fn host_retirement_waits_for_late_physical_stop_after_retained_deadline_failure() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "retirement-late-stop");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let issued = h.issued("prompt");
    h.reply(&key, lease.generation, &issued, true, None);
    let release = h
        .backend
        .command(Command::ReleaseSession { lease })
        .unwrap();
    h.worker.run_once();
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    h.worker
        .inner
        .advance_releases(std::time::Instant::now() + crate::sessions::service::STOP_TIMEOUT);
    assert!(matches!(
        release.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(!h.worker.state.runtime.retirement_ready().unwrap());
    for job in held {
        job();
    }
    h.run_jobs();
    h.worker.pump();
    assert!(matches!(
        release.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    assert!(h.worker.state.runtime.retirement_ready().unwrap());
    assert!(h.worker.inner.finish_retirement().unwrap());
}

#[test]
fn host_retirement_unowned_zero_results_cannot_discharge_real_pending_producers() {
    let mut h = harness();
    assert!(h.worker.state.runtime.request_poll());
    let pending_jobs = h.jobs.lock().unwrap().len();
    h.worker.state.runtime.test_unowned_poll().unwrap();
    h.worker.inner.begin_retirement();
    assert_eq!(h.worker.state.runtime.receive_poll_batch(), None);
    assert!(!h.worker.state.runtime.retirement_ready().unwrap());
    assert!(!h.worker.state.runtime.request_poll());
    assert_eq!(h.jobs.lock().unwrap().len(), pending_jobs);
    h.run_jobs();
    h.worker.pump();
    assert!(h.worker.state.runtime.retirement_ready().unwrap());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());

    let mut h = harness();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let discovery = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let pending_jobs = h.jobs.lock().unwrap().len();
    assert!(pending_jobs > 0);
    h.worker
        .state
        .opening
        .test_unowned_result(h.workspace.clone())
        .unwrap();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    h.worker.pump();
    assert!(!h.worker.state.opening.retirement_ready().unwrap());
    assert!(matches!(
        discovery.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    assert_eq!(h.jobs.lock().unwrap().len(), pending_jobs);
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    h.run_jobs();
    h.worker.pump();
    assert!(matches!(
        discovery.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Sessions(_)))
    ));
    assert!(h.worker.state.opening.retirement_ready().unwrap());
    assert!(h.worker.inner.finish_retirement().unwrap());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn host_retirement_producer_exhaustion_refuses_actual_launch_without_wrap_or_jobs() {
    let mut h = harness();
    h.worker.state.runtime.test_producer_sequence(u64::MAX);
    assert!(!h.worker.state.runtime.request_poll());
    assert!(h.jobs.lock().unwrap().is_empty());
    assert_eq!(
        h.worker.state.runtime.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert!(!h.worker.state.runtime.request_poll());
    assert!(h.jobs.lock().unwrap().is_empty());
    let mut h = harness();
    h.worker.state.opening.test_producer_sequence(u64::MAX);
    for _ in 0..2 {
        let request = h
            .backend
            .query(Query::DiscoverSessions {
                workspace: h.workspace.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Closed)
        );
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(
            h.worker.state.opening.retirement_ready().unwrap_err().code,
            ErrorCode::WorkerFailed
        );
    }
    let mut h = harness();
    h.worker.state.runtime.test_producer_sequence(u64::MAX);
    let key = h.session_key("exhausted-start");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.worker.inner.pump();
    h.run_jobs();
    h.worker.inner.pump();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionOpened(_)))
    ));
    let rename = h
        .backend
        .command(Command::RenameSession {
            session: key.clone(),
            name: "intent".into(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        rename.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    assert!(!h.worker.state.runtime.is_starting(&key.session));
    assert!(h.jobs.lock().unwrap().is_empty());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert_eq!(
        h.worker.state.runtime.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
}

#[test]
fn host_retirement_drains_a_real_wake_after_the_last_held_poll_without_periodic_rescheduling() {
    let mut h = harness();
    h.worker.state.runtime.set_worker_wake(Arc::new(|| {}));
    assert!(h.worker.state.runtime.request_poll());
    h.run_jobs();
    let wake = h
        .worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .event_ready_wake
        .clone()
        .unwrap();
    wake();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert_eq!(h.worker.state.runtime.receive_poll_batch(), Some(true));
    assert!(!h.worker.state.runtime.retirement_ready().unwrap());
    assert!(h.worker.state.runtime.request_poll());
    assert!(!h.worker.inner.finish_retirement().unwrap());
    h.run_jobs();
    assert_eq!(h.worker.state.runtime.receive_poll_batch(), Some(false));
    assert!(h.worker.state.runtime.retirement_ready().unwrap());
    assert!(!h.worker.state.runtime.request_poll());
    assert!(h.worker.inner.finish_retirement().unwrap());
    assert!(h.jobs.lock().unwrap().is_empty());
}

#[test]
fn host_retirement_waits_for_held_runtime_work_before_surfacing_opening_producer_failure() {
    let mut h = harness();
    assert!(h.worker.state.runtime.request_poll());
    let held_poll = h.jobs.lock().unwrap().pop_front().unwrap();
    h.worker.state.offline_reader = Arc::new(|_| panic!("mixed owner catalog panic"));
    let open = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("mixed-producer-fault"),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.worker.inner.pump();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.run_jobs())).is_err());
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(
        !h.worker
            .state
            .opening
            .retirement_producers_running()
            .unwrap()
    );
    assert!(
        h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert_eq!(
        h.worker.state.opening.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert!(!h.worker.inner.finish_retirement().unwrap());
    assert!(!h.worker.inner.finish_retirement().unwrap());
    let original = format!("{:?}", open.try_poll().unwrap());
    held_poll();
    h.worker.inner.pump();
    assert!(
        !h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(format!("{:?}", open.try_poll().unwrap()), original);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);

    let mut h = harness();
    assert!(h.worker.state.runtime.request_poll());
    drop(h.jobs.lock().unwrap().pop_front().unwrap());
    let query = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(
        h.worker
            .state
            .opening
            .retirement_producers_running()
            .unwrap()
    );
    assert!(
        !h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert!(!h.worker.inner.finish_retirement().unwrap());
    h.run_jobs();
    h.worker.inner.pump();
    assert!(matches!(
        query.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Sessions(_)))
    ));
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
}

#[test]
fn host_retirement_requires_real_receive_claim_after_healthy_physical_submission_for_both_owners() {
    let mut h = harness();
    assert!(h.worker.state.runtime.request_poll());
    h.run_jobs();
    h.worker.inner.begin_retirement();
    assert!(
        !h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert!(!h.worker.state.runtime.retirement_ready().unwrap());
    assert_eq!(h.worker.state.runtime.receive_poll_batch(), Some(false));
    assert!(h.worker.state.runtime.retirement_ready().unwrap());
    let mut h = harness();
    let query = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(
        !h.worker
            .state
            .opening
            .retirement_producers_running()
            .unwrap()
    );
    assert!(!h.worker.state.opening.retirement_ready().unwrap());
    assert!(matches!(query.try_poll().unwrap(), RequestPoll::Pending));
    h.worker.inner.pump();
    assert!(matches!(
        query.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Sessions(_)))
    ));
    assert!(h.worker.state.opening.retirement_ready().unwrap());
    assert!(h.worker.inner.finish_retirement().unwrap());
}

#[test]
fn host_retirement_keeps_missing_runtime_submission_and_post_submission_wake_panic_as_faults() {
    let mut h = harness();
    assert!(h.worker.state.runtime.request_poll());
    let owned_unexecuted_job = h.jobs.lock().unwrap().pop_front().unwrap();
    drop(owned_unexecuted_job);
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(
        !h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert_eq!(
        h.worker.state.runtime.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );

    let mut h = harness();
    h.worker
        .state
        .runtime
        .set_worker_wake(Arc::new(|| panic!("owned wake after submission")));
    assert!(h.worker.state.runtime.request_poll());
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.run_jobs())).is_err());
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    assert!(
        !h.worker
            .state
            .runtime
            .retirement_producers_running()
            .unwrap()
    );
    assert_eq!(h.worker.state.runtime.receive_poll_batch(), Some(false));
    assert_eq!(
        h.worker.state.runtime.retirement_ready().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(
        h.worker.inner.finish_retirement().unwrap_err().code,
        ErrorCode::WorkerFailed
    );
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
}

fn queue_receipt(
    handle: &minipi_api::RequestHandle<minipi_api::CommandResult>,
) -> minipi_api::QueueControlReceipt {
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::QueueControlled(receipt))) =
        handle.try_poll().unwrap()
    else {
        panic!("terminal queue receipt");
    };
    receipt
}

fn queue_text() -> serde_json::Value {
    serde_json::json!({"steering":["", "  \t\n", 42, "後で 🦀", null, "end"],"followUp":[false,"é\n",{},""]})
}

#[test]
fn queue_control_terminal_retention_evicts_backend_completion_ownership_without_replaying() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-terminal-capacity");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let first = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let issued = h.issued("clear_queue");
    h.reply(&key, lease.generation, &issued, true, Some(queue_text()));
    let original = queue_receipt(&first);
    for _ in 0..super::OUTCOME_CAPACITY {
        let next = h
            .backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let issued = h.issued("clear_queue");
        h.reply(&key, lease.generation, &issued, true, None);
        assert!(queue_receipt(&next).clear.is_ok());
    }
    assert!(
        !h.backend
            .inner
            .command_completions
            .lock()
            .unwrap()
            .contains_key(first.id()),
        "expired queue text must no longer be owned by the backend completion registry"
    );
    assert!(matches!(
        prompt_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Expired
    ));
    assert_eq!(
        queue_receipt(&first),
        original,
        "a surviving client observer retains its own result"
    );
    assert_eq!(h.command_count("clear_queue"), super::OUTCOME_CAPACITY + 1);
    assert_eq!(h.command_count("abort"), 0);
}

#[test]
fn queue_control_matching_clear_text_survives_replacement_between_routing_and_abort_preflight() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-ack-preflight");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let stop = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let issued = h.issued("clear_queue");
    let event = RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"response","id":issued,"command":"clear_queue","success":true,"data":queue_text()}),
        )),
    };
    let crate::sessions::service::RoutedExecutionEvent::Delivered(event) =
        h.worker.state.runtime.route_event(event.into())
    else {
        panic!("exact service routing");
    };
    let crate::sessions::resource::RoutedEvent::RpcResponse(response) = h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .route_runtime_event(*event)
    else {
        panic!("exact resource routing");
    };
    // A runtime worker can change actual ownership after routing but before abort.
    let runtime = h.worker.state.runtime.test_runtime();
    let replacement = runtime
        .lock()
        .unwrap()
        .start(minipi_agent_protocol::AgentLaunchRequest {
            session: key.session.clone(),
            workspace: h.project_root.to_path_buf(),
            storage_root: Some(h.worker.state.runtime.session_root().to_path_buf()),
            resume: None,
            selection: RecordedSelection::default(),
        })
        .unwrap()
        .generation;
    assert_ne!(replacement, lease.generation);
    h.worker
        .inner
        .project_session_response(&key.session, lease.generation, *response);
    let receipt = queue_receipt(&stop);
    assert_eq!(
        receipt.clear.unwrap().steering,
        vec!["", "  \t\n", "後で 🦀", "end"]
    );
    assert_eq!(
        receipt.abort.unwrap().unwrap_err().code,
        ErrorCode::StaleGeneration
    );
    assert_eq!(h.command_count("abort"), 0);
    assert_eq!(
        runtime.lock().unwrap().running.get(&key.session),
        Some(&replacement)
    );
}

#[test]
fn queue_control_preexecution_cancel_foreign_lease_and_inverse_mixed_operation_have_no_effect() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-admission");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let cancelled = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    assert_eq!(
        h.backend.cancel(cancelled.id()).unwrap(),
        Cancellation::CancelledBeforeExecution
    );
    h.worker.inner.run_once();
    assert!(
        matches!(cancelled.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Cancelled)
    );
    let mut foreign = lease.clone();
    foreign.service = super::allocate_service_id(lease.service.backend.clone());
    let refused = h
        .backend
        .command(Command::StopWork { lease: foreign })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleService)
    );
    assert_eq!(h.command_count("clear_queue"), 0);
    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    let duplicate = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    let mixed = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(mixed.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    let issued = h.issued("clear_queue");
    h.reply(&key, lease.generation, &issued, true, Some(queue_text()));
    let first = queue_receipt(&clear);
    let second = queue_receipt(&duplicate);
    assert_eq!(second.operation, *clear.id());
    assert_eq!(second.request, *duplicate.id());
    assert_eq!(second.clear, first.clear);
    assert_eq!(second.abort, None);
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(h.command_count("abort"), 0);
}

#[test]
fn queue_control_interleaved_command_query_admissions_have_distinct_original_ids() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-identities");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let command = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    let query = h
        .backend
        .query(Query::RequestOutcome {
            request: command.id().clone(),
        })
        .unwrap();
    let duplicate = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    let query_two = h.backend.query(Query::Registry).unwrap();
    assert_ne!(command.id(), query.id());
    assert_ne!(command.id(), query_two.id());
    assert_ne!(duplicate.id(), query.id());
    assert_ne!(duplicate.id(), query_two.id());
    assert!(command.id().sequence < query.id().sequence);
    assert!(query.id().sequence < duplicate.id().sequence);
    assert!(duplicate.id().sequence < query_two.id().sequence);
    h.worker.inner.run_once();
    assert!(matches!(
        query.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(
            minipi_api::requests::RetainedOutcome::Pending(_)
        )))
    ));
    let clear = h.issued("clear_queue");
    h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
    let expected = queue_receipt(&command);
    for _ in 0..4 {
        let minipi_api::requests::RetainedOutcome::Command(Ok(value)) =
            prompt_outcome(&mut h, command.id())
        else {
            panic!("original command survives query IDs");
        };
        let minipi_api::CommandResult::QueueControlled(receipt) = *value else {
            panic!("queue result");
        };
        assert_eq!(receipt, expected);
    }
    assert_eq!(queue_receipt(&duplicate).operation, *command.id());
}

#[test]
fn queue_control_tolerant_clear_payloads_are_terminal_typed_lists() {
    for data in [
        None,
        Some(serde_json::Value::Null),
        Some(serde_json::json!(false)),
        Some(serde_json::json!([])),
        Some(serde_json::json!({"steering":42,"followUp":null})),
        Some(queue_text()),
    ] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "tolerant-queue");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let clear = h
            .backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let issued = h.issued("clear_queue");
        h.reply(&key, lease.generation, &issued, true, data.clone());
        let receipt = queue_receipt(&clear);
        assert_eq!(receipt.abort, None);
        let text = receipt.clear.unwrap();
        if data == Some(queue_text()) {
            assert_eq!(text.steering, vec!["", "  \t\n", "後で 🦀", "end"]);
            assert_eq!(text.follow_up, vec!["é\n", ""]);
        } else {
            assert_eq!(text, minipi_api::QueuedText::default());
        }
        assert_eq!(h.command_count("abort"), 0);
    }
}

#[test]
fn queue_control_exit_poison_and_close_end_owned_phases_without_replay() {
    for failure in ["exit", "poison", "close"] {
        for acknowledged_clear in [false, true] {
            let mut h = harness();
            let key = open_and_attach(&mut h, "queue-lifecycle-failure");
            let lease = h.worker.state.runtime.lease(&key.session).unwrap();
            let stop = h
                .backend
                .command(Command::StopWork {
                    lease: lease.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            let clear = h.issued("clear_queue");
            if acknowledged_clear {
                h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
            }
            let runtime = h.worker.state.runtime.test_runtime();
            match failure {
                "exit" => {
                    h.trace.lock().unwrap().events.push(RuntimeEvent {
                        observation: minipi_agent_protocol::AgentObservation::synthetic(),
                        session_id: key.session.clone(),
                        generation: lease.generation,
                        kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(1) },
                    });
                    h.drain_runtime();
                }
                "close" => {
                    h.worker
                        .state
                        .runtime
                        .close_session(&key.session, Some(lease.generation));
                    h.worker
                        .inner
                        .advance_queue_controls(std::time::Instant::now());
                }
                _ => {
                    let cloned = Arc::clone(&runtime);
                    assert!(
                        std::thread::spawn(move || {
                            let _guard = cloned.lock().unwrap();
                            panic!("fixture queue poison");
                        })
                        .join()
                        .is_err()
                    );
                    h.worker
                        .inner
                        .advance_queue_controls(std::time::Instant::now());
                }
            }
            let receipt = queue_receipt(&stop);
            let expected = match failure {
                "exit" => ErrorCode::StaleGeneration,
                "close" => ErrorCode::Stopping,
                _ => ErrorCode::WorkerFailed,
            };
            if acknowledged_clear {
                assert!(receipt.clear.is_ok());
                assert_eq!(
                    receipt.abort.as_ref().unwrap().as_ref().unwrap_err().code,
                    expected
                );
            } else {
                assert_eq!(receipt.clear.as_ref().unwrap_err().code, expected);
                assert_eq!(receipt.abort, None);
            }
            assert_eq!(h.command_count("abort"), usize::from(acknowledged_clear));
            assert_eq!(queue_receipt(&stop), receipt);
        }
    }
}

#[test]
fn queue_control_matching_clear_success_or_rejection_precedes_one_acknowledged_abort() {
    for success in [true, false] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "ordered-stop");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let stop = h
            .backend
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let clear = h.issued("clear_queue");
        assert_eq!(h.command_count("abort"), 0);
        h.reply(&key, lease.generation, &clear, success, Some(queue_text()));
        assert_eq!(h.command_count("abort"), 1);
        assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
        h.reply(
            &key,
            lease.generation,
            &clear,
            true,
            Some(serde_json::json!({"steering":["duplicate"]})),
        );
        assert_eq!(h.command_count("abort"), 1);
        let abort = h.issued("abort");
        h.reply(&key, lease.generation, &abort, true, None);
        let receipt = queue_receipt(&stop);
        assert_eq!(receipt.lease, lease);
        assert_eq!(receipt.operation, *stop.id());
        assert_eq!(receipt.request, *stop.id());
        assert_eq!(receipt.kind, minipi_api::QueueControlKind::StopWork);
        assert_eq!(receipt.abort, Some(Ok(())));
        if success {
            assert_eq!(
                receipt.clear.unwrap(),
                minipi_api::QueuedText {
                    steering: vec!["".into(), "  \t\n".into(), "後で 🦀".into(), "end".into()],
                    follow_up: vec!["é\n".into(), "".into()],
                    ..Default::default()
                }
            );
        } else {
            assert_eq!(receipt.clear.unwrap_err().code, ErrorCode::Rejected);
        }
        let frozen = queue_receipt(&stop);
        h.reply(&key, lease.generation, &abort, false, None);
        assert_eq!(queue_receipt(&stop), frozen);
        assert_eq!(h.command_count("abort"), 1);
        assert_eq!(h.worker.attached_generation(&key), Some(lease.generation));
    }
}

#[test]
fn queue_control_phase_delivery_and_acknowledgement_errors_preserve_clear_text() {
    for delivery_failure in [true, false] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "failed-abort");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let stop = h
            .backend
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let clear = h.issued("clear_queue");
        if delivery_failure {
            h.worker
                .state
                .runtime
                .test_runtime()
                .lock()
                .unwrap()
                .send_error = Some(RuntimeCommandError::Backpressure {
                session_id: key.session.clone(),
                capacity: 1,
            });
        }
        h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
        if !delivery_failure {
            assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
            let abort = h.issued("abort");
            h.reply(&key, lease.generation, &abort, false, None);
        }
        let receipt = queue_receipt(&stop);
        assert_eq!(
            receipt.clear.as_ref().unwrap().steering,
            vec!["", "  \t\n", "後で 🦀", "end"]
        );
        assert_eq!(
            receipt.abort.unwrap().unwrap_err().code,
            if delivery_failure {
                ErrorCode::Backpressure
            } else {
                ErrorCode::Rejected
            }
        );
        assert_eq!(h.command_count("abort"), usize::from(!delivery_failure));
        assert_eq!(h.worker.attached_generation(&key), Some(lease.generation));
        assert!(
            matches!(prompt_outcome(&mut h, stop.id()), minipi_api::requests::RetainedOutcome::Command(Ok(value)) if matches!(*value, minipi_api::CommandResult::QueueControlled(_)))
        );
    }
}

#[test]
fn queue_control_clear_delivery_refusal_has_no_accepted_effect_or_compound_success() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "clear-refusal");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    h.worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .send_error = Some(RuntimeCommandError::Disconnected {
        session_id: key.session.clone(),
    });
    let clear = h.backend.command(Command::ClearQueue { lease }).unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(clear.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::NotRunning)
    );
    assert_eq!(h.command_count("clear_queue"), 0);
    assert_eq!(h.command_count("abort"), 0);
    assert!(h.worker.state.queue_controls.is_empty());
}

#[test]
fn queue_control_clear_rejection_is_retained_without_abort() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "rejected-clear");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let issued = h.issued("clear_queue");
    h.reply(&key, lease.generation, &issued, false, None);
    let receipt = queue_receipt(&clear);
    assert_eq!(receipt.clear.unwrap_err().code, ErrorCode::Rejected);
    assert_eq!(receipt.abort, None);
    assert_eq!(receipt.kind, minipi_api::QueueControlKind::ClearQueue);
    assert_eq!(h.command_count("abort"), 0);
}

#[test]
fn queue_control_foreign_unknown_wrong_kind_and_stale_generation_cannot_authorize_abort() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "correlated-stop");
    let other = open_and_attach(&mut h, "foreign-stop");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let foreign_generation = h.worker.attached_generation(&other).unwrap();
    let stop = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let clear = h.issued("clear_queue");
    h.reply(
        &key,
        lease.generation,
        "unknown-request",
        true,
        Some(queue_text()),
    );
    h.reply(&other, foreign_generation, &clear, true, Some(queue_text()));
    h.reply(&key, foreign_generation, &clear, true, Some(queue_text()));
    h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation, kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"response","id":clear,"command":"abort","success":true,"data":queue_text()}))) });
    h.drain_runtime();
    assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("abort"), 0);
    h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
    assert_eq!(h.command_count("abort"), 1);
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, true, None);
    assert!(queue_receipt(&stop).clear.is_ok());
}

#[test]
fn queue_control_actual_replacement_is_untouched_and_late_clear_cannot_abort() {
    for attach in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "replaced-queue");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let stop = h
            .backend
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let clear = h.issued("clear_queue");
        let runtime = h.worker.state.runtime.test_runtime();
        let replacement = runtime
            .lock()
            .unwrap()
            .start(minipi_agent_protocol::AgentLaunchRequest {
                session: key.session.clone(),
                workspace: h.project_root.to_path_buf(),
                storage_root: Some(h.worker.state.runtime.session_root().to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation;
        assert_ne!(replacement, lease.generation);
        if attach {
            h.worker
                .state
                .runtime
                .attach_started_runtime(&key.session, replacement)
                .unwrap();
        }
        h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
        let frozen = queue_receipt(&stop);
        assert_eq!(
            frozen.clear.as_ref().unwrap_err().code,
            ErrorCode::StaleGeneration
        );
        assert_eq!(frozen.abort, None);
        h.reply(&key, replacement, &clear, true, Some(queue_text()));
        assert_eq!(queue_receipt(&stop), frozen);
        assert_eq!(
            runtime.lock().unwrap().running.get(&key.session),
            Some(&replacement)
        );
        assert_eq!(h.command_count("abort"), 0);
        assert_eq!(runtime.lock().unwrap().stop_calls.len(), 0);
    }
}

#[test]
fn queue_control_one_deadline_survives_duplicates_silence_and_late_replies_in_both_phases() {
    for acknowledged_clear in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "queue-deadline");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let stop = h
            .backend
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let deadline = h.worker.state.queue_controls[&key.session].deadline;
        let duplicate = h
            .backend
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert_eq!(
            h.worker.state.queue_controls[&key.session].deadline,
            deadline
        );
        let clear = h.issued("clear_queue");
        if acknowledged_clear {
            h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
        }
        assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
        h.worker
            .inner
            .advance_queue_controls(deadline + Duration::from_millis(1));
        let frozen = queue_receipt(&stop);
        if acknowledged_clear {
            assert!(frozen.clear.is_ok());
            assert_eq!(
                frozen.abort.as_ref().unwrap().as_ref().unwrap_err().code,
                ErrorCode::DeadlineExceeded
            );
            let abort = h.issued("abort");
            h.reply(&key, lease.generation, &abort, true, None);
        } else {
            assert_eq!(
                frozen.clear.as_ref().unwrap_err().code,
                ErrorCode::DeadlineExceeded
            );
            assert_eq!(frozen.abort, None);
        }
        h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
        assert_eq!(queue_receipt(&stop), frozen);
        let duplicate_receipt = queue_receipt(&duplicate);
        assert_eq!(duplicate_receipt.operation, frozen.operation);
        assert_eq!(duplicate_receipt.request, *duplicate.id());
        assert_eq!(duplicate_receipt.clear, frozen.clear);
        assert_eq!(duplicate_receipt.abort, frozen.abort);
        assert_eq!(h.command_count("clear_queue"), 1);
        assert_eq!(h.command_count("abort"), usize::from(acknowledged_clear));
        assert_eq!(h.worker.attached_generation(&key), Some(lease.generation));
    }
}

#[test]
fn queue_control_observer_drop_cancel_coalescing_and_repeated_queries_keep_original_identity() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-observers");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let first = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    let operation = first.id().clone();
    h.worker.inner.run_once();
    assert_eq!(h.backend.cancel(&operation).unwrap(), Cancellation::TooLate);
    drop(first);
    let observer = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    let mixed = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(mixed.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(matches!(
        prompt_outcome(&mut h, &operation),
        minipi_api::requests::RetainedOutcome::Pending(_)
    ));
    let clear = h.issued("clear_queue");
    h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, true, None);
    let receipt = queue_receipt(&observer);
    assert_eq!(receipt.operation, operation);
    assert_eq!(receipt.request, *observer.id());
    assert_ne!(receipt.operation, receipt.request);
    for _ in 0..3 {
        let minipi_api::requests::RetainedOutcome::Command(Ok(value)) =
            prompt_outcome(&mut h, &operation)
        else {
            panic!("original retained outcome");
        };
        let minipi_api::CommandResult::QueueControlled(original) = *value else {
            panic!("typed original outcome");
        };
        assert_eq!(original.request, operation);
        assert_eq!(original.operation, operation);
        assert_eq!(original.clear, receipt.clear);
        assert_eq!(original.abort, receipt.abort);
    }
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(h.command_count("abort"), 1);
}

#[test]
fn queue_control_blocks_competing_session_mutations_preparations_release_and_idle() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-exclusive");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let stop = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    for command in [
        Command::Prompt {
            session: key.clone(),
            text: "new work".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        },
        Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        },
        Command::RenameSession {
            session: key.clone(),
            name: "new".into(),
        },
        Command::PrepareSessionClose {
            session: key.clone(),
        },
        Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        },
        Command::ReleaseSession {
            lease: lease.clone(),
        },
    ] {
        let refused = h.backend.command(command).unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
    }
    assert!(
        h.worker
            .state
            .runtime
            .tick_idle(std::time::Instant::now(), Duration::ZERO)
            .is_empty()
    );
    assert!(
        h.worker
            .state
            .runtime
            .tick_idle(
                std::time::Instant::now() + Duration::from_secs(60),
                Duration::ZERO
            )
            .is_empty()
    );
    assert!(h.worker.state.prompts.is_empty());
    assert!(h.worker.state.session_closes.is_empty());
    assert!(h.worker.state.workspace_releases.is_empty());
    assert_eq!(h.command_count("abort"), 0);
    assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
    let clear = h.issued("clear_queue");
    h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, true, None);
    let new_prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "explicit later work".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        new_prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
    ));
    assert_eq!(h.command_count("abort"), 1);
}

#[test]
fn queue_control_refuses_preexisting_close_settings_and_unsent_prompt_ownership() {
    for owner in ["close", "settings", "prompt"] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "owned-queue");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        match owner {
            "close" => {
                let prepared = h
                    .backend
                    .command(Command::PrepareSessionClose {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(
                    prepared.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
            }
            "settings" => {
                h.thinking_setter(&key);
            }
            _ => {
                h.worker.state.runtime.hold_prompt(
                    &key.session,
                    "held".into(),
                    false,
                    crate::sessions::resource::ComposerMode::Steer,
                );
            }
        }
        let stop = h.backend.command(Command::StopWork { lease }).unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(stop.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
        assert_eq!(h.command_count("clear_queue"), 0);
        assert_eq!(h.command_count("abort"), 0);
    }
}

#[test]
fn queue_control_observer_capacity_preserves_pending_work_and_bounds_terminal_retention() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "queue-capacity");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let first = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    for _ in 1..super::OUTCOME_CAPACITY {
        let observer = h
            .backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(observer.try_poll().unwrap(), RequestPoll::Pending));
    }
    let refused = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(matches!(
        prompt_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Pending(_)
    ));
    let clear = h.issued("clear_queue");
    h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
    assert!(queue_receipt(&first).clear.is_ok());
    assert!(h.worker.state.queue_controls.is_empty());
    for _ in 0..super::OUTCOME_CAPACITY {
        let query = h.backend.query(Query::Registry).unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            query.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
    assert!(matches!(
        prompt_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Expired
    ));
    assert!(queue_receipt(&first).clear.is_ok());
    assert_eq!(h.command_count("clear_queue"), 1);
}

#[test]
fn queue_control_red_stop_waits_for_clear_before_abort() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "held-queue-stop");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let stop = h.backend.command(Command::StopWork { lease }).unwrap();
    h.worker.inner.run_once();
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(
        h.command_count("abort"),
        0,
        "held clear cannot authorize abort"
    );
    assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
}

#[test]
fn queue_control_red_clear_keeps_original_completion_pending() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "held-queue-clear");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let clear = h.backend.command(Command::ClearQueue { lease }).unwrap();
    h.worker.inner.run_once();
    assert_eq!(h.command_count("clear_queue"), 1);
    assert!(matches!(clear.try_poll().unwrap(), RequestPoll::Pending));
    assert!(matches!(
        prompt_outcome(&mut h, clear.id()),
        minipi_api::requests::RetainedOutcome::Pending(_)
    ));
}

fn exact_preparation(h: &mut Harness) -> minipi_api::commands::ReleasePreparation {
    let request = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        request.try_poll().unwrap()
    else {
        panic!("workspace preparation");
    };
    preparation
}

fn exact_approve(h: &mut Harness, preparation: &minipi_api::commands::ReleasePreparation) {
    let request = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: preparation.leases.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        request.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
}

fn exact_progress(
    h: &mut Harness,
    token: &minipi_api::identity::PreparationToken,
) -> minipi_api::snapshots::ReleaseProgress {
    let request = h
        .backend
        .query(Query::WorkspaceReleaseProgress {
            token: token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseProgress(progress))) =
        request.try_poll().unwrap()
    else {
        panic!("retained release progress");
    };
    progress
}

#[test]
fn exact_release_deadline_failure_survives_silent_worker_late_ack_and_cancel() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "silent-stop");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let release = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(
        h.backend.cancel(release.id()).unwrap(),
        Cancellation::TooLate
    );
    h.worker.inner.advance_releases(
        std::time::Instant::now()
            + crate::sessions::service::STOP_TIMEOUT
            + Duration::from_millis(1),
    );
    assert!(
        matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::DeadlineExceeded)
    );
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::DeadlineExceeded)
    );
    assert!(
        matches!(prompt_outcome(&mut h, release.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::DeadlineExceeded)
    );
    let stops = h
        .worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .stop_calls
        .len();
    assert_eq!(stops, 1);
    h.worker
        .inner
        .advance_releases(std::time::Instant::now() + Duration::from_secs(10));
    h.run_jobs();
    assert_eq!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        stops
    );
    assert_eq!(h.worker.attached_generation(&key), Some(lease.generation));
}

#[test]
fn exact_release_wrong_late_outcome_never_releases_a_real_replacement() {
    for stop_completed in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "replacement-stop");
        let original = h.worker.state.runtime.lease(&key.session).unwrap();
        let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let release = h
            .backend
            .command(Command::ReleaseSession {
                lease: original.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
        if stop_completed {
            h.run_jobs();
        }
        let runtime = h.worker.state.runtime.test_runtime();
        let replacement = runtime
            .lock()
            .unwrap()
            .start(minipi_agent_protocol::AgentLaunchRequest {
                session: key.session.clone(),
                workspace: h.project_root.to_path_buf(),
                storage_root: Some(h.worker.state.runtime.session_root().to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation;
        assert_ne!(replacement, original.generation);
        h.worker
            .state
            .runtime
            .attach_started_runtime(&key.session, replacement)
            .unwrap();
        if !stop_completed {
            h.run_jobs();
        }
        h.worker.inner.pump();
        assert!(
            matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleGeneration)
        );
        assert!(
            matches!(prompt_outcome(&mut h, release.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::StaleGeneration)
        );
        assert_eq!(h.worker.attached_generation(&key), Some(replacement));
        assert_eq!(
            runtime.lock().unwrap().running.get(&key.session),
            Some(&replacement)
        );
        assert_eq!(
            runtime.lock().unwrap().stop_calls.len(),
            usize::from(stop_completed)
        );
        let query = h
            .backend
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(query.try_poll().unwrap(), RequestPoll::Ready(Ok(minipi_api::QueryResult::Session(snapshot))) if snapshot.generation == Some(replacement))
        );
        let mut latest = None;
        while let minipi_api::events::SubscriptionPoll::Event(event) =
            bootstrap.subscription.try_poll().unwrap()
        {
            match event.value {
                minipi_api::events::BackendEvent::SessionReleased(_) => {
                    panic!("replacement falsely released")
                }
                minipi_api::events::BackendEvent::SessionChanged(snapshot) => {
                    latest = snapshot.generation
                }
                _ => {}
            }
        }
        assert_eq!(latest, Some(replacement));
    }
}

#[test]
fn exact_release_worker_errors_are_retained_and_publish_no_success() {
    for fault in 0..6 {
        let mut h = harness();
        let key = open_and_attach(&mut h, "failed-stop");
        let other = open_and_attach(&mut h, "foreign-stop");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let foreign = h.worker.state.runtime.lease(&other.session).unwrap();
        let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let release = h
            .backend
            .command(Command::ReleaseSession {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let runtime = h.worker.state.runtime.test_runtime();
        let expected = match fault {
            0 => {
                runtime.lock().unwrap().stop_outcomes.insert(
                    key.session.clone(),
                    RuntimeStopOutcome::Stopped {
                        session_id: foreign.session.session.clone(),
                        generation: foreign.generation,
                        code: None,
                    },
                );
                ErrorCode::UnknownOutcome
            }
            1 => {
                runtime.lock().unwrap().stop_outcomes.insert(
                    key.session.clone(),
                    RuntimeStopOutcome::Stopped {
                        session_id: key.session.clone(),
                        generation: foreign.generation,
                        code: None,
                    },
                );
                ErrorCode::UnknownOutcome
            }
            2 => {
                runtime.lock().unwrap().stop_outcomes.insert(
                    key.session.clone(),
                    RuntimeStopOutcome::TimedOut {
                        session_id: key.session.clone(),
                        generation: lease.generation,
                    },
                );
                ErrorCode::DeadlineExceeded
            }
            3 => {
                runtime.lock().unwrap().running.remove(&key.session);
                ErrorCode::NotRunning
            }
            4 => {
                runtime.lock().unwrap().stop_outcomes.insert(
                    key.session.clone(),
                    RuntimeStopOutcome::Stopped {
                        session_id: key.session.clone(),
                        generation: lease.generation,
                        code: None,
                    },
                );
                ErrorCode::UnknownOutcome
            }
            _ => {
                let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _guard = runtime.lock().unwrap();
                    panic!("poisoned test runtime");
                }));
                assert!(poisoned.is_err());
                ErrorCode::WorkerFailed
            }
        };
        h.run_jobs();
        h.worker.inner.pump();
        assert!(
            matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        assert!(
            matches!(prompt_outcome(&mut h, release.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == expected && error.resource == Some(Box::new(minipi_api::identity::ResourceKey::Session(key.clone()))))
        );
        let mut diagnosed = false;
        while let minipi_api::events::SubscriptionPoll::Event(event) =
            bootstrap.subscription.try_poll().unwrap()
        {
            match event.value {
                minipi_api::events::BackendEvent::SessionReleased(_) => {
                    panic!("failed stop published Released")
                }
                minipi_api::events::BackendEvent::Diagnostic { resource, error } => {
                    assert_eq!(
                        resource,
                        minipi_api::identity::ResourceKey::Session(key.clone())
                    );
                    assert_eq!(error.code, expected);
                    diagnosed = true;
                }
                _ => {}
            }
        }
        assert!(diagnosed);
        assert_eq!(h.worker.attached_generation(&key), Some(lease.generation));
        assert_eq!(
            h.worker.attached_generation(&other),
            Some(foreign.generation)
        );
        h.worker
            .inner
            .advance_releases(std::time::Instant::now() + Duration::from_secs(10));
        assert!(
            matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
    }
}

#[test]
fn exact_release_natural_exit_after_commit_is_evidence_before_commit_is_stale() {
    for after_commit in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "natural-exit");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let preparation = exact_preparation(&mut h);
        exact_approve(&mut h, &preparation);
        let mut held_stop = None;
        let commit = if after_commit {
            let request = h
                .backend
                .command(Command::CommitWorkspaceRelease {
                    token: preparation.token.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
            held_stop = Some(std::mem::take(&mut *h.jobs.lock().unwrap()));
            Some(request)
        } else {
            None
        };
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: key.session.clone(),
            generation: lease.generation,
            kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(0) },
        });
        h.worker.state.runtime.request_poll();
        h.run_jobs();
        if let Some(jobs) = held_stop {
            for job in jobs {
                job();
            }
        }
        // Stop's NotRunning result and the actual queued exit are claimed in
        // this same production pump. Only the exact exit proves termination.
        h.worker.inner.pump();
        if let Some(commit) = commit {
            assert!(matches!(
                commit.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            let progress = exact_progress(&mut h, &preparation.token);
            assert_eq!(progress.released, vec![lease]);
            assert!(progress.failures.is_empty());
            assert!(!h.worker.state.sessions.contains_key(&key.session));
        } else {
            let commit = h
                .backend
                .command(Command::CommitWorkspaceRelease {
                    token: preparation.token.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(
                commit.try_poll().unwrap(),
                RequestPoll::Ready(Err(_))
            ));
            let progress = exact_progress(&mut h, &preparation.token);
            assert!(progress.released.is_empty());
            assert!(!progress.failures.is_empty());
            let cancel = h
                .backend
                .command(Command::CancelWorkspaceRelease {
                    token: preparation.token,
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(
                cancel.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            assert!(h.worker.state.sessions.contains_key(&key.session));
        }
    }
}

#[test]
fn exact_workspace_partial_teardown_retains_progress_authority_and_observers() {
    let mut h = harness();
    let a = open_and_attach(&mut h, "partial-a");
    let b = open_and_attach(&mut h, "partial-b");
    let dormant = h.session_key("partial-dormant");
    h.worker.open_session(dormant.clone()).unwrap();
    let a_lease = h.worker.state.runtime.lease(&a.session).unwrap();
    let b_lease = h.worker.state.runtime.lease(&b.session).unwrap();
    let preparation = exact_preparation(&mut h);
    exact_approve(&mut h, &preparation);
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let request = commit.id().clone();
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    assert!(!h.worker.state.sessions.contains_key(&dormant.session));
    let progress = exact_progress(&mut h, &preparation.token);
    assert_eq!(progress.pending.len(), 2);
    assert!(progress.released.is_empty());
    assert_eq!(
        h.backend.cancel(commit.id()).unwrap(),
        Cancellation::TooLate
    );
    let duplicate = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    drop(commit);
    h.worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .stop_outcomes
        .insert(
            b.session.clone(),
            RuntimeStopOutcome::TimedOut {
                session_id: b.session.clone(),
                generation: b_lease.generation,
            },
        );
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(duplicate.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::PartialTeardown)
    );
    assert!(
        matches!(prompt_outcome(&mut h, &request), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::PartialTeardown)
    );
    for _ in 0..2 {
        let progress = exact_progress(&mut h, &preparation.token);
        assert!(progress.pending.is_empty());
        assert_eq!(progress.released, vec![a_lease.clone()]);
        assert_eq!(progress.failures.len(), 1);
        assert_eq!(progress.failures[0].code, ErrorCode::DeadlineExceeded);
        assert_eq!(
            progress.failures[0].resource,
            Some(Box::new(minipi_api::identity::ResourceKey::Session(
                b.clone()
            )))
        );
    }
    assert!(!h.worker.state.sessions.contains_key(&a.session));
    assert!(h.worker.state.sessions.contains_key(&b.session));
    assert_eq!(h.worker.attached_generation(&b), Some(b_lease.generation));
    assert_eq!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        2
    );
}

#[test]
fn exact_failed_workspace_authority_survives_real_preparation_pressure() {
    let mut h = harness();
    let live = open_and_attach(&mut h, "pressure-live");
    let dormant = h.session_key("pressure-dormant");
    h.worker.open_session(dormant.clone()).unwrap();
    let lease = h.worker.state.runtime.lease(&live.session).unwrap();
    let preparation = exact_preparation(&mut h);
    exact_approve(&mut h, &preparation);
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    h.worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .stop_outcomes
        .insert(
            live.session.clone(),
            RuntimeStopOutcome::TimedOut {
                session_id: live.session.clone(),
                generation: lease.generation,
            },
        );
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::PartialTeardown)
    );
    assert!(!h.worker.state.sessions.contains_key(&dormant.session));
    for _ in 1..super::OUTCOME_CAPACITY {
        let prepare = h
            .backend
            .command(Command::PrepareSessionClose {
                session: live.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            prepare.try_poll().unwrap(),
            RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { .. }))
        ));
    }
    let overflow = h
        .backend
        .command(Command::PrepareSessionClose {
            session: live.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(overflow.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    let progress = exact_progress(&mut h, &preparation.token);
    assert!(progress.pending.is_empty());
    assert_eq!(progress.failures.len(), 1);
    assert_eq!(progress.failures[0].code, ErrorCode::DeadlineExceeded);
    assert!(h.worker.state.sessions.contains_key(&live.session));
    assert!(h.worker.opening_workspace_prepared(&h.workspace));
}

#[test]
fn exact_close_tokens_reject_dormant_reopen_revision_and_start_changes_without_consumption() {
    for change in 0..3 {
        let mut h = harness();
        let key = h.session_key("close-capture");
        h.worker.open_session(key.clone()).unwrap();
        let prepare = h
            .backend
            .command(Command::PrepareSessionClose {
                session: key.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared {
            token, ..
        })) = prepare.try_poll().unwrap()
        else {
            panic!("close token");
        };
        match change {
            0 => {
                let second = h
                    .backend
                    .command(Command::PrepareSessionClose {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared {
                    token: second,
                    ..
                })) = second.try_poll().unwrap()
                else {
                    panic!("second token");
                };
                let close = h
                    .backend
                    .command(Command::CommitSessionClose { token: second })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(
                    close.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                let open = h
                    .backend
                    .command(Command::OpenSession {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.run_once();
                assert!(matches!(
                    open.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
            }
            1 => {
                h.worker
                    .state
                    .sessions
                    .get_mut(&key.session)
                    .unwrap()
                    .conversation_mut();
            }
            _ => {
                let rename = h
                    .backend
                    .command(Command::RenameSession {
                        session: key.clone(),
                        name: "starts a runtime".into(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(
                    matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Starting)
                );
            }
        }
        let commit = h
            .backend
            .command(Command::CommitSessionClose {
                token: token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if matches!(error.code, ErrorCode::StaleRevision | ErrorCode::StaleGeneration))
        );
        assert!(h.worker.state.session_closes.contains_key(&token.sequence));
        assert!(h.worker.state.sessions.contains_key(&key.session));
        let cancel = h
            .backend
            .command(Command::CancelSessionClose { token })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
}

#[test]
fn exact_workspace_complete_preflight_precedes_every_effect_and_retains_cancel() {
    for revision_change in [false, true] {
        let mut h = harness();
        let live = open_and_attach(&mut h, "preflight-live");
        let dormant = h.session_key("preflight-dormant");
        h.worker.open_session(dormant.clone()).unwrap();
        let preparation = exact_preparation(&mut h);
        exact_approve(&mut h, &preparation);
        if revision_change {
            h.worker
                .state
                .sessions
                .get_mut(&dormant.session)
                .unwrap()
                .conversation_mut();
        } else {
            let close = h
                .backend
                .command(Command::PrepareSessionClose {
                    session: dormant.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared {
                token,
                ..
            })) = close.try_poll().unwrap()
            else {
                panic!("dormant close");
            };
            let close = h
                .backend
                .command(Command::CommitSessionClose { token })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(
                close.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
        }
        for command in [
            Command::ApproveWorkspaceRelease {
                token: preparation.token.clone(),
                leases: preparation.leases.clone(),
            },
            Command::CommitWorkspaceRelease {
                token: preparation.token.clone(),
            },
        ] {
            let request = h.backend.command(command).unwrap();
            h.worker.inner.run_once();
            assert!(
                matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
            );
        }
        let validate = h
            .backend
            .query(Query::ValidateWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(validate.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
        );
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_runtime()
                .lock()
                .unwrap()
                .stop_calls
                .len(),
            0
        );
        assert!(h.worker.attached_generation(&live).is_some());
        assert!(!h.worker.state.workspace_releases[&preparation.token.sequence].committed);
        let progress = exact_progress(&mut h, &preparation.token);
        assert!(progress.released.is_empty());
        assert_eq!(progress.pending.len(), 1);
        assert_eq!(progress.failures.len(), 1);
        let cancel = h
            .backend
            .command(Command::CancelWorkspaceRelease {
                token: preparation.token,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
}

#[test]
fn exact_release_controls_hold_original_completion_until_terminal_ack() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "exact-release-held");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let release = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    eprintln!("held stop result: {:?}", release.try_poll().unwrap());
    assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
    let duplicate = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        duplicate.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    assert!(matches!(
        prompt_outcome(&mut h, release.id()),
        minipi_api::requests::RetainedOutcome::Pending(_)
    ));
    let request = release.id().clone();
    drop(release);
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(duplicate.try_poll().unwrap(), RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease: actual })) if actual == lease)
    );
    assert!(
        matches!(prompt_outcome(&mut h, &request), minipi_api::requests::RetainedOutcome::Command(Ok(value)) if matches!(&*value, minipi_api::CommandResult::Released { lease: actual } if actual == &lease))
    );
    assert_eq!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        1
    );
    assert_eq!(h.worker.attached_generation(&key), None);
}

#[test]
fn exact_attached_close_observers_share_stop_and_preserve_original_request_ids() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "close-observers");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("close preparation");
    };
    let first = h
        .backend
        .command(Command::CommitSessionClose {
            token: token.clone(),
        })
        .unwrap();
    let second = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.inner.run_once();
    for observer in [&first, &second] {
        assert!(matches!(observer.try_poll().unwrap(), RequestPoll::Pending));
        assert!(matches!(
            prompt_outcome(&mut h, observer.id()),
            minipi_api::requests::RetainedOutcome::Pending(_)
        ));
        assert_eq!(
            h.backend.cancel(observer.id()).unwrap(),
            Cancellation::TooLate
        );
    }
    assert_ne!(first.id(), second.id());
    let original = first.id().clone();
    drop(first);
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(second.try_poll().unwrap(), RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease: actual })) if actual == lease)
    );
    for request in [&original, second.id()] {
        assert!(
            matches!(prompt_outcome(&mut h, request), minipi_api::requests::RetainedOutcome::Command(Ok(result)) if matches!(&*result, minipi_api::CommandResult::Released { lease: actual } if actual == &lease))
        );
    }
    assert!(!h.worker.state.sessions.contains_key(&key.session));
    assert_eq!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        1
    );
}

#[test]
fn exact_workspace_success_progress_and_events_wait_for_each_terminal_ack() {
    let mut h = harness();
    let a = open_and_attach(&mut h, "success-a");
    let b = open_and_attach(&mut h, "success-b");
    h.run_jobs();
    let preparation = exact_preparation(&mut h);
    let progress = exact_progress(&mut h, &preparation.token);
    assert_eq!(progress.pending, preparation.leases);
    assert!(progress.released.is_empty());
    exact_approve(&mut h, &preparation);
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    let mut jobs = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert_eq!(jobs.len(), 2);
    jobs.pop_front().unwrap()();
    h.worker.inner.pump();
    let progress = exact_progress(&mut h, &preparation.token);
    assert_eq!(progress.pending.len(), 1);
    assert_eq!(progress.released.len(), 1);
    assert!(progress.failures.is_empty());
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(cancel.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    jobs.pop_front().unwrap()();
    h.worker.inner.pump();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. }))
    ));
    for _ in 0..2 {
        let progress = exact_progress(&mut h, &preparation.token);
        assert!(progress.pending.is_empty());
        assert!(progress.failures.is_empty());
        assert_eq!(progress.released.len(), 2);
        for lease in &preparation.leases {
            assert!(progress.released.contains(lease));
        }
    }
    assert!(!h.worker.state.sessions.contains_key(&a.session));
    assert!(!h.worker.state.sessions.contains_key(&b.session));
    let mut released = Vec::new();
    let mut workspace_events = 0;
    while let minipi_api::events::SubscriptionPoll::Event(event) =
        bootstrap.subscription.try_poll().unwrap()
    {
        match event.value {
            minipi_api::events::BackendEvent::SessionReleased(lease) => released.push(lease),
            minipi_api::events::BackendEvent::WorkspaceReleased(workspace) => {
                assert_eq!(workspace, h.workspace);
                workspace_events += 1;
            }
            _ => {}
        }
    }
    assert_eq!(released.len(), 2);
    assert_eq!(workspace_events, 1);
    for lease in preparation.leases {
        assert!(released.contains(&lease));
    }
    assert!(matches!(
        prompt_outcome(&mut h, commit.id()),
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));
}

#[test]
fn exact_release_controls_workspace_requires_approval_and_closes_dormant() {
    let mut h = harness();
    let key = h.session_key("exact-dormant");
    h.worker.open_session(key.clone()).unwrap();
    let prepare = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        prepare.try_poll().unwrap()
    else {
        panic!("preparation");
    };
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    eprintln!("unapproved commit result: {:?}", commit.try_poll().unwrap());
    assert!(
        matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    assert!(h.worker.state.sessions.contains_key(&key.session));
    let approve = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: preparation.leases,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        approve.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. }))
    ));
    assert!(!h.worker.state.sessions.contains_key(&key.session));
    for _ in 0..2 {
        let progress = h
            .backend
            .query(Query::WorkspaceReleaseProgress {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(progress.try_poll().unwrap(), RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseProgress(progress))) if progress.pending.is_empty() && progress.released.is_empty() && progress.failures.is_empty())
        );
    }
}

#[test]
fn first_prompt_rename_cannot_authorize_held_reads() {
    for history_first in [false, true] {
        for changed in [false, true] {
            let mut h = harness();
            h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
            let key = h.session_key("rename-held");
            let (path, bytes) = h.saved_fixture(&key.session.0);
            h.held_saved_open(&key);
            h.run_held_job(0);
            let mut reads = std::mem::take(&mut *h.jobs.lock().unwrap());
            assert_eq!(reads.len(), 2);
            let first = admit_test_prompt(&mut h, &key, "original");
            let duplicate = admit_test_prompt(&mut h, &key, "original");
            let prompt = if changed {
                let replacement = admit_test_prompt(&mut h, &key, "replacement");
                for old in [&first, &duplicate] {
                    assert!(
                        matches!(old.try_poll().unwrap(), RequestPoll::Ready(Err(error))
                        if error.code == ErrorCode::Cancelled)
                    );
                }
                replacement
            } else {
                duplicate
            };
            let version = h.worker.deferred_prompt_version(&key).unwrap();
            let rename = h
                .backend
                .command(Command::RenameSession {
                    session: key.clone(),
                    name: "incidental rename".into(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(
                matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error))
                if error.code == ErrorCode::Starting)
            );
            // Complete every scheduled start before pump, with both reads held.
            // The failed rename is deliberately never retried.
            h.run_jobs();
            h.worker.inner.pump();
            let starts = h.trace.lock().unwrap().start_calls;
            eprintln!(
                "held-read rename: starts={}, sends={}, prompt={:?}",
                starts,
                h.command_count("prompt"),
                prompt.try_poll().unwrap()
            );
            assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
            assert!(matches!(
                prompt_outcome(&mut h, prompt.id()),
                minipi_api::requests::RetainedOutcome::Pending(_)
            ));
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            assert_eq!(h.command_count("prompt"), 0);
            assert_eq!(h.worker.state.runtime.test_start_retry(&key.session), None);
            reads.remove(if history_first { 0 } else { 1 }).unwrap()();
            h.worker.inner.pump();
            assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            reads.pop_front().unwrap()();
            h.worker.inner.pump();
            h.run_jobs(); // eligible start completion before the next pump
            assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
            h.worker.inner.pump();
            let receipt = delivered_test_prompt(&prompt);
            assert_eq!(receipt.request, *prompt.id());
            assert_eq!(receipt.prompt_version, Some(version));
            assert!(receipt.lease.generation > 0);
            if !changed {
                assert_eq!(delivered_test_prompt(&first).lease, receipt.lease);
            }
            assert!(matches!(
                prompt_outcome(&mut h, prompt.id()),
                minipi_api::requests::RetainedOutcome::Command(Ok(_))
            ));
            h.drain_runtime();
            let trace = h.trace.lock().unwrap();
            assert_eq!(trace.start_calls, 1);
            assert_eq!(trace.starts[0].3, Some(path.clone()));
            assert_eq!(trace.starts[0].4.model.as_ref().unwrap().id, "a");
            assert_eq!(
                trace.starts[0].4.thinking,
                Some(minipi_agent_protocol::ThinkingLevel::High)
            );
            drop(trace);
            assert_eq!(h.command_count("prompt"), 1);
            assert_eq!(h.command_count("set_session_name"), 0);
            assert_eq!(h.command_count("set_model"), 0);
            assert_eq!(h.command_count("set_thinking_level"), 0);
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }
}

#[test]
fn first_prompt_ready_correlated_history_precedes_unlocked_delivery() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "unlocked-history");
    let before = h.command_count("prompt");
    let generation = h.worker.attached_generation(&key).unwrap();
    let request = h
        .worker
        .state
        .runtime
        .send_command(
            &key.session,
            crate::pi::agent::commands::intent_from_command(
                serde_json::json!({"type":"get_entries"}),
            )
            .unwrap(),
        )
        .unwrap();
    let raw = serde_json::json!({"type":"response","id":request,"success":true,"data":{
        "entries":[{"type":"message","id":"advanced","parentId":null,
        "message":{"role":"user","content":"authoritative update"}}],"leafId":"advanced"}});
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.worker.state.runtime.request_poll();
    h.run_jobs(); // completed correlated batch awaiting actual projection
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let prompt = admit_test_prompt(&mut h, &key, "stale source");
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    drop(guard); // the lock is available throughout the projecting pump
    h.worker.inner.pump();
    eprintln!(
        "unlocked history: additional sends={}, prompt={:?}",
        h.command_count("prompt") - before,
        prompt.try_poll().unwrap()
    );
    assert!(
        matches!(prompt.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == ErrorCode::StaleRevision)
    );
    assert!(matches!(prompt_outcome(&mut h, prompt.id()),
        minipi_api::requests::RetainedOutcome::Command(Err(error))
            if error.code == ErrorCode::StaleRevision));
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before);
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("advanced")
    );
}

#[test]
fn first_prompt_failed_reads_cannot_be_authorized_by_a_failed_rename() {
    for history_first in [false, true] {
        for history_failure in [false, true] {
            let mut h = harness();
            h.worker.state.offline_reader = Arc::new(move |_| {
                if history_failure {
                    Ok(local_catalog("a"))
                } else {
                    Err("catalog read refused".into())
                }
            });
            let key = h.session_key("rename-read-failure");
            let (path, bytes) = h.saved_fixture(&key.session.0);
            h.held_saved_open(&key);
            h.run_held_job(0);
            let mut reads = std::mem::take(&mut *h.jobs.lock().unwrap());
            let expected = if history_failure {
                fs::write(&path, b"invalid json\n").unwrap();
                b"invalid json\n".to_vec()
            } else {
                bytes.clone()
            };
            let prompt = admit_test_prompt(&mut h, &key, "must not escape failed reads");
            let rename = h
                .backend
                .command(Command::RenameSession {
                    session: key.clone(),
                    name: "never retry rename".into(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(
                matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error))
                if error.code == ErrorCode::Starting)
            );
            h.run_jobs();
            h.worker.inner.pump();
            assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
            assert!(matches!(
                prompt_outcome(&mut h, prompt.id()),
                minipi_api::requests::RetainedOutcome::Pending(_)
            ));
            reads.remove(if history_first { 0 } else { 1 }).unwrap()();
            h.worker.inner.pump();
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            reads.pop_front().unwrap()();
            h.worker.inner.pump();
            assert!(
                matches!(prompt.try_poll().unwrap(), RequestPoll::Ready(Err(error))
                if error.code == ErrorCode::ReadFailed)
            );
            assert!(matches!(prompt_outcome(&mut h, prompt.id()),
                minipi_api::requests::RetainedOutcome::Command(Err(error))
                    if error.code == ErrorCode::ReadFailed));
            h.drain_runtime();
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            assert_eq!(h.command_count("prompt"), 0);
            assert_eq!(h.command_count("set_session_name"), 0);
            assert_eq!(fs::read(&path).unwrap(), expected);
            fs::write(&path, &bytes).unwrap();
            h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
            let recovery = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent: minipi_api::commands::SettingsIntent::Retry,
                })
                .unwrap();
            h.worker.run_once();
            assert!(matches!(
                recovery.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            let fresh = admit_test_prompt(&mut h, &key, "explicit fresh admission");
            h.settle_start(&key.session);
            delivered_test_prompt(&fresh);
            assert!(
                matches!(prompt.try_poll().unwrap(), RequestPoll::Ready(Err(error))
                if error.code == ErrorCode::ReadFailed)
            );
            assert_eq!(h.command_count("prompt"), 1);
            assert_eq!(h.command_count("set_session_name"), 0);
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }
}

#[test]
fn first_prompt_rejects_an_incidental_pre_read_runtime_instead_of_adopting_it() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
    let key = h.session_key("pre-read-runtime");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    h.held_saved_open(&key);
    h.run_held_job(0);
    let mut reads = std::mem::take(&mut *h.jobs.lock().unwrap());
    let rename = h
        .backend
        .command(Command::RenameSession {
            session: key.clone(),
            name: "start before admission".into(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == ErrorCode::Starting)
    );
    h.run_jobs(); // actual incidental start completes, but has not attached
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    let prompt = admit_test_prompt(&mut h, &key, "not on this pre-read generation");
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    h.worker.inner.pump();
    eprintln!(
        "incidental pre-read runtime: {:?}",
        prompt.try_poll().unwrap()
    );
    assert!(
        matches!(prompt.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == ErrorCode::Rejected)
    );
    assert!(matches!(prompt_outcome(&mut h, prompt.id()),
        minipi_api::requests::RetainedOutcome::Command(Err(error))
            if error.code == ErrorCode::Rejected));
    while let Some(read) = reads.pop_front() {
        read();
    }
    h.drain_runtime();
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 0);
    assert_eq!(h.command_count("set_session_name"), 0);
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn first_prompt_replaces_a_pre_read_rename_retry_with_eligible_selection() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
    let key = h.session_key("rename-retry");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    h.held_saved_open(&key);
    h.run_held_job(0);
    let mut reads = std::mem::take(&mut *h.jobs.lock().unwrap());
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let rename = h
        .backend
        .command(Command::RenameSession {
            session: key.clone(),
            name: "contended before reads".into(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == ErrorCode::Busy)
    );
    assert_eq!(
        h.worker.state.runtime.test_start_retry(&key.session),
        Some(0)
    );
    let prompt = admit_test_prompt(&mut h, &key, "capture after reads");
    drop(guard);
    for _ in 0..=crate::sessions::service::MAX_START_RETRIES + 2 {
        h.worker.inner.pump();
    }
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.worker.state.runtime.test_start_retry(&key.session), None);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    while let Some(read) = reads.pop_front() {
        read();
    }
    h.worker.inner.pump();
    h.settle_start(&key.session);
    delivered_test_prompt(&prompt);
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.start_calls, 1);
    assert_eq!(trace.starts[0].4.model.as_ref().unwrap().id, "a");
    assert_eq!(
        trace.starts[0].4.thinking,
        Some(minipi_agent_protocol::ThinkingLevel::High)
    );
    drop(trace);
    assert_eq!(h.command_count("prompt"), 1);
    assert_eq!(h.command_count("set_session_name"), 0);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn first_prompt_pending_observers_survive_retention_pressure_and_share_one_start_token() {
    let mut h = harness();
    let key = h.session_key("retained-first");
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
    h.worker.open_session(key.clone()).unwrap();
    let first = admit_test_prompt(&mut h, &key, "one pending start");
    let version = h.worker.deferred_prompt_version(&key).unwrap();
    let mut observers = Vec::new();
    for _ in 0..=super::OUTCOME_CAPACITY {
        observers.push(admit_test_prompt(&mut h, &key, "one pending start"));
    }
    assert!(matches!(first.try_poll().unwrap(), RequestPoll::Pending));
    assert!(matches!(
        prompt_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Pending(
            minipi_api::requests::RequestPhase::Executing
        )
    ));
    assert_eq!(h.worker.deferred_prompt_version(&key), Some(version));
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    h.settle_start(&key.session);
    let first_receipt = delivered_test_prompt(&first);
    for observer in observers {
        let receipt = delivered_test_prompt(&observer);
        assert_eq!(receipt.lease, first_receipt.lease);
        assert_eq!(receipt.prompt_version, Some(version));
    }
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
    assert!(matches!(
        prompt_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Expired
    ));
}

#[test]
fn first_prompt_delivery_deadline_and_replaced_runtime_report_typed_terminal_outcomes() {
    for deadline in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "delivery-guard");
        let before = h.command_count("prompt");
        let runtime = h.worker.state.runtime.test_runtime();
        let mut guard = runtime.lock().unwrap();
        let prompt = admit_test_prompt(&mut h, &key, "guarded unsent");
        if deadline {
            h.worker
                .inner
                .advance_prompts(std::time::Instant::now() + Duration::from_secs(31));
        } else {
            // The adapter creates a replacement generation; the service still
            // owns its original lease and must refuse the actual send.
            guard
                .start(minipi_agent_protocol::AgentLaunchRequest {
                    session: key.session.clone(),
                    workspace: h.project_root.to_path_buf(),
                    storage_root: Some(h._dir.path().join("sessions").to_path_buf()),
                    resume: None,
                    selection: RecordedSelection::default(),
                })
                .unwrap();
        }
        drop(guard);
        h.worker.inner.pump();
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("terminal delivery guard");
        };
        assert_eq!(
            error.code,
            if deadline {
                ErrorCode::DeadlineExceeded
            } else {
                ErrorCode::StaleGeneration
            }
        );
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), before);
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
    }
}

#[test]
fn first_prompt_advanced_catalog_and_correlated_history_retire_unsent_ownership() {
    for catalog in [false, true] {
        let mut h = harness();
        let key = if catalog {
            let key = h.session_key("catalog-guard");
            h.worker.open_session(key.clone()).unwrap();
            key
        } else {
            open_and_attach(&mut h, "source-guard")
        };
        let before = h.command_count("prompt");
        let runtime = h.worker.state.runtime.test_runtime();
        if !catalog {
            let generation = h.worker.attached_generation(&key).unwrap();
            let request = h
                .worker
                .state
                .runtime
                .send_command(
                    &key.session,
                    crate::pi::agent::commands::intent_from_command(
                        serde_json::json!({"type":"get_entries"}),
                    )
                    .unwrap(),
                )
                .unwrap();
            let raw = serde_json::json!({"type":"response","id":request,"success":true,"data":{
                "entries":[{"type":"message","id":"advanced","parentId":null,
                    "message":{"role":"user","content":"authoritative update"}}],"leafId":"advanced"}});
            h.trace.lock().unwrap().events.push(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: key.session.clone(),
                generation,
                kind: crate::pi::process::RuntimeEventKind::Record(
                    crate::pi::protocol::decode_record(raw),
                ),
            });
            h.worker.state.runtime.request_poll();
            h.run_jobs(); // actual poll outcome held before projection
        }
        let guard = runtime.lock().unwrap();
        let prompt = admit_test_prompt(&mut h, &key, "guarded");
        if catalog {
            let refresh = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent: minipi_api::commands::SettingsIntent::Refresh,
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(refresh.try_poll().unwrap(), RequestPoll::Pending));
        }
        h.worker.inner.pump();
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("advanced input guard");
        };
        assert_eq!(
            error.code,
            if catalog {
                ErrorCode::Rejected
            } else {
                ErrorCode::StaleRevision
            }
        );
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        drop(guard);
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), before);
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
    }
}

fn admit_test_prompt(
    h: &mut Harness,
    key: &minipi_api::identity::SessionKey,
    text: &str,
) -> minipi_api::RequestHandle<minipi_api::CommandResult> {
    let handle = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: text.into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.inner.run_once();
    handle
}

fn prompt_outcome(
    h: &mut Harness,
    request: &minipi_api::identity::RequestId,
) -> minipi_api::requests::RetainedOutcome {
    let query = h
        .backend
        .query(Query::RequestOutcome {
            request: request.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(outcome))) =
        query.try_poll().unwrap()
    else {
        panic!("retained prompt outcome");
    };
    outcome
}

fn delivered_test_prompt(
    handle: &minipi_api::RequestHandle<minipi_api::CommandResult>,
) -> minipi_api::commands::DeliveryReceipt {
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        handle.try_poll().unwrap()
    else {
        panic!("actual accepted delivery");
    };
    assert_eq!(&receipt.request, handle.id());
    assert!(receipt.lease.generation > 0);
    assert!(receipt.prompt_version.is_some_and(|version| version > 0));
    receipt
}

#[test]
fn first_prompt_waits_for_both_reads_and_duplicates_share_actual_delivery() {
    for history_first in [false, true] {
        let mut h = harness();
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
        let key = h.session_key("first-held");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.held_saved_open(&key);
        h.run_held_job(0); // the independent poll queued before discovery adoption
        let reads = std::mem::take(&mut *h.jobs.lock().unwrap());
        assert_eq!(reads.len(), 2);
        let first = admit_test_prompt(&mut h, &key, "submitted\n");
        let version = h.worker.deferred_prompt_version(&key).unwrap();
        let duplicate = admit_test_prompt(&mut h, &key, "submitted\n");
        assert_eq!(h.worker.deferred_prompt_version(&key), Some(version));
        for _ in 0..=crate::sessions::service::MAX_START_RETRIES + 2 {
            h.worker.inner.pump();
        }
        assert!(matches!(first.try_poll().unwrap(), RequestPoll::Pending));
        assert!(matches!(
            duplicate.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        assert!(matches!(
            prompt_outcome(&mut h, first.id()),
            minipi_api::requests::RetainedOutcome::Pending(
                minipi_api::requests::RequestPhase::Executing
            )
        ));
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        assert_eq!(h.worker.state.runtime.test_start_retry(&key.session), None);
        assert_eq!(h.command_count("prompt"), 0);
        let mut reads = reads;
        reads.remove(if history_first { 0 } else { 1 }).unwrap()();
        h.worker.inner.pump();
        assert!(matches!(first.try_poll().unwrap(), RequestPoll::Pending));
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        reads.pop_front().unwrap()();
        h.worker.inner.pump();
        assert!(matches!(first.try_poll().unwrap(), RequestPoll::Pending));
        h.settle_start(&key.session);
        let a = delivered_test_prompt(&first);
        let b = delivered_test_prompt(&duplicate);
        assert_eq!(a.lease, b.lease);
        assert_eq!(a.prompt_version, Some(version));
        assert_eq!(b.prompt_version, Some(version));
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
        assert!(matches!(
            prompt_outcome(&mut h, first.id()),
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        ));
        assert!(matches!(
            prompt_outcome(&mut h, duplicate.id()),
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        ));
        h.drain_runtime();
        let trace = h.trace.lock().unwrap();
        assert_eq!(trace.start_calls, 1);
        assert_eq!(trace.starts.len(), 1);
        assert_eq!(trace.starts[0].0, key.session);
        assert_eq!(
            trace.starts[0].1,
            fs::canonicalize(&h.project_root).unwrap()
        );
        assert_eq!(trace.starts[0].2, h._dir.path().join("sessions"));
        assert_eq!(trace.starts[0].3, Some(path.clone()));
        assert_eq!(trace.starts[0].4.model.as_ref().unwrap().provider, "p");
        assert_eq!(trace.starts[0].4.model.as_ref().unwrap().id, "a");
        assert_eq!(
            trace.starts[0].4.thinking,
            Some(minipi_agent_protocol::ThinkingLevel::High)
        );
        drop(trace);
        assert_eq!(h.command_count("set_session_name"), 0);
        assert_eq!(h.command_count("prompt"), 1);
        assert_eq!(h.command_count("set_model"), 0);
        assert_eq!(h.command_count("set_thinking_level"), 0);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn first_prompt_captures_a_late_explicit_choice_after_catalog_before_history() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
    let key = h.session_key("late-first");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    h.held_saved_open(&key);
    h.run_held_job(0); // poll; the remaining jobs are history and catalog
    let mut reads = std::mem::take(&mut *h.jobs.lock().unwrap());
    let prompt = admit_test_prompt(&mut h, &key, "late choice");
    reads.remove(1).unwrap()(); // catalog completes, history remains held
    h.worker.inner.pump();
    let choice = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "p".into(),
                    id: "b".into(),
                },
            ),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        choice.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    reads.pop_front().unwrap()();
    h.worker.inner.pump();
    h.settle_start(&key.session);
    delivered_test_prompt(&prompt);
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.start_calls, 1);
    assert_eq!(trace.starts[0].4.model.as_ref().unwrap().id, "b");
    assert_eq!(
        trace.starts[0].4.thinking,
        Some(minipi_agent_protocol::ThinkingLevel::Off)
    );
    drop(trace);
    assert_eq!(h.command_count("prompt"), 1);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn first_prompt_changed_intent_cancels_old_observers_and_preserves_captured_selection() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
    let key = h.session_key("replace-first");
    h.worker.open_session(key.clone()).unwrap();
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let old = admit_test_prompt(&mut h, &key, "same");
    let duplicate = admit_test_prompt(&mut h, &key, "same");
    let old_version = h.worker.deferred_prompt_version(&key).unwrap();
    let latest = admit_test_prompt(&mut h, &key, "same\n");
    let new_version = h.worker.deferred_prompt_version(&key).unwrap();
    assert!(new_version > old_version);
    for handle in [&old, &duplicate] {
        let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
            panic!("superseded");
        };
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(
            error.resource,
            Some(Box::new(minipi_api::identity::ResourceKey::Session(
                key.clone()
            )))
        );
        assert!(matches!(
            prompt_outcome(&mut h, handle.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
    }
    for _ in 0..3 {
        h.worker.inner.pump();
    }
    assert!(matches!(latest.try_poll().unwrap(), RequestPoll::Pending));
    drop(guard);
    h.settle_start(&key.session);
    let receipt = delivered_test_prompt(&latest);
    assert_eq!(receipt.prompt_version, Some(new_version));
    h.drain_runtime();
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.start_calls, 1);
    assert_eq!(trace.starts[0].3, None); // actual new-session pathless startup
    assert_eq!(trace.starts[0].4.model.as_ref().unwrap().id, "a");
    assert_eq!(
        trace.starts[0].4.thinking,
        Some(minipi_agent_protocol::ThinkingLevel::High)
    );
    assert_eq!(trace.commands.last().unwrap().2["message"], "same");
    drop(trace);
    assert_eq!(h.command_count("prompt"), 1);
    assert_eq!(h.command_count("set_session_name"), 0);
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
}

#[test]
fn first_prompt_attached_busy_later_drains_and_never_replays_after_acceptance() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "attached-busy");
    let before = h.command_count("prompt");
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let prompt = admit_test_prompt(&mut h, &key, "next");
    let version = h.worker.deferred_prompt_version(&key).unwrap();
    for _ in 0..3 {
        h.worker.inner.pump();
    }
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    assert!(matches!(
        prompt_outcome(&mut h, prompt.id()),
        minipi_api::requests::RetainedOutcome::Pending(_)
    ));
    drop(guard);
    h.drain_runtime();
    let receipt = delivered_test_prompt(&prompt);
    assert_eq!(receipt.prompt_version, Some(version));
    assert_eq!(h.command_count("prompt"), before + 1);
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(
        h.backend.cancel(prompt.id()).unwrap(),
        Cancellation::AlreadyCompleted
    );
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before + 1);
    assert!(matches!(
        prompt_outcome(&mut h, prompt.id()),
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));
}

#[test]
fn first_prompt_transport_failures_are_terminal_and_retained_without_replay() {
    for code in [ErrorCode::Backpressure, ErrorCode::NotRunning] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "transport-first");
        let before = h.command_count("prompt");
        let runtime = h.worker.state.runtime.test_runtime();
        runtime.lock().unwrap().send_error = Some(if code == ErrorCode::Backpressure {
            RuntimeCommandError::Backpressure {
                session_id: key.session.clone(),
                capacity: 1,
            }
        } else {
            RuntimeCommandError::Disconnected {
                session_id: key.session.clone(),
            }
        });
        let prompt = admit_test_prompt(&mut h, &key, "unsent");
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("terminal refusal");
        };
        assert_eq!(error.code, code);
        let diagnostics = |snapshot: &minipi_api::snapshots::SessionSnapshot| {
            snapshot.conversation.timeline.iter()
            .filter(|item| matches!(item, crate::domain::TimelineItem::Diagnostic { message, .. } if message == &error.detail)).count()
        };
        let snapshot = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        assert_eq!(
            diagnostics(snapshot.sessions.iter().find(|s| s.key == key).unwrap()),
            1
        );
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        runtime.lock().unwrap().send_error = None;
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), before);
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
        let snapshot = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        assert_eq!(
            diagnostics(snapshot.sessions.iter().find(|s| s.key == key).unwrap()),
            1
        );
    }
}

#[test]
fn first_prompt_start_failure_and_timeout_settle_original_handle_and_retire_late_start() {
    for timeout in [false, true] {
        let mut h = harness();
        let key = h.session_key("startup-first");
        h.worker.open_session(key.clone()).unwrap();
        let runtime = h.worker.state.runtime.test_runtime();
        if !timeout {
            runtime.lock().unwrap().start_error = Some("fixture start failure".into());
        }
        let prompt = admit_test_prompt(&mut h, &key, "unsent");
        assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
        if timeout {
            h.worker
                .state
                .runtime
                .tick_startups(std::time::Instant::now() + Duration::from_secs(11));
            h.worker.inner.pump();
        } else {
            h.run_jobs();
            h.worker.inner.pump();
        }
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("startup terminal outcome");
        };
        assert_eq!(
            error.code,
            if timeout {
                ErrorCode::DeadlineExceeded
            } else {
                ErrorCode::WorkerFailed
            }
        );
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        h.drain_runtime();
        assert_eq!(h.worker.attached_generation(&key), None);
        assert_eq!(h.command_count("prompt"), 0);
        assert_eq!(h.trace.lock().unwrap().start_calls, 1);
        if timeout {
            assert_eq!(runtime.lock().unwrap().stop_calls.len(), 1);
        }
    }
}

#[test]
fn first_prompt_start_contention_and_attached_delivery_contention_are_bounded() {
    for attached in [false, true] {
        let mut h = harness();
        let key = if attached {
            open_and_attach(&mut h, "bounded-first")
        } else {
            let key = h.session_key("bounded-first");
            h.worker.open_session(key.clone()).unwrap();
            key
        };
        let before = h.command_count("prompt");
        let runtime = h.worker.state.runtime.test_runtime();
        let guard = runtime.lock().unwrap();
        let prompt = admit_test_prompt(&mut h, &key, "busy");
        for _ in 0..=crate::sessions::service::MAX_START_RETRIES + 2 {
            h.worker.inner.pump();
        }
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("bounded contention");
        };
        assert_eq!(error.code, ErrorCode::WorkerFailed);
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        drop(guard);
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), before);
        assert_eq!(h.trace.lock().unwrap().start_calls, usize::from(attached));
    }
}

#[test]
fn first_prompt_read_failure_requires_explicit_recovery_and_new_admission() {
    for history_failure in [false, true] {
        let mut h = harness();
        let key = h.session_key("read-failure-first");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
        h.held_saved_open(&key);
        if history_failure {
            fs::write(&path, b"invalid json\n").unwrap();
        } else {
            // Retire the initial catalog and admit a real failing Refresh.
            h.worker.state.offline_reader = Arc::new(|_| Err("fixture catalog failure".into()));
            let refresh = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent: minipi_api::commands::SettingsIntent::Refresh,
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(refresh.try_poll().unwrap(), RequestPoll::Pending));
        }
        let prompt = admit_test_prompt(&mut h, &key, "failed read");
        h.run_jobs();
        h.worker.inner.pump();
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("read failure settles prompt");
        };
        assert_eq!(error.code, ErrorCode::ReadFailed);
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        fs::write(&path, &bytes).unwrap();
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
        h.drain_runtime();
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        let recovery = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Retry,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            recovery.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        let fresh = admit_test_prompt(&mut h, &key, "new admission");
        h.settle_start(&key.session);
        delivered_test_prompt(&fresh);
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        assert_eq!(h.command_count("prompt"), 1);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn first_prompt_actual_prepare_cancel_retires_held_reads_and_started_workers() {
    for started in [false, true] {
        let mut h = harness();
        let key = h.session_key("prepared-first");
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
        let (path, bytes) = h.saved_fixture(&key.session.0);
        if started {
            h.worker.open_session(key.clone()).unwrap();
        } else {
            h.held_saved_open(&key);
        }
        let prompt = admit_test_prompt(&mut h, &key, "prepared unsent");
        let prepare = h
            .backend
            .command(Command::PrepareWorkspaceRelease {
                workspace: h.workspace.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
            prepare.try_poll().unwrap()
        else {
            panic!("actual preparation");
        };
        let RequestPoll::Ready(Err(error)) = prompt.try_poll().unwrap() else {
            panic!("preparation retires prompt");
        };
        assert_eq!(error.code, ErrorCode::Rejected);
        let cancel = h
            .backend
            .command(Command::CancelWorkspaceRelease {
                token: preparation.token,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), 0);
        assert_eq!(h.worker.attached_generation(&key), None);
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
        assert_eq!(h.trace.lock().unwrap().start_calls, usize::from(started));
        assert!(matches!(
            prompt_outcome(&mut h, prompt.id()),
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        ));
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn first_prompt_close_reopen_does_not_adopt_or_send_a_retired_start() {
    let mut h = harness();
    let key = h.session_key("reopened-first");
    h.worker.open_session(key.clone()).unwrap();
    let prompt = admit_test_prompt(&mut h, &key, "old tab intent");
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("close preparation");
    };
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    let close = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        close.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let reopen = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        reopen.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    h.drain_runtime();
    assert_eq!(h.worker.attached_generation(&key), None);
    assert_eq!(h.command_count("prompt"), 0);
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    let fresh = admit_test_prompt(&mut h, &key, "replacement tab");
    h.settle_start(&key.session);
    delivered_test_prompt(&fresh);
    assert_eq!(h.command_count("prompt"), 1);
    assert_eq!(h.trace.lock().unwrap().start_calls, 2);
}

#[test]
fn first_prompt_dropped_handle_and_subscription_preserve_owned_delivery_and_query() {
    let mut h = harness();
    let key = h.session_key("unobserved-first");
    h.worker.open_session(key.clone()).unwrap();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let prompt = admit_test_prompt(&mut h, &key, "keep owned");
    let request = prompt.id().clone();
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    drop(prompt);
    drop(bootstrap);
    h.settle_start(&key.session);
    let minipi_api::requests::RetainedOutcome::Command(Ok(result)) =
        prompt_outcome(&mut h, &request)
    else {
        panic!("retained unobserved acceptance");
    };
    let minipi_api::CommandResult::Delivered(receipt) = *result else {
        panic!("delivery receipt");
    };
    assert_eq!(receipt.request, request);
    assert!(receipt.lease.generation > 0);
    assert!(receipt.prompt_version.is_some_and(|v| v > 0));
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), 1);
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
}

#[test]
fn api_workspace_prepare_preserves_authority_and_settles_discovery_with_recovery() {
    let mut h = harness();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
    let key = h.session_key("authoritative");
    let unopened = h.session_key("discovery-held");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let (other_path, other_bytes) = h.saved_fixture(&unopened.session.0);
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let choice = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Thinking(
                minipi_api::commands::ThinkingChoice("low".into()),
            ),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        choice.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let revision = h.worker.state.sessions[&key.session]
        .transcript_revision()
        .sources;
    let history = h.worker.session_history(key.clone(), None).unwrap();
    let explicit = format!("{:?}", h.settings_snapshot(&key).local);
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    let held_open = h
        .backend
        .command(Command::OpenSession {
            session: unopened.clone(),
        })
        .unwrap();
    let discovery = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        held_open.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    assert!(matches!(
        discovery.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    let jobs = std::mem::take(&mut *h.jobs.lock().unwrap());
    let prepare = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        prepare.try_poll().unwrap()
    else {
        panic!("actual preparation");
    };
    assert!(
        matches!(held_open.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    assert!(
        matches!(refresh.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    assert!(
        matches!(discovery.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    let rejected = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    let blocked_open = h
        .backend
        .command(Command::OpenSession {
            session: unopened.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(rejected.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(
        matches!(blocked_open.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.inner.run_once(); // stale jobs remain held across both admissions
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    for job in jobs {
        job();
    }
    h.worker.inner.pump();
    assert!(!h.worker.state.sessions.contains_key(&unopened.session));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .transcript_revision()
            .sources,
        revision
    );
    assert_eq!(
        format!("{:?}", h.worker.session_history(key.clone(), None).unwrap()),
        format!("{history:?}")
    );
    assert_eq!(format!("{:?}", h.settings_snapshot(&key).local), explicit);
    let current = h.settings_snapshot(&key);
    let mut last = None;
    while let minipi_api::events::SubscriptionPoll::Event(event) =
        bootstrap.subscription.try_poll().unwrap()
    {
        if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
            last = Some(snapshot);
        }
    }
    assert_eq!(
        format!("{:?}", last.unwrap().settings),
        format!("{current:?}")
    );
    let outcome = h
        .backend
        .query(Query::RequestOutcome {
            request: held_open.id().clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        outcome.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(
            minipi_api::requests::RetainedOutcome::Command(Err(_))
        )))
    ));
    let recovery = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    let new_open = h
        .backend
        .command(Command::OpenSession {
            session: unopened.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        recovery.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(matches!(
        new_open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(format!("{:?}", h.settings_snapshot(&key).local), explicit);
    assert!(h.settings_snapshot(&key).failure.is_none());
    assert_eq!(
        h.worker.state.sessions[&unopened.session]
            .conversation()
            .history_entries
            .len(),
        8
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(fs::read(other_path).unwrap(), other_bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

fn assert_expired_extension_refusal(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    lease: &minipi_api::identity::RuntimeLease,
    version: minipi_api::identity::ExtensionRequestVersion,
    expected: ErrorCode,
) {
    use minipi_api::commands::ExtensionAnswer;
    let before = public_snapshot(h, key);
    assert!(before.conversation.pending_extension_request.is_some());
    assert!(before.conversation.pending_extension_deadline.unwrap() <= std::time::Instant::now());
    let owned = h.worker.state.extensions.pending.contains_key(&key.session);
    assert!(owned);
    let counter = h.worker.state.extensions.next_version;
    let bootstrap = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    let commands = h.trace.lock().unwrap().commands.clone();
    let starts = h.trace.lock().unwrap().start_calls;
    let refused = extension_submit(
        h,
        lease,
        version,
        "expired-guard",
        ExtensionAnswer::Confirm(true),
    );
    h.worker.inner.run_once();
    assert_eq!(extension_error(&refused), expected);
    let after = public_snapshot(h, key);
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.runtime, before.runtime);
    assert_eq!(
        after.extension_request_version,
        before.extension_request_version
    );
    assert_eq!(
        after.conversation.pending_extension_deadline,
        before.conversation.pending_extension_deadline
    );
    assert_eq!(format!("{after:?}"), format!("{before:?}"));
    assert_eq!(
        h.worker.state.extensions.pending.contains_key(&key.session),
        owned
    );
    assert_eq!(h.worker.state.extensions.next_version, counter);
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    let fresh = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    assert_eq!(
        format!("{:?}", fresh.snapshot),
        format!("{:?}", bootstrap.snapshot)
    );
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.commands, commands);
    assert_eq!(trace.start_calls, starts);
    assert!(trace.extension_responses.is_empty());
}

#[test]
fn extension_expired_dialog_refuses_service_issued_queue_before_expiry() {
    for abort in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "expired-service-queue");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        // Real service-issued correlation, independent of Backend's duplicate guard.
        let owner = h
            .backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        let admitted = h.worker.inner.command_rx.try_recv().unwrap();
        assert_eq!(admitted.completion.id(), owner.id());
        assert!(admitted.completion.begin_execution().unwrap());
        h.worker
            .state
            .runtime
            .own_queue_control(owner.id().clone(), lease.clone(), deadline);
        h.worker
            .state
            .runtime
            .send_queue_phase(&lease, false, deadline)
            .unwrap();
        let clear = h.issued("clear_queue");
        if abort {
            h.reply(&key, lease.generation, &clear, true, None);
            h.worker
                .state
                .runtime
                .send_queue_phase(&lease, true, deadline)
                .unwrap();
        }
        let version = routed_extension(&mut h, &key, "expired-guard", "confirm", Some(0));
        assert!(h.worker.state.runtime.queue_control_pending(&key.session));
        assert!(!h.worker.state.queue_controls.contains_key(&key.session));
        assert_expired_extension_refusal(&mut h, &key, &lease, version, ErrorCode::Busy);
        assert!(h.worker.state.runtime.queue_control_pending(&key.session));
        let issued = h.issued(if abort { "abort" } else { "clear_queue" });
        assert!(
            h.worker
                .state
                .runtime
                .correlate(&key.session, &issued)
                .is_some()
        );
        assert_eq!(h.command_count("clear_queue"), 1);
        assert_eq!(h.command_count("abort"), usize::from(abort));
    }
}

#[test]
fn extension_expired_dialog_refuses_held_clear_and_stop_operations() {
    for (stop, abort) in [(false, false), (true, false), (true, true)] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "expired-backend-queue");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let version = routed_extension(&mut h, &key, "expired-guard", "confirm", Some(0));
        let queue = h
            .backend
            .command(if stop {
                Command::StopWork {
                    lease: lease.clone(),
                }
            } else {
                Command::ClearQueue {
                    lease: lease.clone(),
                }
            })
            .unwrap();
        h.worker.inner.run_once();
        if abort {
            let clear = h.issued("clear_queue");
            h.reply(&key, lease.generation, &clear, true, Some(queue_text()));
        }
        assert!(matches!(queue.try_poll().unwrap(), RequestPoll::Pending));
        assert_expired_extension_refusal(&mut h, &key, &lease, version, ErrorCode::Busy);
        assert!(matches!(queue.try_poll().unwrap(), RequestPoll::Pending));
        assert_eq!(h.command_count("clear_queue"), 1);
        assert_eq!(h.command_count("abort"), usize::from(abort));
    }
}

#[test]
fn extension_expired_dialog_refuses_lifecycle_runtime_and_mutex_guards() {
    for guard in [
        "stop", "idle", "closed", "gone", "replaced", "busy", "poison",
    ] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "expired-admission");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let version = routed_extension(&mut h, &key, "expired-guard", "confirm", Some(0));
        let runtime = h.worker.state.runtime.test_runtime();
        let mut held = None;
        let expected = match guard {
            "stop" => {
                h.worker
                    .state
                    .runtime
                    .stop_generation(key.session.clone(), lease.generation);
                ErrorCode::Stopping
            }
            "idle" => {
                h.worker.state.runtime.set_active_work(&key.session, false);
                let idle = h
                    .worker
                    .state
                    .runtime
                    .tick_idle(std::time::Instant::now(), Duration::ZERO);
                assert_eq!(idle.len(), 1);
                assert_eq!(idle[0].generation, lease.generation);
                ErrorCode::Stopping
            }
            "closed" => {
                h.worker
                    .state
                    .runtime
                    .close_session(&key.session, Some(lease.generation));
                ErrorCode::Stopping
            }
            "gone" => {
                assert!(
                    matches!(runtime.lock().unwrap().stop(&key.session, Duration::ZERO), RuntimeStopOutcome::Stopped { generation, .. } if generation == lease.generation)
                );
                ErrorCode::NotRunning
            }
            "replaced" => {
                let replacement = runtime
                    .lock()
                    .unwrap()
                    .start(minipi_agent_protocol::AgentLaunchRequest {
                        session: key.session.clone(),
                        workspace: h.project_root.to_path_buf(),
                        storage_root: Some(h.worker.state.runtime.session_root().to_path_buf()),
                        resume: None,
                        selection: RecordedSelection::default(),
                    })
                    .unwrap()
                    .generation;
                assert_ne!(replacement, lease.generation);
                ErrorCode::StaleGeneration
            }
            "busy" => {
                held = Some(runtime.lock().unwrap());
                ErrorCode::Busy
            }
            "poison" => {
                let poisoned = runtime.clone();
                assert!(
                    std::thread::spawn(move || {
                        let _guard = poisoned.lock().unwrap();
                        panic!("expired extension mutex fixture");
                    })
                    .join()
                    .is_err()
                );
                ErrorCode::WorkerFailed
            }
            _ => unreachable!(),
        };
        assert_expired_extension_refusal(&mut h, &key, &lease, version, expected);
        drop(held);
    }
}

#[test]
fn extension_expired_dialog_refuses_preparation_and_committed_release() {
    for kind in [
        "session",
        "workspace",
        "release",
        "commit-session",
        "commit-workspace",
    ] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "expired-release");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let version = routed_extension(&mut h, &key, "expired-guard", "confirm", Some(0));
        let expected = if kind == "release" {
            let released = h
                .backend
                .command(Command::ReleaseSession {
                    lease: lease.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(released.try_poll().unwrap(), RequestPoll::Pending));
            ErrorCode::Stopping
        } else {
            let workspace = kind.contains("workspace");
            let prepared = h
                .backend
                .command(if workspace {
                    Command::PrepareWorkspaceRelease {
                        workspace: h.workspace.clone(),
                    }
                } else {
                    Command::PrepareSessionClose {
                        session: key.clone(),
                    }
                })
                .unwrap();
            h.worker.inner.run_once();
            let RequestPoll::Ready(Ok(result)) = prepared.try_poll().unwrap() else {
                panic!("actual expired-dialog preparation");
            };
            let token = match result {
                minipi_api::CommandResult::SessionClosePrepared { token, .. } => token,
                minipi_api::CommandResult::Prepared(preparation) => preparation.token,
                _ => panic!("actual preparation token"),
            };
            if kind.starts_with("commit") {
                if workspace {
                    let approve = h
                        .backend
                        .command(Command::ApproveWorkspaceRelease {
                            token: token.clone(),
                            leases: vec![lease.clone()],
                        })
                        .unwrap();
                    h.worker.inner.run_once();
                    assert!(matches!(
                        approve.try_poll().unwrap(),
                        RequestPoll::Ready(Ok(_))
                    ));
                }
                let committed = h
                    .backend
                    .command(if workspace {
                        Command::CommitWorkspaceRelease { token }
                    } else {
                        Command::CommitSessionClose { token }
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(
                    committed.try_poll().unwrap(),
                    RequestPoll::Pending
                ));
            }
            if kind == "commit-session" {
                ErrorCode::Stopping
            } else {
                ErrorCode::Busy
            }
        };
        assert_expired_extension_refusal(&mut h, &key, &lease, version, expected);
    }
}

#[test]
fn api_workspace_prepare_invalidates_held_opening_before_and_after_cancel() {
    for cancel_before_completion in [false, true] {
        for catalog_first in [false, true] {
            let mut h = harness();
            h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
            let keys = [h.session_key("prepared-a"), h.session_key("prepared-b")];
            let mut fixtures = Vec::new();
            let mut jobs = Vec::new();
            let mut history_queries = Vec::new();
            let mut refreshes = Vec::new();
            let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
            for key in &keys {
                fixtures.push(h.saved_fixture(&key.session.0));
                let open = h
                    .backend
                    .command(Command::OpenSession {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                h.run_jobs(); // discovery only; hydration is scheduled by pump
                h.worker.inner.pump();
                assert!(matches!(
                    open.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                let old_catalog = h.jobs.lock().unwrap().pop_back().unwrap();
                let history = h.jobs.lock().unwrap().pop_back().unwrap();
                let query = h
                    .backend
                    .query(Query::History {
                        session: key.clone(),
                        since: None,
                    })
                    .unwrap();
                let refresh = h
                    .backend
                    .command(Command::Settings {
                        session: key.clone(),
                        intent: minipi_api::commands::SettingsIntent::Refresh,
                    })
                    .unwrap();
                h.worker.inner.run_once();
                let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
                assert!(matches!(query.try_poll().unwrap(), RequestPoll::Pending));
                assert!(matches!(refresh.try_poll().unwrap(), RequestPoll::Pending));
                jobs.push((history, catalog, old_catalog));
                history_queries.push(query);
                refreshes.push(refresh);
            }
            let prepare = h
                .backend
                .command(Command::PrepareWorkspaceRelease {
                    workspace: h.workspace.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
                prepare.try_poll().unwrap()
            else {
                panic!("actual preparation completion");
            };
            assert!(preparation.leases.is_empty());
            if cancel_before_completion {
                let cancel = h
                    .backend
                    .command(Command::CancelWorkspaceRelease {
                        token: preparation.token.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once(); // no pump between prepare and cancel
                assert!(matches!(
                    cancel.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
            }
            for (history, catalog, old_catalog) in jobs {
                if catalog_first {
                    catalog();
                    h.worker.inner.pump();
                    history();
                } else {
                    history();
                    h.worker.inner.pump();
                    catalog();
                }
                old_catalog();
                h.worker.inner.pump();
            }
            for (index, key) in keys.iter().enumerate() {
                let resource = &h.worker.state.sessions[&key.session];
                assert!(
                    resource.conversation().history_entries.is_empty(),
                    "preparation must reject pre-transition history"
                );
                assert!(
                    resource.settings.local.is_none(),
                    "stale catalogs must not supply defaults"
                );
                assert!(matches!(
                    history_queries[index].try_poll().unwrap(),
                    RequestPoll::Ready(Err(_))
                ));
                assert!(matches!(
                    refreshes[index].try_poll().unwrap(),
                    RequestPoll::Ready(Err(_))
                ));
                let outcome = h
                    .backend
                    .query(Query::RequestOutcome {
                        request: history_queries[index].id().clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(
                    outcome.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(
                        minipi_api::requests::RetainedOutcome::Query(Err(_))
                    )))
                ));
            }
            let mut events = 0;
            while let minipi_api::events::SubscriptionPoll::Event(event) =
                bootstrap.subscription.try_poll().unwrap()
            {
                if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
                    assert!(snapshot.conversation.history_entries.is_empty());
                    assert!(snapshot.settings.local.is_none());
                    events += 1;
                }
            }
            assert!(events >= 2);
            if !cancel_before_completion {
                let blocked = h
                    .backend
                    .command(Command::Settings {
                        session: keys[0].clone(),
                        intent: minipi_api::commands::SettingsIntent::Retry,
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(
                    matches!(blocked.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
                );
                let cancel = h
                    .backend
                    .command(Command::CancelWorkspaceRelease {
                        token: preparation.token,
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(
                    cancel.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
            }
            for key in &keys {
                let retry = h
                    .backend
                    .command(Command::Settings {
                        session: key.clone(),
                        intent: minipi_api::commands::SettingsIntent::Retry,
                    })
                    .unwrap();
                h.worker.run_once();
                assert!(matches!(
                    retry.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                assert_eq!(
                    h.worker.state.sessions[&key.session]
                        .conversation()
                        .history_entries
                        .len(),
                    8
                );
                assert_eq!(
                    h.settings_snapshot(key).local.unwrap().model.unwrap().id,
                    "a"
                );
            }
            for (path, bytes) in fixtures {
                assert_eq!(fs::read(path).unwrap(), bytes);
            }
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            assert!(h.trace.lock().unwrap().commands.is_empty());
        }
    }
}

fn local_catalog(default: &str) -> minipi_agent_protocol::ModelCatalog {
    serde_json::from_value(serde_json::json!({
        "models":[{"provider":"p","id":"a","name":"A","reasoning":true},{"provider":"p","id":"b","name":"B","reasoning":false}],
        "capabilities":[
            {"model":{"provider":"p","modelId":"a"},"levels":["low","high"],"defaultThinking":"high","continuationThinking":"low","isVirtual":false},
            {"model":{"provider":"p","modelId":"b"},"levels":["off"],"defaultThinking":"off","continuationThinking":"off","isVirtual":false}
        ],
        "default":{"model":{"provider":"p","modelId":default},"thinking":if default == "a" {"high"} else {"off"}}
    })).unwrap()
}

#[derive(Default)]
struct RuntimeTrace {
    native_file: Option<PathBuf>,
    start_calls: usize,
    starts: Vec<(
        SessionId,
        PathBuf,
        PathBuf,
        Option<PathBuf>,
        RecordedSelection,
    )>,
    commands: Vec<(SessionId, String, serde_json::Value)>,
    extension_responses: Vec<(SessionId, crate::pi::protocol::ExtensionUiResponse)>,
    events: Vec<RuntimeEvent>,
    neutral_events: Vec<minipi_agent_protocol::AgentEnvelope>,
    poll_barrier: Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>,
}

/// A deterministic empty offline catalog for the harness's settings reads.
fn read_test_offline_settings() -> minipi_agent_protocol::ModelCatalog {
    minipi_agent_protocol::ModelCatalog {
        models: Vec::new(),
        capabilities: Vec::new(),
        default: minipi_agent_protocol::ModelDefaults {
            model: None,
            thinking: None,
        },
    }
}

/// Deterministic runtime that records starts/stops and returns canned results.
#[derive(Default)]
struct FakeRuntime {
    running: HashMap<SessionId, u64>,
    next_generation: u64,
    start_calls: usize,
    stop_calls: Vec<(SessionId, u64)>,
    send_error: Option<RuntimeCommandError>,
    start_error: Option<String>,
    stop_outcomes: HashMap<SessionId, RuntimeStopOutcome>,
    event_ready_wake: Option<EventReadyWake>,
    trace: Arc<Mutex<RuntimeTrace>>,
    extension_status_delay: Duration,
    subagents_unavailable: bool,
}

impl minipi_agent_protocol::QueueCustody for FakeRuntime {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        // This fixture's trace.events survives stop/replacement and poll takes
        // every original frame without generation filtering. No join/drain
        // proof is provided; the conservative false barrier remains in force.
        self.running.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, _: &SessionId, _: u64) {}
}

impl RuntimeAdapter for FakeRuntime {
    fn subagents(&mut self) -> Option<&mut dyn minipi_agent_protocol::SubagentObserver> {
        if self.subagents_unavailable {
            None
        } else {
            Some(self)
        }
    }
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent_protocol::QueueCustody> {
        Some(self)
    }
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if !self.extension_status_delay.is_zero() {
            std::thread::sleep(self.extension_status_delay);
        }
        match self.running.get(session_id) {
            Some(generation) => RuntimeStatus::Running {
                generation: *generation,
            },
            None => RuntimeStatus::NotRunning,
        }
    }

    fn start(
        &mut self,
        request: minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, minipi_agent_protocol::AgentStartError>
    {
        let mut native = crate::test_support::native_identity(&request);
        if let Some(path) = &self.trace.lock().unwrap().native_file {
            native.locator = minipi_agent_protocol::NativeSessionRef::file(path);
        }
        let session_id = request.session;
        let workspace = request.workspace.as_path();
        let session_root = request
            .storage_root
            .as_deref()
            .expect("fixture storage authority");
        let session_file = request
            .resume
            .as_ref()
            .and_then(minipi_agent_protocol::NativeSessionRef::as_file);
        let selection = &request.selection;
        (|| -> anyhow::Result<u64> {
            self.start_calls += 1;
            self.trace.lock().unwrap().start_calls += 1;
            self.trace.lock().unwrap().starts.push((
                session_id.clone(),
                workspace.into(),
                session_root.into(),
                session_file.map(PathBuf::from),
                selection.clone(),
            ));
            if let Some(error) = &self.start_error {
                return Err(anyhow::anyhow!(error.clone()));
            }
            self.next_generation += 1;
            self.running.insert(session_id, self.next_generation);
            Ok(self.next_generation)
        })()
        .map(|generation| minipi_agent_protocol::AgentStartResult::new(generation, native))
        .map_err(|error| minipi_agent_protocol::AgentStartError::Transport {
            detail: error.to_string(),
            phase: "unknown",
            reason: "unknown",
        })
    }

    fn send(
        &mut self,
        session_id: &SessionId,
        command: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        let command = crate::pi::agent::commands::encode_intent(command)?;

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        let mut trace = self.trace.lock().unwrap();
        let id = format!("issued-{}", trace.commands.len() + 1);
        trace
            .commands
            .push((session_id.clone(), id.clone(), command));
        Ok(minipi_agent_protocol::Receipt::new(id))
    }

    fn stop(&mut self, session_id: &SessionId, _timeout: Duration) -> RuntimeStopOutcome {
        let generation = self.running.get(session_id).copied().unwrap_or(0);
        self.stop_calls.push((session_id.clone(), generation));
        if let Some(outcome) = self.stop_outcomes.remove(session_id) {
            return outcome;
        }
        self.running.remove(session_id);
        RuntimeStopOutcome::Stopped {
            session_id: session_id.clone(),
            generation,
            code: None,
        }
    }

    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: minipi_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        let response: crate::pi::protocol::ExtensionUiResponse = response.into();

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.trace
            .lock()
            .unwrap()
            .extension_responses
            .push((session_id.clone(), response));
        Ok(())
    }

    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> = {
            let barrier = self.trace.lock().unwrap().poll_barrier.take();
            if let Some((entered, release)) = barrier {
                let _ = entered.send(());
                let _ = release.recv();
            }
            let events = std::mem::take(&mut self.trace.lock().unwrap().events);
            for event in &events {
                if matches!(
                    event.kind,
                    crate::pi::process::RuntimeEventKind::Exited { .. }
                ) && self.running.get(&event.session_id) == Some(&event.generation)
                {
                    self.running.remove(&event.session_id);
                }
            }
            events
        };
        let mut normalized: Vec<_> = events
            .into_iter()
            .map(|event| {
                let accepted = match &event.kind {
                    crate::pi::process::RuntimeEventKind::Record(
                        crate::pi::protocol::DecodedRecord::Response(response),
                    ) => self
                        .trace
                        .lock()
                        .unwrap()
                        .commands
                        .iter()
                        .find(|(session, request, _)| {
                            session == &event.session_id
                                && Some(request.as_str()) == response.id.as_deref()
                        })
                        .and_then(|(_, _, command)| command["type"].as_str().map(str::to_owned)),
                    _ => None,
                };
                crate::pi::agent::runtime::normalize_event(event, accepted.as_deref())
            })
            .collect();
        normalized.extend(std::mem::take(
            &mut self.trace.lock().unwrap().neutral_events,
        ));
        normalized
    }
}

/// All the moving parts a test needs to drive the backend and inspect it.
struct Harness {
    /// Keeps the isolated metadata/draft store and project root alive.
    _dir: tempfile::TempDir,
    backend: LocalBackend,
    worker: FixtureWorker,
    workspace: WorkspaceKey,
    project_root: PathBuf,
    /// The queued worker jobs, so a test can run the off-thread start/stop/poll
    /// work deterministically instead of spawning a real thread.
    jobs: JobQueue,
    trace: Arc<Mutex<RuntimeTrace>>,
}

/// Existing synchronous fixtures wait for saved discovery/hydration while keeping
/// every assertion intact. Held-worker controls use `inner` directly.
struct FixtureWorker {
    inner: LocalBackendWorker<FakeRuntime>,
    jobs: JobQueue,
}

impl std::ops::Deref for FixtureWorker {
    type Target = LocalBackendWorker<FakeRuntime>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::DerefMut for FixtureWorker {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl FixtureWorker {
    fn open_session(
        &mut self,
        key: minipi_api::identity::SessionKey,
    ) -> Result<minipi_api::CommandResult, minipi_api::BackendError> {
        let result = self.inner.open_session(key);
        self.settle_opening();
        result
    }
    fn settings(
        &mut self,
        key: minipi_api::identity::SessionKey,
        intent: minipi_api::commands::SettingsIntent,
    ) -> Result<minipi_api::CommandResult, minipi_api::BackendError> {
        let result = self.inner.settings(key, intent);
        self.settle_opening();
        result
    }
    fn run_once(&mut self) -> usize {
        let count = self.inner.run_once();
        self.settle_opening();
        count
    }
    fn settle_opening(&mut self) {
        let mut advanced = false;
        for _ in 0..8 {
            if !self.inner.has_opening_work() {
                if advanced {
                    loop {
                        let job = self.jobs.lock().unwrap().pop_front();
                        match job {
                            Some(job) => job(),
                            None => break,
                        }
                    }
                }
                return;
            }
            advanced = true;
            loop {
                let job = self.jobs.lock().unwrap().pop_front();
                match job {
                    Some(job) => job(),
                    None => break,
                }
            }
            self.inner.pump();
        }
        assert!(
            !self.inner.has_opening_work(),
            "fixture opening did not settle"
        );
    }
}

fn harness() -> Harness {
    harness_with_opening_executor(None)
}

#[test]
fn opening_executor_is_independent_and_accepts_both_completion_orders() {
    for reverse in [false, true] {
        let opening: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
        let queue = opening.clone();
        let mut h = harness_with_opening_executor(Some(WorkerSpawner::new(move |job| {
            queue.lock().unwrap().push_back(job);
        })));
        let key = h.session_key("independent-opening");
        h.saved_fixture("independent-opening");
        let request = h
            .backend
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
        let discovery = opening.lock().unwrap().pop_front().unwrap();
        std::thread::spawn(discovery).join().unwrap();
        h.worker.inner.pump();
        assert_eq!(opening.lock().unwrap().len(), 2);
        for _ in 0..2 {
            let job = if reverse {
                opening.lock().unwrap().pop_back()
            } else {
                opening.lock().unwrap().pop_front()
            }
            .unwrap();
            std::thread::spawn(job).join().unwrap();
            h.worker.inner.pump();
        }
        assert!(opening.lock().unwrap().is_empty());
        assert!(matches!(
            request.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let query = h
            .backend
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = query.try_poll().unwrap()
        else {
            panic!("actual session observation")
        };
        assert!(!snapshot.settings.catalog_loading);
        assert!(snapshot.settings.models.is_empty());
        assert!(
            h.worker.state.sessions[&key.session]
                .settings
                .catalog_loaded
        );
        assert!(
            !h.worker.state.sessions[&key.session]
                .conversation()
                .timeline
                .is_empty()
        );
        assert!(snapshot.generation.is_none());
        h.worker
            .state
            .runtime
            .ensure_runtime(&key.session, Default::default())
            .unwrap();
        assert!(opening.lock().unwrap().is_empty());
        assert!(!h.jobs.lock().unwrap().is_empty());
        h.run_jobs();
        h.worker.inner.pump();
        assert!(h.worker.state.sessions[&key.session].has_runtime());
        assert!(opening.lock().unwrap().is_empty());
    }
}

fn harness_with_opening_executor(opening: Option<WorkerSpawner>) -> Harness {
    harness_with_executors(opening, None)
}

#[test]
fn discovery_executor_separates_saved_history_and_catalog_jobs() {
    let opening: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let discovery: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let o = opening.clone();
    let d = discovery.clone();
    let mut h = harness_with_executors(
        Some(WorkerSpawner::new(move |job| {
            o.lock().unwrap().push_back(job)
        })),
        Some(WorkerSpawner::new(move |job| {
            d.lock().unwrap().push_back(job)
        })),
    );
    h.saved_fixture("discovered-a");
    let key = h.session_key("discovered-a");
    let request = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert_eq!(discovery.lock().unwrap().len(), 1);
    assert!(opening.lock().unwrap().is_empty());
    assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
    std::thread::spawn(discovery.lock().unwrap().pop_front().unwrap())
        .join()
        .unwrap();
    h.worker.inner.pump();
    assert!(discovery.lock().unwrap().is_empty());
    assert_eq!(opening.lock().unwrap().len(), 2);
    while let Some(job) = opening.lock().unwrap().pop_back() {
        std::thread::spawn(job).join().unwrap();
        h.worker.inner.pump();
    }
    assert!(matches!(
        request.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let snapshot = public_snapshot(&mut h, &key);
    assert!(snapshot.generation.is_none());
    assert!(snapshot.settings.catalog_loaded);
    assert!(!snapshot.conversation.timeline.is_empty());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

fn harness_with_executors(
    opening: Option<WorkerSpawner>,
    discovery: Option<WorkerSpawner>,
) -> Harness {
    harness_with_preview_policy(opening, discovery, None)
}

fn harness_with_preview_policy(
    opening: Option<WorkerSpawner>,
    discovery: Option<WorkerSpawner>,
    preview: Option<crate::sessions::service::HistoryPreviewPolicy>,
) -> Harness {
    harness_with_catalog_policy(opening, discovery, preview, None)
}

fn harness_with_catalog_policy(
    opening: Option<WorkerSpawner>,
    discovery: Option<WorkerSpawner>,
    preview: Option<crate::sessions::service::HistoryPreviewPolicy>,
    catalog: Option<Arc<dyn minipi_agent_protocol::AgentCatalog>>,
) -> Harness {
    harness_with_agent_policy(
        opening,
        discovery,
        preview,
        catalog,
        Arc::new(minipi_pi::agent::PiAgent),
    )
}

fn harness_with_agent_policy(
    opening: Option<WorkerSpawner>,
    discovery: Option<WorkerSpawner>,
    preview: Option<crate::sessions::service::HistoryPreviewPolicy>,
    catalog: Option<Arc<dyn minipi_agent_protocol::AgentCatalog>>,
    profile: Arc<dyn minipi_agent_protocol::AgentProfile>,
) -> Harness {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let session_root = dir.path().join("sessions");
    fs::create_dir_all(&session_root).unwrap();

    let metadata_path = dir.path().join("ui-metadata.json");
    let metadata = UiMetadataStore::new(&metadata_path);
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let backend_id = BackendId::parse("local-test").unwrap();

    // Real durable registry; register one project + workspace through the
    // production adapter so the backend resolves a genuine workspace root.
    let registry = WorkspaceRegistryAdapter::migrate_and_open(
        &metadata,
        &drafts,
        "gen-one",
        backend_id.clone(),
    )
    .unwrap();
    let minipi_api::commands::CommandResult::ProjectRegistered(project) = registry
        .register_project(project_root.clone(), "Project".into(), None)
        .unwrap()
    else {
        panic!("expected a registered project");
    };
    let workspace_id = WorkspaceId::parse("ws-main").unwrap();
    registry
        .register_workspace(WorkspaceDefinition {
            id: workspace_id.clone(),
            project_id: project.id.clone(),
            name: "Main".into(),
            session_ids: vec![],
        })
        .unwrap();

    let workspace = WorkspaceKey {
        backend: backend_id.clone(),
        workspace: workspace_id,
    };
    let service = super::allocate_service_id(backend_id.clone());
    let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let trace = Arc::new(Mutex::new(RuntimeTrace::default()));
    let runtime = RuntimeService::with_runtime(
        service,
        FakeRuntime {
            trace: trace.clone(),
            ..Default::default()
        },
        WorkerSpawner::queued(Arc::clone(&jobs)),
        session_root.clone(),
    );
    let runtime = match opening {
        Some(executor) => runtime.with_opening_executor(executor),
        None => runtime,
    };
    let runtime = match discovery {
        Some(executor) => runtime.with_discovery_executor(executor),
        None => runtime,
    };
    let runtime = match preview {
        Some(policy) => runtime.with_history_preview_policy(policy),
        None => runtime,
    };

    let runtime = match catalog.clone() {
        Some(catalog) => runtime.with_agent_catalog(catalog),
        None => runtime,
    }
    .with_agent_profile(Some(profile));
    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(project.id.as_path(), workspace.workspace.clone())
            .expect("workspace service"),
        workspace.clone(),
    );

    let config = LocalBackendConfig {
        backend_id: workspace.backend.clone(),
        workspace: workspace.clone(),
        offline_reader: std::sync::Arc::new(|root: &Path| {
            // Deterministic test catalog: one model with two levels, no
            // virtual routing. It never consults a developer SDK store.
            let _ = root;
            Ok(read_test_offline_settings())
        }),
        capabilities: minipi_api::Capabilities {
            sessions: true,
            settings: true,
            extensions: true,
            files: true,
            file_save: true,
            workspace_registry: true,
            request_capacity: std::num::NonZeroUsize::new(REQUEST_CAPACITY).unwrap(),
            subscription_capacity: std::num::NonZeroUsize::new(256).unwrap(),
            lifetime: minipi_api::LocalLifetimePolicy::desktop(),
        },
    };
    let mut config = config;
    if let Some(catalog) = catalog {
        config.offline_reader = Arc::new(move |workspace| {
            catalog
                .model_catalog(workspace)
                .map_err(|error| error.to_string())
        });
    }
    let (backend, worker) = LocalBackend::new(config, runtime, files, registry);
    Harness {
        _dir: dir,
        backend,
        worker: FixtureWorker {
            inner: worker,
            jobs: jobs.clone(),
        },
        workspace,
        project_root,
        jobs,
        trace,
    }
}

#[test]
fn discovery_executor_two_saved_sessions_own_four_opening_jobs_without_effects() {
    let opening: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let discovery: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let o = opening.clone();
    let d = discovery.clone();
    let mut h = harness_with_executors(
        Some(WorkerSpawner::new(move |job| {
            o.lock().unwrap().push_back(job)
        })),
        Some(WorkerSpawner::new(move |job| {
            d.lock().unwrap().push_back(job)
        })),
    );
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = reads.clone();
    h.worker.state.offline_reader = Arc::new(move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(local_catalog("a"))
    });
    let fixtures = [h.saved_fixture("four-a"), h.saved_fixture("four-b")];
    let keys = [h.session_key("four-a"), h.session_key("four-b")];
    let directory = h._dir.path().join("sessions");
    let fixture_root = h._dir.path().to_path_buf();
    assert!(directory.is_dir());
    let mut before: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    before.sort();
    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert_eq!(discovery.lock().unwrap().len(), 1);
    let mut requests = Vec::new();
    for (key, (path, _)) in keys.iter().zip(&fixtures) {
        requests.push(
            h.backend
                .command(Command::OpenSessionAt {
                    session: key.clone(),
                    source: minipi_api::commands::SessionOpenSource::SavedFile(path.clone()),
                    workspace_root: h.project_root.clone(),
                })
                .unwrap(),
        );
    }
    let ids: Vec<_> = requests
        .iter()
        .map(|request| request.id().clone())
        .collect();
    assert_ne!(ids[0], ids[1]);
    h.worker.inner.run_once();
    assert_eq!(opening.lock().unwrap().len(), 4);
    assert_eq!(discovery.lock().unwrap().len(), 1);
    assert!(matches!(discover.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 0);
    for index in [3, 1, 1, 0] {
        let job = opening.lock().unwrap().remove(index).unwrap();
        std::thread::spawn(job).join().unwrap();
        h.worker.inner.pump();
    }
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert!(opening.lock().unwrap().is_empty());
    std::thread::spawn(discovery.lock().unwrap().pop_front().unwrap())
        .join()
        .unwrap();
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(QueryResult::Sessions(records))) = discover.try_poll().unwrap()
    else {
        panic!("actual discovery result")
    };
    assert_eq!(records.len(), 2);
    for ((request, id), (key, (path, bytes))) in
        requests.iter().zip(ids).zip(keys.iter().zip(&fixtures))
    {
        assert_eq!(request.id(), &id);
        assert!(matches!(
            request.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let snapshot = public_snapshot(&mut h, key);
        assert_eq!(snapshot.key, *key);
        assert_eq!(snapshot.summary.session_file.as_ref(), Some(path));
        assert!(snapshot.generation.is_none());
        assert!(snapshot.settings.catalog_loaded);
        assert_eq!(snapshot.settings.models.len(), 2);
        assert!(!snapshot.conversation.timeline.is_empty());
        let raw: Vec<serde_json::Value> = std::str::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        use minipi_domain::session::conversation::{
            MarkerKind, TimelineItem, TimelineMarker, TimelineSource, UnknownTimelineItem,
        };
        let expected = vec![
            TimelineItem::Marker(TimelineMarker {
                id: "model:model".into(),
                kind: MarkerKind::ModelChange,
                title: "Model changed".into(),
                detail: Some("p / a".into()),
                state: None,
                raw: Some(raw[1].clone()),
                source: TimelineSource::History,
            }),
            TimelineItem::Marker(TimelineMarker {
                id: "thinking:thinking".into(),
                kind: MarkerKind::ThinkingLevelChange,
                title: "Thinking level changed".into(),
                detail: Some("low".into()),
                state: None,
                raw: Some(raw[2].clone()),
                source: TimelineSource::History,
            }),
            TimelineItem::HistoryMessage({
                let mut message = crate::pi::protocol::normalize_message(
                    serde_json::json!({"role":"user","content":"First exact message\nnext line"}),
                );
                message.source_entry_id = Some("user".into());
                message
            }),
            TimelineItem::Marker(TimelineMarker {
                id: "discarded:model".into(),
                kind: MarkerKind::ModelChange,
                title: "Model changed".into(),
                detail: Some("p / b".into()),
                state: None,
                raw: Some(raw[4].clone()),
                source: TimelineSource::History,
            }),
            TimelineItem::Unknown(UnknownTimelineItem {
                source_entry_id: Some("future".into()),
                label: "Unknown entry: future-kind".into(),
                raw: raw[7].clone(),
                source: TimelineSource::History,
            }),
            TimelineItem::Marker(TimelineMarker {
                id: "tail:thinking".into(),
                kind: MarkerKind::ThinkingLevelChange,
                title: "Thinking level changed".into(),
                detail: Some("high".into()),
                state: None,
                raw: Some(raw[8].clone()),
                source: TimelineSource::History,
            }),
        ];
        assert_eq!(snapshot.conversation.timeline, expected);
        assert_eq!(fs::read(path).unwrap(), *bytes);
    }
    let mut after: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    after.sort();
    assert_eq!(before, after);
    assert!(discovery.lock().unwrap().is_empty());
    let adapter = h.worker.state.runtime.test_runtime();
    let runtime = adapter.lock().unwrap();
    assert_eq!(runtime.start_calls, 0);
    assert!(runtime.stop_calls.is_empty());
    assert!(runtime.running.is_empty());
    assert!(h.trace.lock().unwrap().commands.is_empty());
    drop(runtime);
    drop(adapter);
    drop(requests);
    drop(discover);
    drop(h);
    drop(opening);
    drop(discovery);
    assert!(!directory.exists());
    assert!(!fixture_root.exists());
}

impl Harness {
    fn run_held_job(&self, index: usize) {
        let job = self
            .jobs
            .lock()
            .unwrap()
            .remove(index)
            .expect("held production job");
        job();
    }

    fn saved_fixture(&self, id: &str) -> (PathBuf, Vec<u8>) {
        let path = self
            ._dir
            .path()
            .join("sessions")
            .join(format!("different-filename-{id}.jsonl"));
        let records = [
            serde_json::json!({"type":"session","version":3,"id":id,"cwd":self.project_root}),
            serde_json::json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"}),
            serde_json::json!({"type":"thinking_level_change","id":"thinking","parentId":"model","thinkingLevel":"low"}),
            serde_json::json!({"type":"message","id":"user","parentId":"thinking","message":{"role":"user","content":"First exact message\nnext line"}}),
            serde_json::json!({"type":"model_change","id":"discarded","parentId":"user","provider":"p","modelId":"b"}),
            serde_json::json!({"type":"custom","id":"hidden","parentId":"user","customType":"private","data":{"bytes":"retained"}}),
            serde_json::json!({"type":"session_info","id":"title","parentId":"hidden","name":"  Exact saved title  "}),
            serde_json::json!({"type":"future-kind","id":"future","parentId":"title","payload":[1,{"unknown":true}]}),
            serde_json::json!({"type":"thinking_level_change","id":"tail","parentId":"future","thinkingLevel":"high"}),
        ];
        let bytes = records
            .iter()
            .map(|record| format!("{record}\n"))
            .collect::<String>()
            .into_bytes();
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    }

    fn held_saved_open(
        &mut self,
        key: &minipi_api::identity::SessionKey,
    ) -> minipi_api::RequestHandle<minipi_api::CommandResult> {
        let handle = self
            .backend
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap();
        self.worker.inner.run_once();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        assert!(!self.worker.state.sessions.contains_key(&key.session));
        self.run_held_job(0); // configured discovery
        self.worker.inner.pump();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        handle
    }

    fn issued(&self, kind: &str) -> String {
        self.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .rev()
            .find(|(_, _, command)| command["type"] == kind)
            .expect("issued command")
            .1
            .clone()
    }

    fn command_count(&self, kind: &str) -> usize {
        self.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, c)| c["type"] == kind)
            .count()
    }

    fn reply(
        &mut self,
        key: &minipi_api::identity::SessionKey,
        generation: u64,
        request: &str,
        success: bool,
        data: Option<serde_json::Value>,
    ) {
        let mut raw = serde_json::json!({"type":"response","id":request,"success":success});
        if let Some(data) = data {
            raw["data"] = data;
        }
        if !success {
            raw["error"] = "fixture rejection".into();
        }
        self.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: key.session.clone(),
            generation,
            kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                raw,
            )),
        });
        self.drain_runtime();
    }

    fn drain_runtime(&mut self) {
        for _ in 0..4 {
            self.worker.pump();
            self.run_jobs();
        }
        self.worker.pump();
    }

    fn settings_snapshot(
        &mut self,
        key: &minipi_api::identity::SessionKey,
    ) -> minipi_api::snapshots::SettingsSnapshot {
        let minipi_api::QueryResult::Settings(settings) =
            self.worker.session_settings(key.clone()).unwrap()
        else {
            panic!("settings query");
        };
        *settings
    }

    fn thinking_setter(&mut self, key: &minipi_api::identity::SessionKey) -> String {
        let handle = self
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Thinking(
                    minipi_api::commands::ThinkingChoice("high".into()),
                ),
            })
            .unwrap();
        self.worker.run_once();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        self.issued("set_thinking_level")
    }
    fn settle_attached_settings(&mut self, key: &minipi_api::identity::SessionKey) {
        let generation = self.worker.attached_generation(key).unwrap();
        let state = self.issued("get_state");
        self.reply(
            key,
            generation,
            &state,
            true,
            Some(effective_state(key, "high")),
        );
        let levels = self.issued("get_available_thinking_levels");
        self.reply(
            key,
            generation,
            &levels,
            true,
            Some(serde_json::json!({"levels":["off","low","high"]})),
        );
        let history = self.issued("get_entries");
        self.reply(
            key,
            generation,
            &history,
            true,
            Some(serde_json::json!({"entries":[],"leafId":null})),
        );
        assert!(!self.settings_snapshot(key).pending);
    }
    fn session_key(&self, id: &str) -> minipi_api::identity::SessionKey {
        minipi_api::identity::SessionKey {
            workspace: self.workspace.clone(),
            session: SessionId::new(id),
        }
    }

    /// Runs every currently-queued worker job to completion. Production spawns
    /// one OS thread per job; tests run them inline so the start/stop/poll path
    /// is deterministic.
    fn run_jobs(&self) {
        loop {
            let job = self.jobs.lock().expect("job queue").pop_front();
            match job {
                Some(job) => job(),
                None => break,
            }
        }
    }

    /// Drives the backend until the runtime attaches a generation for `id`: run
    /// queued start jobs, then pump the service so the start outcome attaches.
    fn settle_start(&mut self, id: &SessionId) {
        let key = self.session_key(&id.0);
        for _ in 0..8 {
            self.run_jobs();
            self.worker.pump();
            if self.worker.attached_generation(&key).is_some() {
                return;
            }
        }
    }

    /// Replaces the offline catalog reader for the failure path.
    fn set_offline_reader(&mut self, reader: minipi_agent_protocol::ModelCatalogReader) {
        self.worker.set_offline_reader(reader);
    }
}

#[test]
fn saved_opening_hydrates_exact_path_title_raw_entries_and_cursor_without_pi() {
    let mut h = harness();
    let key = h.session_key("header-identity");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let open = h.held_saved_open(&key);
    drop(open);
    drop(bootstrap);
    let query = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(query.try_poll().unwrap(), RequestPoll::Pending));
    h.run_held_job(1); // saved history, after the poll scheduled by pump
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::History(batch))) = query.try_poll().unwrap()
    else {
        panic!("retained full history");
    };
    assert_eq!(batch.entries.len(), 8);
    assert_eq!(batch.leaf_id.as_deref(), Some("tail"));
    assert_eq!(
        batch.entries[6].meta.raw["payload"],
        serde_json::json!([1,{"unknown":true}])
    );
    let resource = &h.worker.state.sessions[&key.session];
    assert_eq!(resource.summary().session_file.as_ref(), Some(&path));
    assert_eq!(
        resource.summary().workspace_root,
        h.project_root.canonicalize().unwrap()
    );
    assert_eq!(
        resource.summary().name.as_deref(),
        Some("Exact saved title")
    );
    assert_eq!(
        resource.summary().first_message.as_deref(),
        Some("First exact message next line")
    );
    assert_eq!(
        resource.conversation().last_entry_id.as_deref(),
        Some("tail")
    );
    assert_eq!(
        resource
            .settings
            .recorded
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id,
        "a"
    );
    assert_eq!(
        resource
            .settings
            .recorded
            .as_ref()
            .unwrap()
            .thinking
            .as_ref()
            .unwrap()
            .as_str(),
        "high"
    );
    assert_eq!(resource.conversation().hidden_history_entries.len(), 2);
    let minipi_api::QueryResult::History(incremental) = h
        .worker
        .session_history(key.clone(), Some("user".into()))
        .unwrap()
    else {
        panic!("incremental history");
    };
    assert_eq!(
        incremental
            .entries
            .iter()
            .filter_map(|entry| entry.meta.id.as_deref())
            .collect::<Vec<_>>(),
        ["discarded", "hidden", "title", "future", "tail"]
    );
    assert_eq!(incremental.leaf_id, batch.leaf_id);
    let error = h
        .worker
        .session_history(key.clone(), Some("missing".into()))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Rejected);
    assert_eq!(
        error.detail,
        "History cursor is unavailable; request full history"
    );
    assert_eq!(
        error.resource,
        Some(Box::new(minipi_api::identity::ResourceKey::Session(
            key.clone()
        )))
    );
    let minipi_api::QueryResult::History(empty) = h
        .worker
        .session_history(key.clone(), Some("tail".into()))
        .unwrap()
    else {
        panic!("tail query");
    };
    assert!(empty.entries.is_empty());
    assert_eq!(empty.leaf_id.as_deref(), Some("tail"));
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .apply_history_batch(batch.clone(), crate::domain::HistoryApplyMode::Incremental);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .history_entries
            .len(),
        8
    );
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .leaf_id = Some("user".into());
    let minipi_api::QueryResult::History(branch) = h
        .worker
        .session_history(key.clone(), Some("future".into()))
        .unwrap()
    else {
        panic!("branch query");
    };
    assert_eq!(branch.entries[0].meta.id.as_deref(), Some("tail"));
    assert_eq!(branch.leaf_id.as_deref(), Some("user"));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("tail")
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
    assert!(h.worker.attached_generation(&key).is_none());
}

#[test]
fn saved_history_and_catalog_settle_in_either_order_without_default_flash() {
    for catalog_first in [true, false] {
        let mut h = harness();
        let key = h.session_key("orders");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
        let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
        h.held_saved_open(&key);
        let history = h.jobs.lock().unwrap().remove(1).unwrap();
        let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
        if catalog_first {
            catalog();
            h.worker.inner.pump();
            assert!(h.settings_snapshot(&key).local.is_none());
            history();
        } else {
            history();
            h.worker.inner.pump();
            assert!(h.settings_snapshot(&key).local.is_none());
            assert!(
                h.worker.state.sessions[&key.session]
                    .settings
                    .catalog_loading
            );
            catalog();
        }
        h.worker.inner.pump();
        let settings = h.settings_snapshot(&key);
        assert_eq!(
            settings.local.as_ref().unwrap().model.as_ref().unwrap().id,
            "a"
        );
        assert_eq!(
            settings
                .local
                .as_ref()
                .unwrap()
                .thinking
                .as_ref()
                .unwrap()
                .0,
            "high"
        );
        assert!(settings.confirmed_lease.is_none());
        let mut last_event = None;
        while let minipi_api::events::SubscriptionPoll::Event(event) =
            bootstrap.subscription.try_poll().unwrap()
        {
            if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
                last_event = Some(snapshot);
            }
        }
        let last_event = last_event.expect("opening published final projection");
        assert_eq!(last_event.key, key);
        assert_eq!(last_event.generation, None);
        assert_eq!(
            last_event.conversation.last_entry_id.as_deref(),
            Some("tail")
        );
        assert_eq!(
            format!("{:?}", last_event.settings),
            format!("{settings:?}")
        );
        let snapshot = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        assert_eq!(
            format!("{:?}", snapshot.sessions[0].settings),
            format!("{settings:?}")
        );
        assert!(
            h.worker.state.sessions[&key.session]
                .settings
                .operation
                .is_none()
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        assert!(h.trace.lock().unwrap().commands.is_empty());
    }
}

#[test]
fn held_discovery_rejects_closed_incarnation_and_saved_tabs_hydrate_independently() {
    let mut h = harness();
    let a = h.session_key("saved-a");
    let b = h.session_key("saved-b");
    let (path_a, bytes_a) = h.saved_fixture(&a.session.0);
    let (path_b, bytes_b) = h.saved_fixture(&b.session.0);
    let old = h
        .backend
        .command(Command::OpenSession { session: a.clone() })
        .unwrap();
    let open_a = h
        .backend
        .command(Command::OpenSession { session: a.clone() })
        .unwrap();
    let open_b = h
        .backend
        .command(Command::OpenSession { session: b.clone() })
        .unwrap();
    h.worker.inner.run_once();
    let old_discovery = h.jobs.lock().unwrap().pop_front().unwrap();
    h.run_held_job(0);
    h.run_held_job(0);
    h.worker.inner.pump();
    assert!(matches!(
        open_a.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(matches!(
        open_b.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let minipi_api::CommandResult::SessionClosePrepared { token, .. } =
        h.worker.prepare_session_close(a.clone()).unwrap()
    else {
        panic!("close");
    };
    h.worker.commit_session_close(token).unwrap();
    let reopen = h
        .backend
        .command(Command::OpenSession { session: a.clone() })
        .unwrap();
    h.worker.inner.run_once();
    let new_discovery = h.jobs.lock().unwrap().pop_back().unwrap();
    new_discovery();
    h.worker.inner.pump();
    assert!(matches!(
        reopen.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    old_discovery();
    h.worker.inner.pump();
    assert!(
        matches!(old.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected)
    );
    h.worker.settle_opening();
    for key in [&a, &b] {
        let resource = &h.worker.state.sessions[&key.session];
        assert_eq!(resource.conversation().history_entries.len(), 8);
        assert_eq!(
            resource.conversation().last_entry_id.as_deref(),
            Some("tail")
        );
        assert_eq!(
            resource
                .settings
                .recorded
                .as_ref()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .id,
            "a"
        );
        assert!(h.worker.attached_generation(key).is_none());
    }
    assert_eq!(fs::read(path_a).unwrap(), bytes_a);
    assert_eq!(fs::read(path_b).unwrap(), bytes_b);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn saved_history_failure_retains_pending_catalog_and_exact_source() {
    for failure in ["missing", "header", "cycle", "ancestor", "read"] {
        let mut h = harness();
        let key = h.session_key("read-errors");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
        h.held_saved_open(&key);
        let history = h.jobs.lock().unwrap().remove(1).unwrap();
        let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
        match failure {
            "missing" => fs::remove_file(&path).unwrap(),
            "header" => fs::write(
                &path,
                String::from_utf8(bytes.clone()).unwrap().replacen(
                    "read-errors",
                    "wrong-header",
                    1,
                ),
            )
            .unwrap(),
            "cycle" => fs::write(
                &path,
                String::from_utf8(bytes.clone())
                    .unwrap()
                    .replace("\"parentId\":\"future\"", "\"parentId\":\"tail\""),
            )
            .unwrap(),
            "ancestor" => fs::write(
                &path,
                String::from_utf8(bytes.clone())
                    .unwrap()
                    .replace("\"parentId\":\"future\"", "\"parentId\":\"absent\""),
            )
            .unwrap(),
            "read" => fs::write(
                &path,
                format!(
                    "{}invalid-json\n",
                    String::from_utf8(bytes.clone()).unwrap()
                ),
            )
            .unwrap(),
            _ => unreachable!(),
        }
        let failed_bytes = fs::read(&path).ok();
        history();
        h.worker.inner.pump();
        let resource = &h.worker.state.sessions[&key.session];
        assert!(resource.settings.catalog_loading);
        assert!(resource.settings.operation.is_some());
        assert!(resource.conversation().history_entries.is_empty());
        let error = h.worker.session_history(key.clone(), None).unwrap_err();
        assert_eq!(error.code, ErrorCode::ReadFailed);
        assert!(error.resource.is_some());
        catalog();
        h.worker.inner.pump();
        let resource = &h.worker.state.sessions[&key.session];
        assert!(resource.settings.catalog_loaded);
        assert!(!resource.settings.catalog_loading);
        assert!(resource.settings.local.is_none());
        assert!(resource.settings.failure.is_some());
        assert_eq!(fs::read(&path).ok(), failed_bytes);
        fs::write(&path, &bytes).unwrap();
        let retry = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Retry,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            retry.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(h.worker.session_history(key.clone(), None).is_ok());
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        assert!(h.trace.lock().unwrap().commands.is_empty());
    }
}

#[test]
fn saved_catalog_supersession_and_explicit_choice_reject_old_defaults() {
    let mut h = harness();
    let key = h.session_key("superseded");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("b")));
    h.held_saved_open(&key);
    let history = h.jobs.lock().unwrap().remove(1).unwrap();
    let old_catalog = h.jobs.lock().unwrap().remove(1).unwrap();
    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(refresh.try_poll().unwrap(), RequestPoll::Pending));
    let new_catalog = h.jobs.lock().unwrap().pop_back().unwrap();
    new_catalog();
    h.worker.inner.pump();
    assert!(matches!(
        refresh.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(h.settings_snapshot(&key).local.is_none());
    h.worker
        .inner
        .settings(
            key.clone(),
            minipi_api::commands::SettingsIntent::Model(minipi_api::commands::ModelChoice {
                provider: "p".into(),
                id: "b".into(),
            }),
        )
        .unwrap();
    let explicit = h.settings_snapshot(&key);
    old_catalog();
    h.worker.inner.pump();
    assert_eq!(
        format!("{:?}", h.settings_snapshot(&key)),
        format!("{explicit:?}")
    );
    history();
    h.worker.inner.pump();
    assert_eq!(
        h.settings_snapshot(&key).local.unwrap().model.unwrap().id,
        "b"
    );
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .local_explicit
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .recorded
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id,
        "a"
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn saved_completion_rejects_reopened_identity_and_advanced_history() {
    for reopen in [true, false] {
        let mut h = harness();
        let key = h.session_key("stale-opening");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.held_saved_open(&key);
        let history = h.jobs.lock().unwrap().remove(1).unwrap();
        let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
        let query = h
            .backend
            .query(Query::History {
                session: key.clone(),
                since: None,
            })
            .unwrap();
        h.worker.inner.run_once();
        if reopen {
            let minipi_api::CommandResult::SessionClosePrepared { token, .. } =
                h.worker.prepare_session_close(key.clone()).unwrap()
            else {
                panic!("close preparation");
            };
            h.worker.commit_session_close(token).unwrap();
            fs::write(
                &path,
                String::from_utf8(bytes.clone())
                    .unwrap()
                    .replace("Exact saved title", "New saved title"),
            )
            .unwrap();
            let new_open = h
                .backend
                .command(Command::OpenSession {
                    session: key.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            // The discovery job follows the earlier empty poll.
            h.run_held_job(1);
            h.worker.inner.pump();
            assert!(matches!(
                new_open.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            history();
            catalog();
            h.worker.inner.pump();
            assert!(
                h.worker.state.sessions[&key.session]
                    .conversation()
                    .history_entries
                    .is_empty()
            );
            assert!(matches!(
                query.try_poll().unwrap(),
                RequestPoll::Ready(Err(_))
            ));
            h.worker.settle_opening();
            assert_eq!(
                h.worker.state.sessions[&key.session]
                    .summary()
                    .name
                    .as_deref(),
                Some("New saved title")
            );
            let conversation = h.worker.state.sessions[&key.session].conversation();
            let expected: Vec<serde_json::Value> = fs::read_to_string(&path)
                .unwrap()
                .lines()
                .skip(1)
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(
                conversation
                    .history_entries
                    .iter()
                    .map(|e| e.raw.clone())
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(conversation.last_entry_id.as_deref(), Some("tail"));
        } else {
            let batch = crate::pi::history::entry::decode_history_batch(
                serde_json::json!({"entries":[{"type":"future","id":"advanced","parentId":null}],"leafId":"advanced"}),
            );
            h.worker
                .state
                .sessions
                .get_mut(&key.session)
                .unwrap()
                .conversation_mut()
                .apply_history_batch(batch, crate::domain::HistoryApplyMode::Full);
            let revision = h.worker.state.sessions[&key.session]
                .transcript_revision()
                .sources;
            history();
            catalog();
            h.worker.inner.pump();
            assert_eq!(
                h.worker.state.sessions[&key.session]
                    .transcript_revision()
                    .sources,
                revision
            );
            assert_eq!(
                h.worker.state.sessions[&key.session]
                    .conversation()
                    .last_entry_id
                    .as_deref(),
                Some("advanced")
            );
            let conversation = h.worker.state.sessions[&key.session].conversation();
            assert_eq!(conversation.history_entries.len(), 1);
            assert_eq!(
                conversation.history_entries[0].raw,
                serde_json::json!({"type":"future","id":"advanced","parentId":null})
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert!(matches!(
                query.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
        }
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        assert!(h.trace.lock().unwrap().commands.is_empty());
    }
}

#[test]
fn saved_workers_cannot_replace_attached_confirmation_or_start_reservation() {
    for attach in [true, false] {
        let mut h = harness();
        let key = h.session_key("transition");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        h.held_saved_open(&key);
        let history = h.jobs.lock().unwrap().remove(1).unwrap();
        let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
        h.worker
            .state
            .runtime
            .ensure_runtime(&key.session, RecordedSelection::default())
            .unwrap();
        h.worker.inner.pump();
        if attach {
            h.settle_start(&key.session);
            let generation = h.worker.attached_generation(&key).unwrap();
            h.worker.refresh_attached_settings(&key).unwrap();
            let state = h.issued("get_state");
            h.reply(&key, generation, &state, true, Some(serde_json::json!({"sessionId":key.session.0,"model":{"provider":"p","id":"a","name":"A","reasoning":true},"thinkingLevel":"high"})));
            let levels = h.issued("get_available_thinking_levels");
            h.reply(
                &key,
                generation,
                &levels,
                true,
                Some(serde_json::json!({"levels":["low","high"]})),
            );
            let entries = h.issued("get_entries");
            h.reply(
                &key,
                generation,
                &entries,
                true,
                Some(serde_json::json!({"entries":[],"leafId":null})),
            );
            assert!(h.settings_snapshot(&key).confirmed_lease.is_some());
        }
        let before = format!("{:?}", h.settings_snapshot(&key));
        let revision = h.worker.state.sessions[&key.session]
            .transcript_revision()
            .sources;
        history();
        catalog();
        h.worker.inner.pump();
        assert_eq!(format!("{:?}", h.settings_snapshot(&key)), before);
        assert_eq!(
            h.worker.state.sessions[&key.session]
                .transcript_revision()
                .sources,
            revision
        );
        assert!(
            h.worker.state.sessions[&key.session]
                .conversation()
                .history_entries
                .is_empty()
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(h.command_count("set_model"), 0);
        assert_eq!(h.command_count("set_thinking_level"), 0);
        assert_eq!(h.command_count("set_session_name"), 0);
    }
}

#[test]
fn saved_titles_and_virtual_continuation_use_reader_and_catalog_facts() {
    for title in [
        None,
        Some("Generated first message"),
        Some("Explicit exact title"),
    ] {
        for virtual_registered in [false, true] {
            let mut h = harness();
            let key = h.session_key("titles-and-routing");
            let path = h
                ._dir
                .path()
                .join("sessions/unrelated-title-filename.jsonl");
            let mut records = vec![
                serde_json::json!({"type":"session","version":3,"id":key.session.0,"cwd":h.project_root}),
            ];
            if title.is_some() {
                records.push(serde_json::json!({"type":"model_change","id":"marker","parentId":null,"provider":"p","modelId":"a"}));
                records.push(serde_json::json!({"type":"message","id":"user","parentId":"marker","message":{"role":"user","content":"Generated first message"}}));
                records.push(serde_json::json!({"type":"message","id":"answer","parentId":"user","message":{"role":"assistant","api":"physical","provider":"p","model":"b","content":"Exact answer"}}));
                if title == Some("Explicit exact title") {
                    records.push(serde_json::json!({"type":"session_info","id":"title","parentId":"answer","name":"Explicit exact title"}));
                }
            }
            let bytes = records
                .iter()
                .map(|record| format!("{record}\n"))
                .collect::<String>()
                .into_bytes();
            fs::write(&path, &bytes).unwrap();
            let mut catalog = local_catalog("a");
            catalog.capabilities[0].virtual_model = virtual_registered;
            h.worker.state.offline_reader = Arc::new(move |_| Ok(catalog.clone()));
            let open = h
                .backend
                .command(Command::OpenSession {
                    session: key.clone(),
                })
                .unwrap();
            h.worker.run_once();
            assert!(matches!(
                open.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            let resource = &h.worker.state.sessions[&key.session];
            assert_eq!(
                resource.summary().display_name_or("Unnamed"),
                title.unwrap_or("Unnamed")
            );
            let local = resource.settings.local.as_ref().unwrap();
            assert_eq!(
                local.model.as_ref().unwrap().id,
                if title.is_none() || virtual_registered {
                    "a"
                } else {
                    "b"
                }
            );
            assert_eq!(
                local.thinking_level.as_ref().unwrap().as_str(),
                if title.is_none() {
                    "high"
                } else if virtual_registered {
                    "low"
                } else {
                    "off"
                }
            );
            assert_eq!(fs::read(path).unwrap(), bytes);
            assert_eq!(h.trace.lock().unwrap().start_calls, 0);
            assert!(h.trace.lock().unwrap().commands.is_empty());
        }
    }
}

#[test]
fn saved_discovery_and_workspace_transition_never_reopen_a_closed_tab() {
    let mut h = harness();
    let key = h.session_key("catalog-only");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let discovery = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        discovery.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    h.run_held_job(0);
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discovery.try_poll().unwrap()
    else {
        panic!("discovered summary");
    };
    assert_eq!(records[0].key, key);
    assert_eq!(records[0].summary.session_file.as_ref(), Some(&path));
    assert!(h.worker.state.sessions.is_empty());
    assert!(h.worker.state.runtime.generation(&key.session).is_none());
    // Drain the scheduled empty poll before holding the next discovery.
    h.run_jobs();
    h.held_saved_open(&key);
    let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
    let history = h.jobs.lock().unwrap().pop_back().unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .prepare_workspace_switch(42)
        .unwrap();
    h.worker.inner.pump();
    history();
    catalog();
    h.worker.inner.pump();
    assert!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .history_entries
            .is_empty()
    );
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .cancel_workspace_switch(42)
        .unwrap();
    let minipi_api::CommandResult::SessionClosePrepared { token, .. } =
        h.worker.prepare_session_close(key.clone()).unwrap()
    else {
        panic!("close");
    };
    h.worker.commit_session_close(token).unwrap();
    let discovery = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        discovery.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(!h.worker.state.sessions.contains_key(&key.session));
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn saved_retry_waits_for_current_catalog_in_both_orders_and_preserves_explicit_choices() {
    for history_first in [true, false] {
        for catalog_failure in [true, false] {
            for explicit in [true, false] {
                let mut h = harness();
                let key = h.session_key("refreshed-defaults");
                let path = h._dir.path().join("sessions/refresh.jsonl");
                let header = serde_json::json!({"type":"session","version":3,"id":key.session.0,"cwd":h.project_root});
                fs::write(&path, format!("{header}\ninvalid-json\n")).unwrap();
                h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
                let open = h
                    .backend
                    .command(Command::OpenSession {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.run_once();
                assert!(matches!(
                    open.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                assert!(h.settings_snapshot(&key).local.is_none());
                assert!(
                    h.worker.state.sessions[&key.session]
                        .settings
                        .local_default
                        .is_some()
                );
                if explicit {
                    h.worker
                        .inner
                        .settings(
                            key.clone(),
                            minipi_api::commands::SettingsIntent::Model(
                                minipi_api::commands::ModelChoice {
                                    provider: "p".into(),
                                    id: "a".into(),
                                },
                            ),
                        )
                        .unwrap();
                    h.worker
                        .inner
                        .settings(
                            key.clone(),
                            minipi_api::commands::SettingsIntent::Thinking(
                                minipi_api::commands::ThinkingChoice("low".into()),
                            ),
                        )
                        .unwrap();
                }
                let bytes = format!("{header}\n{}\n", serde_json::json!({"type":"message","id":"user","parentId":null,"message":{"role":"user","content":"Saved continuation without markers"}})).into_bytes();
                fs::write(&path, &bytes).unwrap();
                h.worker.state.offline_reader = Arc::new(move |_| {
                    if catalog_failure {
                        Err("current catalog failed".into())
                    } else {
                        Ok(local_catalog("b"))
                    }
                });
                let retry = h
                    .backend
                    .command(Command::Settings {
                        session: key.clone(),
                        intent: minipi_api::commands::SettingsIntent::Retry,
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(matches!(retry.try_poll().unwrap(), RequestPoll::Pending));
                let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
                let history = h.jobs.lock().unwrap().pop_back().unwrap();
                if history_first {
                    history();
                    h.worker.inner.pump();
                    assert!(
                        h.worker.state.sessions[&key.session]
                            .settings
                            .catalog_loading
                    );
                    if !explicit {
                        assert!(h.settings_snapshot(&key).local.is_none());
                    }
                    assert!(matches!(retry.try_poll().unwrap(), RequestPoll::Pending));
                    catalog();
                } else {
                    catalog();
                    h.worker.inner.pump();
                    if !explicit {
                        assert!(h.settings_snapshot(&key).local.is_none());
                    }
                    history();
                }
                h.worker.inner.pump();
                let settings = h.settings_snapshot(&key);
                assert!(
                    h.worker.state.sessions[&key.session]
                        .conversation()
                        .history_entries
                        .iter()
                        .any(|entry| entry.id.as_deref() == Some("user")),
                    "catalog failure must not invalidate the matching saved history"
                );
                if explicit {
                    let selection = settings.local.as_ref().unwrap();
                    assert_eq!(selection.model.as_ref().unwrap().id, "a");
                    assert_eq!(selection.thinking.as_ref().unwrap().0, "low");
                } else if catalog_failure {
                    assert!(settings.local.is_none());
                } else {
                    let selection = settings.local.as_ref().unwrap();
                    assert_eq!(selection.model.as_ref().unwrap().id, "b");
                    assert_eq!(selection.thinking.as_ref().unwrap().0, "off");
                }
                if catalog_failure {
                    assert!(
                        matches!(retry.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::ReadFailed)
                    );
                    assert_eq!(
                        h.worker.state.sessions[&key.session]
                            .conversation()
                            .timeline
                            .iter()
                            .filter(|item| matches!(item, crate::domain::TimelineItem::Diagnostic { message, .. } if message == "current catalog failed"))
                            .count(),
                        1,
                        "the deferred catalog diagnostic is retained exactly once"
                    );
                    assert_eq!(
                        settings.failure.as_ref().unwrap().detail,
                        "current catalog failed"
                    );
                } else {
                    assert!(matches!(
                        retry.try_poll().unwrap(),
                        RequestPoll::Ready(Ok(_))
                    ));
                    assert!(settings.failure.is_none());
                }
                assert_eq!(fs::read(path).unwrap(), bytes);
                assert_eq!(h.trace.lock().unwrap().start_calls, 0);
                assert!(h.trace.lock().unwrap().commands.is_empty());
            }
        }
    }
}

#[test]
fn catalog_retry_preserves_deferred_diagnostics_while_original_history_is_pending() {
    for history_first in [true, false] {
        for history_failure in [true, false] {
            for catalog_failure in [true, false] {
                let mut h = harness();
                let key = h.session_key("pending-history-retry");
                let path = h._dir.path().join("sessions/pending-retry.jsonl");
                let header = serde_json::json!({"type":"session","version":3,"id":key.session.0,"cwd":h.project_root});
                let record = if history_failure {
                    "invalid-json".to_owned()
                } else {
                    serde_json::json!({"type":"message","id":"saved-user","parentId":null,"message":{"role":"user","content":"Retained saved message"}}).to_string()
                };
                let bytes = format!("{header}\n{record}\n");
                fs::write(&path, &bytes).unwrap();
                h.worker.state.offline_reader = Arc::new(|_| Err("first catalog failed".into()));
                let open = h
                    .backend
                    .command(Command::OpenSession {
                        session: key.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                let discover = h.jobs.lock().unwrap().pop_front().unwrap();
                discover();
                h.worker.inner.pump();
                assert!(matches!(
                    open.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
                let history = h.jobs.lock().unwrap().pop_back().unwrap();
                catalog();
                h.worker.inner.pump();
                assert!(
                    h.worker
                        .state
                        .opening
                        .snapshot(&key.session)
                        .unwrap()
                        .history_loading
                );
                h.worker.state.offline_reader = Arc::new(move |_| {
                    if catalog_failure {
                        Err("retry catalog failed".into())
                    } else {
                        Ok(local_catalog("b"))
                    }
                });
                let retry = h
                    .backend
                    .command(Command::Settings {
                        session: key.clone(),
                        intent: minipi_api::commands::SettingsIntent::Retry,
                    })
                    .unwrap();
                h.worker.inner.run_once();
                let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
                if history_first {
                    history();
                    h.worker.inner.pump();
                    catalog();
                } else {
                    catalog();
                    h.worker.inner.pump();
                    history();
                }
                for _ in 0..3 {
                    h.worker.inner.pump();
                }
                let result = retry.try_poll().unwrap();
                if catalog_failure {
                    assert!(
                        matches!(result, RequestPoll::Ready(Err(error)) if error.code == ErrorCode::ReadFailed)
                    );
                } else {
                    assert!(
                        matches!(result, RequestPoll::Ready(Ok(_))),
                        "current catalog must remain eligible"
                    );
                }
                let conversation = h.worker.state.sessions[&key.session].conversation();
                assert_eq!(
                    conversation
                        .history_entries
                        .iter()
                        .any(|entry| entry.id.as_deref() == Some("saved-user")),
                    !history_failure
                );
                for (detail, expected) in [
                    ("first catalog failed", 1),
                    ("retry catalog failed", usize::from(catalog_failure)),
                ] {
                    assert_eq!(conversation.timeline.iter().filter(|item| matches!(item, crate::domain::TimelineItem::Diagnostic { message, .. } if message == detail)).count(), expected);
                }
                assert_eq!(fs::read_to_string(path).unwrap(), bytes);
                assert_eq!(h.trace.lock().unwrap().start_calls, 0);
                assert!(h.trace.lock().unwrap().commands.is_empty());
            }
        }
    }
}

fn effective_state(key: &minipi_api::identity::SessionKey, thinking: &str) -> serde_json::Value {
    serde_json::json!({"sessionId":key.session.0,"model":{"provider":"p","id":"m","name":"Model","reasoning":true},"thinkingLevel":thinking})
}

#[test]
fn attached_settings_ack_reads_clamp_and_no_op_with_generation_consistent_events() {
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    let mut h = harness();
    let key = open_and_attach(&mut h, "confirmed");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let mut cursor = bootstrap.snapshot.cursor;
    for (reads_before, thinking) in ["low", "low"].into_iter().enumerate() {
        let transcript = h.worker.session_snapshot(&key).unwrap().revision;
        let setter = h.thinking_setter(&key);
        assert_eq!(h.command_count("get_state"), reads_before + 1); // automatic attachment read
        assert!(h.settings_snapshot(&key).pending);
        let before_invalid = format!("{:?}", h.settings_snapshot(&key));
        // Unknown IDs and replies for another generation/session cannot consume the real receipt.
        h.reply(
            &key,
            generation,
            "unknown",
            true,
            Some(effective_state(&key, "max")),
        );
        h.reply(&key, generation + 1, &setter, true, None);
        let other = h.session_key("other");
        h.reply(&other, generation, &setter, true, None);
        assert_eq!(format!("{:?}", h.settings_snapshot(&key)), before_invalid);
        let reads = h.command_count("get_state");
        h.reply(&key, generation, &setter, true, None);
        assert_eq!(h.command_count("get_state"), reads + 1);
        // A duplicate acknowledgement cannot issue a second read.
        h.reply(&key, generation, &setter, true, None);
        assert_eq!(h.command_count("get_state"), reads + 1);
        let state = h.issued("get_state");
        h.reply(
            &key,
            generation,
            &state,
            true,
            Some(effective_state(&key, thinking)),
        );
        let snapshot = h.settings_snapshot(&key);
        assert_eq!(
            snapshot
                .confirmed
                .as_ref()
                .unwrap()
                .thinking
                .as_ref()
                .unwrap()
                .0,
            thinking
        );
        let lease = snapshot.confirmed_lease.unwrap();
        assert_eq!(lease.session, key);
        assert_eq!(lease.generation, generation);
        assert_eq!(lease.service, h.backend.identity());
        assert!(snapshot.pending);
        let levels = h.issued("get_available_thinking_levels");
        h.reply(
            &key,
            generation,
            &levels,
            true,
            Some(serde_json::json!({"levels":["off","low"]})),
        );
        assert!(
            h.settings_snapshot(&key).pending,
            "history is the third synchronization outcome"
        );
        let mut settings_event = false;
        while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
            assert!(event.cursor.revision > cursor.revision);
            cursor = event.cursor;
            if let BackendEvent::SessionChanged(snapshot) = event.value {
                assert_eq!(
                    snapshot.revision, transcript,
                    "settings-only changes publish independently of transcript revision"
                );
                settings_event = true;
            }
        }
        assert!(settings_event);
        let history = h.issued("get_entries");
        h.reply(
            &key,
            generation,
            &history,
            true,
            Some(serde_json::json!({"entries":[],"leafId":null})),
        );
        let query = h.settings_snapshot(&key);
        assert!(!query.pending);
        assert!(query.failure.is_none());
        assert_eq!(query.levels_model.as_ref().unwrap().id, "m");
        let mut final_event = None;
        while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
            assert!(event.cursor.revision > cursor.revision);
            cursor = event.cursor;
            if let BackendEvent::SessionChanged(snapshot) = event.value {
                final_event = Some(snapshot);
            }
        }
        let final_event = final_event.expect("settings publication");
        assert_eq!(final_event.generation, Some(generation));
        assert_eq!(format!("{:?}", final_event.settings), format!("{query:?}"));
    }
}

#[test]
fn settings_timeout_preserves_real_history_receipt_and_retry_serializes_reads() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "late-history");
    let generation = h.worker.attached_generation(&key).unwrap();
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, true, None);
    let state = h.issued("get_state");
    h.reply(
        &key,
        generation,
        &state,
        true,
        Some(effective_state(&key, "low")),
    );
    let history = h.issued("get_entries");
    let levels = h.issued("get_available_thinking_levels");
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .operation
        .as_mut()
        .unwrap()
        .deadline = std::time::Instant::now();
    h.worker.pump();
    assert_eq!(
        h.settings_snapshot(&key).failure.unwrap().code,
        ErrorCode::SynchronizationFailed
    );
    h.worker
        .settings(key.clone(), minipi_api::commands::SettingsIntent::Retry)
        .unwrap();
    let retry_state = h.issued("get_state");
    h.reply(
        &key,
        generation,
        &levels,
        true,
        Some(serde_json::json!({"levels":["max"]})),
    );
    assert!(
        h.settings_snapshot(&key).levels.is_empty(),
        "stale levels ignored"
    );
    h.reply(
        &key,
        generation,
        &retry_state,
        true,
        Some(effective_state(&key, "low")),
    );
    assert_eq!(
        h.command_count("get_entries"),
        2,
        "retry waits behind outstanding history"
    );
    h.reply(&key, generation, &history, true, Some(serde_json::json!({"entries":[{"id":"setting-entry","type":"thinking_level_change","thinkingLevel":"low","extra":{"keep":"raw"}}],"leafId":"setting-entry"})));
    assert_eq!(h.command_count("get_entries"), 3); // includes settled automatic history
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .history_entries[0]
            .raw["extra"],
        serde_json::json!({"keep":"raw"})
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("setting-entry")
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .leaf_id
            .as_deref(),
        Some("setting-entry")
    );
    assert_eq!(
        h.command_count("set_thinking_level"),
        1,
        "Retry never replays accepted setter"
    );
    let levels = h.issued("get_available_thinking_levels");
    h.reply(
        &key,
        generation,
        &levels,
        true,
        Some(serde_json::json!({"levels":["off","low"]})),
    );
    assert!(h.settings_snapshot(&key).pending);
    let cursor_read = h.issued("get_entries");
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["since"],
        "setting-entry"
    );
    h.reply(&key, generation, &cursor_read, false, None);
    assert_eq!(h.command_count("get_entries"), 4, "one full recovery read");
    let full_read = h.issued("get_entries");
    assert!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .last()
            .unwrap()
            .2
            .get("since")
            .is_none()
    );
    h.reply(
        &key,
        generation,
        &full_read,
        true,
        Some(serde_json::json!({"entries":[{"id":"setting-entry","parentId":null,"type":"thinking_level_change","thinkingLevel":"low","extra":{"keep":"raw"}},{"id":"unknown-entry","parentId":"setting-entry","type":"future_entry","payload":{"keep":"unknown"}}],"leafId":"setting-entry"})),
    );
    assert!(!h.settings_snapshot(&key).pending);
    assert!(h.settings_snapshot(&key).failure.is_none());
    let conversation = h.worker.state.sessions[&key.session].conversation();
    assert_eq!(conversation.history_entries.len(), 2);
    assert_eq!(conversation.last_entry_id.as_deref(), Some("unknown-entry"));
    assert_eq!(conversation.leaf_id.as_deref(), Some("setting-entry"));
    assert_eq!(
        conversation.history_entries[1].raw["payload"],
        serde_json::json!({"keep":"unknown"})
    );
    assert_eq!(h.command_count("set_thinking_level"), 1);
}

#[test]
fn stale_state_keeps_identity_quarantine_and_exit_invalidates_confirmation_without_replay() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "quarantine");
    let generation = h.worker.attached_generation(&key).unwrap();
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, true, None);
    let state = h.issued("get_state");
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .context += 1;
    let other = h.session_key("foreign-identity");
    h.reply(
        &key,
        generation,
        &state,
        true,
        Some(effective_state(&other, "max")),
    );
    assert!(h.settings_snapshot(&key).confirmed_lease.is_none());
    assert_eq!(h.command_count("get_available_thinking_levels"), 1); // automatic initialization only
    h.run_jobs();
    h.worker.pump();
    assert!(h.worker.attached_generation(&key).is_none());
    assert_eq!(h.command_count("set_thinking_level"), 1);

    let key = open_and_attach(&mut h, "exit-confirmed");
    let generation = h.worker.attached_generation(&key).unwrap();
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, true, None);
    let state = h.issued("get_state");
    h.reply(
        &key,
        generation,
        &state,
        true,
        Some(effective_state(&key, "low")),
    );
    assert!(h.settings_snapshot(&key).confirmed_lease.is_some());
    let levels = h.issued("get_available_thinking_levels");
    h.reply(
        &key,
        generation,
        &levels,
        true,
        Some(serde_json::json!({"levels":["off","low"]})),
    );
    let history = h.issued("get_entries");
    h.reply(
        &key,
        generation,
        &history,
        true,
        Some(serde_json::json!({"entries":[],"leafId":null})),
    );
    assert!(!h.settings_snapshot(&key).pending);
    // A new accepted setter is still uncertain at process exit.
    h.thinking_setter(&key);
    let count = h.command_count("set_thinking_level");
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(1) },
    });
    h.drain_runtime();
    let settings = h.settings_snapshot(&key);
    assert!(settings.confirmed_lease.is_none());
    assert!(settings.confirmed.is_none());
    assert_eq!(settings.failure.unwrap().code, ErrorCode::UnknownOutcome);
    assert_eq!(h.command_count("set_thinking_level"), count);
}

#[test]
fn attached_settings_rejection_is_visible_in_query_and_event() {
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    let mut h = harness();
    let key = open_and_attach(&mut h, "rejected-settings");
    let generation = h.worker.attached_generation(&key).unwrap();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, false, None);
    let query = h.settings_snapshot(&key);
    assert_eq!(query.failure.as_ref().unwrap().code, ErrorCode::Rejected);
    assert!(!query.pending);
    let mut observed = None;
    while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
        if let BackendEvent::SessionChanged(snapshot) = event.value {
            observed = Some(snapshot.settings.clone());
        }
    }
    assert_eq!(format!("{:?}", observed.unwrap()), format!("{query:?}"));
    assert_eq!(h.command_count("get_state"), 1); // rejection issues no read beyond initialization
}

#[test]
fn dormant_choices_preserve_accepted_setter_failure_until_explicit_recovery() {
    use minipi_api::{
        commands::{ModelChoice, SettingsIntent, ThinkingChoice},
        events::{BackendEvent, SubscriptionPoll},
    };
    for (acknowledge, expected, recovery) in [
        (false, ErrorCode::UnknownOutcome, SettingsIntent::Retry),
        (
            true,
            ErrorCode::SynchronizationFailed,
            SettingsIntent::Refresh,
        ),
    ] {
        let mut h = harness();
        let catalog: minipi_agent_protocol::ModelCatalog = serde_json::from_value(serde_json::json!({
            "models":[{"provider":"p","id":"m","name":"Model","reasoning":true}],
            "capabilities":[{"model":{"provider":"p","modelId":"m"},"levels":["low","high"],"defaultThinking":"high","continuationThinking":"low","isVirtual":false}],
            "default":{"model":{"provider":"p","modelId":"m"},"thinking":"high"}
        })).unwrap();
        h.set_offline_reader(Arc::new(move |_| Ok(catalog.clone())));
        let key = h.session_key("accepted-failure-local");
        let open = h
            .backend
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            open.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let submit = |h: &mut Harness, intent| {
            let handle = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent,
                })
                .unwrap();
            h.worker.run_once();
            handle.try_poll().unwrap()
        };
        let query = |h: &mut Harness| {
            let handle = h
                .backend
                .query(Query::Settings {
                    session: key.clone(),
                })
                .unwrap();
            h.worker.run_once();
            let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(settings))) =
                handle.try_poll().unwrap()
            else {
                panic!("production settings query")
            };
            *settings
        };
        assert!(matches!(
            submit(&mut h, SettingsIntent::Refresh),
            RequestPoll::Ready(Ok(_))
        ));
        let selection = h.worker.state.sessions[&key.session]
            .settings
            .startup_selection();
        h.worker
            .state
            .runtime
            .ensure_runtime(&key.session, selection)
            .unwrap();
        h.settle_start(&key.session);
        h.settle_attached_settings(&key);
        let generation = h.worker.attached_generation(&key).unwrap();
        let setter = h.thinking_setter(&key);
        if acknowledge {
            h.reply(&key, generation, &setter, true, None);
            let state = h.issued("get_state");
            h.reply(&key, generation, &state, false, None);
            assert_eq!(query(&mut h).failure.unwrap().code, expected);
        }
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: key.session.clone(),
            generation,
            kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(1) },
        });
        h.drain_runtime();
        assert!(h.worker.attached_generation(&key).is_none());
        let original = query(&mut h);
        assert_eq!(original.failure.as_ref().unwrap().code, expected);
        assert!(original.confirmed_lease.is_none());
        assert!(
            !h.worker.state.sessions[&key.session]
                .settings
                .runtime_confirmed
        );
        let commands = h.trace.lock().unwrap().commands.len();
        let starts = h.trace.lock().unwrap().start_calls;
        let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
        for intent in [
            SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "m".into(),
            }),
            SettingsIntent::Thinking(ThinkingChoice("low".into())),
            SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "m".into(),
            }),
        ] {
            let RequestPoll::Ready(Err(error)) = submit(&mut h, intent) else {
                panic!("explicit recovery required")
            };
            assert_eq!(error.code, ErrorCode::Busy);
            assert_eq!(format!("{:?}", query(&mut h)), format!("{original:?}"));
            let mut observed = false;
            while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
                if let BackendEvent::SessionChanged(snapshot) = event.value {
                    assert_eq!(format!("{:?}", snapshot.settings), format!("{original:?}"));
                    assert!(snapshot.generation.is_none());
                    observed = true;
                }
            }
            assert!(observed);
            assert_eq!(h.trace.lock().unwrap().commands.len(), commands);
            assert!(!h.worker.state.runtime.is_starting(&key.session));
            // Poll jobs can remain queued after exit. Run them and count actual
            // starts so an accidental restart cannot hide in the worker queue.
            h.run_jobs();
            assert_eq!(h.trace.lock().unwrap().start_calls, starts);
            assert!(h.jobs.lock().unwrap().is_empty());
        }
        assert!(matches!(
            submit(&mut h, recovery),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(query(&mut h).failure.is_none());
        assert!(matches!(
            submit(
                &mut h,
                SettingsIntent::Model(ModelChoice {
                    provider: "p".into(),
                    id: "m".into()
                })
            ),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(matches!(
            submit(
                &mut h,
                SettingsIntent::Thinking(ThinkingChoice("low".into()))
            ),
            RequestPoll::Ready(Ok(_))
        ));
        let recovered = query(&mut h);
        assert!(recovered.failure.is_none());
        assert!(recovered.confirmed_lease.is_none());
        assert_eq!(recovered.local.unwrap().thinking.unwrap().0, "low");
        assert_eq!(h.trace.lock().unwrap().commands.len(), commands);
        assert_eq!(h.command_count("set_thinking_level"), 1);
        assert_eq!(h.command_count("set_model"), 0);
        assert!(!h.worker.state.runtime.is_starting(&key.session));
        h.run_jobs();
        assert_eq!(h.trace.lock().unwrap().start_calls, starts);
        assert!(h.jobs.lock().unwrap().is_empty());
    }
}

#[test]
fn stale_effective_state_cannot_confirm_and_retry_never_replays_the_setter() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "stale-state");
    let initial = h.settings_snapshot(&key);
    let generation = h.worker.attached_generation(&key).unwrap();
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, true, None);
    let state = h.issued("get_state");
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .operation
        .as_mut()
        .unwrap()
        .deadline = std::time::Instant::now();
    h.worker.pump();
    let expired = format!("{:?}", h.settings_snapshot(&key));
    h.reply(
        &key,
        generation,
        &state,
        true,
        Some(effective_state(&key, "max")),
    );
    assert_eq!(format!("{:?}", h.settings_snapshot(&key)), expired);
    assert_eq!(h.command_count("get_available_thinking_levels"), 1); // no new levels from stale state
    h.worker
        .settings(key.clone(), minipi_api::commands::SettingsIntent::Retry)
        .unwrap();
    assert_eq!(h.command_count("set_thinking_level"), 1);
    let state = h.issued("get_state");
    h.reply(&key, generation, &state, false, None);
    assert_eq!(
        h.settings_snapshot(&key).failure.unwrap().code,
        ErrorCode::SynchronizationFailed
    );
    assert_eq!(
        h.settings_snapshot(&key)
            .confirmed_lease
            .unwrap()
            .generation,
        generation
    );
    assert_eq!(
        format!("{:?}", h.settings_snapshot(&key).confirmed),
        format!("{:?}", initial.confirmed)
    );
    assert_eq!(
        h.settings_snapshot(&key).confirmed_lease,
        initial.confirmed_lease
    );
}

#[test]
fn open_session_admits_completes_and_retains_its_outcome() {
    let mut h = harness();
    let key = h.session_key("sess-1");
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();

    // Admission returns before the worker has executed: the request is pending.
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));

    h.worker.run_once();

    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a completed command");
    };
    let minipi_api::CommandResult::SessionOpened(opened) = result.unwrap() else {
        panic!("expected a session-opened receipt");
    };
    assert_eq!(opened, key);

    // The outcome is retained for later lookup by identity, independent of the
    // event stream.
    let outcome = h
        .backend
        .query(Query::RequestOutcome {
            request: handle.id().clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(outcome) = outcome.try_poll().unwrap() else {
        panic!("expected an outcome");
    };
    let minipi_api::QueryResult::RequestOutcome(retained) = outcome.unwrap() else {
        panic!("expected a retained outcome");
    };
    assert!(matches!(
        retained,
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));

    // The real runtime service retained the identity as a dormant open session.
    assert!(h.worker.is_session_open(&h.session_key("sess-1")));
}

#[test]
fn a_full_admission_queue_is_a_structured_refusal() {
    let h = harness();
    // Never run the worker: admission fills the bounded queue exactly once.
    let mut rejected = None;
    for i in 0..(REQUEST_CAPACITY + 5) {
        let cmd = Command::OpenSession {
            session: h.session_key(&format!("sess-{i}")),
        };
        if let Err(error) = h.backend.command(cmd) {
            rejected = Some(error);
            break;
        }
    }
    let error = rejected.expect("the bounded queue must eventually refuse");
    assert_eq!(error.code, ErrorCode::QueueFull);
}

#[test]
fn cancellation_before_execution_prevents_effects() {
    let h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-cancel"),
        })
        .unwrap();
    // Not yet executed: cancellation prevents the effect and is reported.
    let cancellation = h.backend.cancel(handle.id()).unwrap();
    assert_eq!(cancellation, Cancellation::CancelledBeforeExecution);

    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);

    // A second cancellation observes the write-once completion.
    assert_eq!(
        h.backend.cancel(handle.id()).unwrap(),
        Cancellation::AlreadyCompleted
    );
}

#[test]
fn cancellation_after_completion_is_not_replayed() {
    let mut h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-done"),
        })
        .unwrap();
    h.worker.run_once();
    // The operation already completed; cancelling cannot undo it.
    assert_eq!(
        h.backend.cancel(handle.id()).unwrap(),
        Cancellation::AlreadyCompleted
    );
}

#[test]
fn snapshot_and_subscription_share_one_revision_barrier() {
    let h = harness();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    // The initial snapshot already carries the durable registry adopted at
    // composition, under the same cursor the subscription observes.
    assert_eq!(
        bootstrap.snapshot.cursor.service,
        h.backend.identity(),
        "snapshot cursor is scoped to this service epoch"
    );
    assert_eq!(bootstrap.snapshot.registry.workspaces.len(), 1);
    assert_eq!(bootstrap.snapshot.registry.projects.len(), 1);
}

#[test]
fn querying_the_registry_reads_the_durable_adapter() {
    let mut h = harness();
    let handle = h.backend.query(Query::Registry).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a registry result");
    };
    let minipi_api::QueryResult::Registry(snapshot) = result.unwrap() else {
        panic!("expected a registry snapshot");
    };
    assert_eq!(snapshot.workspaces.len(), 1);
    assert_eq!(snapshot.projects.len(), 1);
}

#[test]
fn a_foreign_workspace_scope_is_refused_before_any_effect() {
    let mut h = harness();
    let foreign = WorkspaceKey {
        backend: BackendId::parse("other-backend").unwrap(),
        workspace: WorkspaceId::parse("ws-other").unwrap(),
    };
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: minipi_api::identity::SessionKey {
                workspace: foreign,
                session: SessionId::new("sess-foreign"),
            },
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::WrongBackend);
}

#[test]
fn a_stale_service_epoch_cannot_cancel_a_live_request() {
    let h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-epoch"),
        })
        .unwrap();
    let mut stale = handle.id().clone();
    stale.service.epoch = stale.service.epoch.wrapping_add(1);
    let error = h.backend.cancel(&stale).unwrap_err();
    assert_eq!(error.code, ErrorCode::StaleService);
}

#[test]
fn file_queries_drive_the_contained_service() {
    let mut h = harness();
    fs::write(h.project_root.join("readme.txt"), "hello").unwrap();

    // Resolve a lexical id to its live canonical identity.
    let resolve = h
        .backend
        .query(Query::ResolveFile {
            workspace: h.workspace.clone(),
            path: WorkspaceFileId::new("readme.txt").unwrap(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileResolved(key))) =
        resolve.try_poll().unwrap()
    else {
        panic!("expected a resolved file key");
    };
    assert_eq!(key.workspace, h.workspace);

    // Load it under the current (zero) generation.
    let load = h
        .backend
        .query(Query::LoadFile {
            file: key.clone(),
            generation: 0,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileLoaded { text, .. })) =
        load.try_poll().unwrap()
    else {
        panic!("expected loaded text");
    };
    assert_eq!(text.text, "hello");
}

#[test]
fn handle_drop_does_not_cancel_or_replay_an_admitted_operation() {
    let mut h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-drop"),
        })
        .unwrap();
    let id = handle.id().clone();
    drop(handle);
    // The admitted operation still executes exactly once.
    h.worker.run_once();
    let outcome = h
        .backend
        .query(Query::RequestOutcome { request: id })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(retained))) =
        outcome.try_poll().unwrap()
    else {
        panic!("expected retained outcome");
    };
    assert!(matches!(
        retained,
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));
    assert!(h.worker.is_session_open(&h.session_key("sess-drop")));
}

/// One more composition invariant: the OpenSession command captures the
/// registered workspace root from the durable registry rather than the process
/// working directory.
#[test]
fn open_session_uses_the_registered_root_not_the_process_cwd() {
    let mut h = harness();
    let key = h.session_key("sess-root");
    let handle = h
        .backend
        .command(Command::OpenSession { session: key })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = handle.try_poll().unwrap() else {
        panic!("expected acceptance");
    };
    assert_eq!(
        h.worker.session_root_of(&h.session_key("sess-root")),
        Some(h.project_root.clone())
    );
    assert_ne!(h.project_root, std::env::current_dir().unwrap());
}

#[test]
fn registering_a_project_persists_and_publishes_to_observers() {
    let mut h = harness();
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    // Subscribe before the mutation so the event is observable under the hub's
    // single revision barrier.
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let second_root = h.project_root.join("second");
    fs::create_dir_all(&second_root).unwrap();

    let handle = h
        .backend
        .command(Command::RegisterProject {
            root: second_root.clone(),
            display_name: "Second".into(),
            description: Some("a second project".into()),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a registered project");
    };
    let minipi_api::CommandResult::ProjectRegistered(project) = result.unwrap() else {
        panic!("expected a project receipt");
    };
    assert_eq!(project.display_name, "Second");

    // The durable registry now carries the new project, and the observer saw a
    // registry change published under the same revision barrier.
    let mut seen_registry_change = false;
    while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
        if let BackendEvent::RegistryChanged(snapshot) = event.value {
            assert!(snapshot.projects.iter().any(|p| p.id == project.id));
            seen_registry_change = true;
        }
    }
    assert!(seen_registry_change, "a registry change must be published");

    // A fresh snapshot also reports the new project count.
    let snapshot = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert_eq!(snapshot.registry.projects.len(), 2);
}

#[test]
fn a_rejected_registry_mutation_leaves_the_snapshot_unchanged() {
    let mut h = harness();
    // Removing the project that still owns the registered workspace is refused.
    let projects = h.backend.query(Query::Registry).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Registry(snapshot))) =
        projects.try_poll().unwrap()
    else {
        panic!("expected a registry snapshot");
    };
    let project = snapshot.projects[0].id.clone();

    let remove = h
        .backend
        .command(Command::RemoveProject {
            project: project.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = remove.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert!(
        result.is_err(),
        "a project that owns a workspace cannot be removed"
    );

    // The refused mutation did not publish a change: a fresh snapshot still
    // carries the original registry.
    let after = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert_eq!(after.registry.projects.len(), 1);
    assert_eq!(after.registry.workspaces.len(), 1);
}

#[test]
fn saving_a_file_writes_through_the_contained_service_and_advances_generation() {
    let mut h = harness();
    fs::write(h.project_root.join("notes.txt"), "original").unwrap();

    let resolve = h
        .backend
        .query(Query::ResolveFile {
            workspace: h.workspace.clone(),
            path: WorkspaceFileId::new("notes.txt").unwrap(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileResolved(key))) =
        resolve.try_poll().unwrap()
    else {
        panic!("expected a resolved file key");
    };

    // Read the current fingerprint under the initial generation.
    let stat = h
        .backend
        .query(Query::StatFile {
            file: key.clone(),
            generation: 0,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileStat { fingerprint, .. })) =
        stat.try_poll().unwrap()
    else {
        panic!("expected a stat fingerprint");
    };

    let save = h
        .backend
        .command(Command::SaveFile {
            file: key.clone(),
            generation: 0,
            text: Arc::new("edited".to_owned()),
            line_ending: minipi_api::files::LineEnding::Lf,
            target: minipi_api::files::SaveTarget::Existing {
                expected: fingerprint,
            },
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = save.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    let minipi_api::CommandResult::FileSaved { generation, .. } = result.unwrap() else {
        panic!("expected a file-saved receipt");
    };
    assert_eq!(generation, 1, "a successful save advances the generation");
    assert_eq!(
        fs::read_to_string(h.project_root.join("notes.txt")).unwrap(),
        "edited"
    );

    // A save against the stale generation is now refused rather than silently
    // rewriting the freshly saved disk state.
    let stale = h
        .backend
        .command(Command::SaveFile {
            file: key,
            generation: 0,
            text: Arc::new("stale".to_owned()),
            line_ending: minipi_api::files::LineEnding::Lf,
            target: minipi_api::files::SaveTarget::RecreateConfirmed,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = stale.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::StaleRevision);
    assert_eq!(
        fs::read_to_string(h.project_root.join("notes.txt")).unwrap(),
        "edited"
    );
}

// ---- B2-L1 session execution, close and release arms ----------------------

/// Opens a session through the API and attaches a runtime by delivering one
/// first prompt. Opening alone is dormant; the first prompt captures the argv
/// and triggers the start, which the queued worker then attaches.
fn open_and_attach(h: &mut Harness, id: &str) -> minipi_api::identity::SessionKey {
    let key = h.session_key(id);
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionOpened(opened))) =
        handle.try_poll().unwrap()
    else {
        panic!("expected a session-opened receipt");
    };
    assert_eq!(opened, key);

    // The first prompt is the start trigger; it defers while the start is in
    // flight and is flushed exactly once on attachment.
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    h.settle_start(&key.session);
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a deferred delivery receipt");
    };
    assert!(receipt.prompt_version.is_some());

    // Existing controls begin with a ready attached runtime. Attachment now
    // automatically reads settings, so settle those actual issued receipts
    // before exercising their original mutation/lifecycle behavior.
    h.settle_attached_settings(&key);

    key
}

#[test]
fn create_session_and_discover_reports_the_new_identity() {
    let mut h = harness();

    let create = h
        .backend
        .command(Command::CreateSession {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionCreated(created))) =
        create.try_poll().unwrap()
    else {
        panic!("expected a created session");
    };
    assert_eq!(created.workspace, h.workspace);

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected session records");
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].summary.id, created.session);
    // The dormant identity captured the registered root, not the cwd.
    assert_eq!(records[0].summary.workspace_root, h.project_root);
    assert_eq!(
        records[0].summary.runtime_state,
        crate::domain::RuntimeState::Dormant
    );
}

#[test]
fn opening_a_session_reads_history_without_starting_pi() {
    let mut h = harness();
    let key = h.session_key("dormant-1");
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = handle.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    // The identity is retained but no generation is attached: opening is
    // dormant and never starts Pi.
    assert!(h.worker.is_session_open(&key));
    assert_eq!(h.worker.attached_generation(&key), None);
    assert_eq!(h.worker.session_root_of(&key), Some(h.project_root.clone()));

    // Only the read-only catalog discovery ran; no start job was queued.
    assert!(h.jobs.lock().unwrap().is_empty());
}

#[test]
fn a_first_prompt_on_a_dormant_session_defers_with_a_version() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "prompt-dormant");

    // Re-open the same identity is idempotent, and the first prompt attaches.
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "hello".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a delivery receipt");
    };
    // A delivered first prompt reports the exact attached generation lease.
    assert_eq!(
        receipt.lease.generation,
        h.worker.attached_generation(&key).unwrap()
    );
    assert_eq!(receipt.lease.session, key);
}

#[test]
fn a_prompt_before_attachment_defers_and_records_a_version() {
    let mut h = harness();
    // Open only: no worker job run, so no generation is attached.
    let key = h.session_key("prompt-deferred");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first-turn".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    let pending_version = h.worker.deferred_prompt_version(&key);
    assert!(pending_version.is_some_and(|version| version > 0));
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    h.settle_start(&key.session);
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a deferred delivery receipt");
    };
    // The start is in flight and the prompt is held with a version; it is not
    // silently dropped and not replayed.
    assert!(receipt.prompt_version.is_some());
    assert_eq!(pending_version, receipt.prompt_version);

    // Running the start job attaches the generation; the deferred prompt then
    // flushes exactly once and no longer has a pending version.
    h.settle_start(&key.session);
    assert!(h.worker.attached_generation(&key).is_some());
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
}

#[test]
fn rename_and_settings_setters_require_a_live_generation() {
    let mut h = harness();
    let key = h.session_key("setters");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    // Reserve an actual start before testing attached setter eligibility.
    h.worker
        .state
        .runtime
        .ensure_runtime(&key.session, RecordedSelection::default())
        .unwrap();
    // Before a generation attaches, a model setter is a typed Starting refusal.
    let model = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "anthropic".into(),
                    id: "claude".into(),
                },
            ),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = model.try_poll().unwrap() else {
        panic!("expected a typed refusal");
    };
    assert_eq!(error.code, ErrorCode::Starting);

    // After attachment the setter is delivered.
    h.settle_start(&key.session);
    h.settle_attached_settings(&key);
    let model = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "anthropic".into(),
                    id: "claude".into(),
                },
            ),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        model.try_poll().unwrap()
    else {
        panic!("expected an applied setting");
    };

    // A second setter is single-flight while the first is unsettled: it is a
    // typed Busy refusal rather than an accepted duplicate.
    let busy = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = busy.try_poll().unwrap() else {
        panic!("expected a busy refusal");
    };
    assert_eq!(error.code, ErrorCode::Busy);
}

#[test]
fn dormant_local_choices_are_independent_validated_and_refresh_preserves_explicit_selection() {
    use minipi_api::commands::{ModelChoice, SettingsIntent, ThinkingChoice};
    let mut h = harness();
    let catalog = |default: &str| {
        serde_json::from_value::<minipi_agent_protocol::ModelCatalog>(serde_json::json!({
        "models": [
            {"provider":"p","id":"a","name":"A","reasoning":true},
            {"provider":"p","id":"b","name":"B","reasoning":false}
        ],
        "capabilities": [
            {"model":{"provider":"p","modelId":"a"},"levels":["low","high"],"defaultThinking":"high","continuationThinking":"low","isVirtual":false},
            {"model":{"provider":"p","modelId":"b"},"levels":["off"],"defaultThinking":"off","continuationThinking":"off","isVirtual":false}
        ],
        "default":{"model":{"provider":"p","modelId":default},"thinking":if default == "a" {"high"} else {"off"}}
    })).unwrap()
    };
    let initial = catalog("a");
    h.set_offline_reader(Arc::new(move |_| Ok(initial.clone())));
    let a = h.session_key("local-a");
    let b = h.session_key("local-b");
    let c = h.session_key("local-default");
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    for key in [&a, &b, &c] {
        let open = h
            .backend
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            open.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
    let submit = |h: &mut Harness, key: &minipi_api::identity::SessionKey, intent| {
        let handle = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent,
            })
            .unwrap();
        h.worker.run_once();
        handle.try_poll().unwrap()
    };
    for key in [&a, &b, &c] {
        assert!(matches!(
            submit(&mut h, key, SettingsIntent::Refresh),
            RequestPoll::Ready(Ok(_))
        ));
    }
    assert_eq!(
        h.worker.state.sessions[&a.session]
            .settings
            .startup_selection()
            .thinking,
        Some(minipi_agent_protocol::ThinkingLevel::High)
    );
    assert!(matches!(
        submit(
            &mut h,
            &a,
            SettingsIntent::Thinking(ThinkingChoice("low".into()))
        ),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(matches!(
        submit(
            &mut h,
            &b,
            SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into()
            })
        ),
        RequestPoll::Ready(Ok(_))
    ));
    for intent in [
        SettingsIntent::Model(ModelChoice {
            provider: "wrong".into(),
            id: "b".into(),
        }),
        SettingsIntent::Model(ModelChoice {
            provider: "p".into(),
            id: "missing".into(),
        }),
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
        SettingsIntent::Thinking(ThinkingChoice("future".into())),
    ] {
        let RequestPoll::Ready(Err(error)) = submit(&mut h, &b, intent) else {
            panic!("expected rejection")
        };
        assert_eq!(error.code, ErrorCode::Rejected);
        assert_eq!(
            h.settings_snapshot(&b).failure.unwrap().code,
            ErrorCode::Rejected
        );
    }
    assert!(matches!(
        submit(
            &mut h,
            &b,
            SettingsIntent::Thinking(ThinkingChoice("off".into()))
        ),
        RequestPoll::Ready(Ok(_))
    ));
    let changed = catalog("b");
    h.set_offline_reader(Arc::new(move |_| Ok(changed.clone())));
    assert!(matches!(
        submit(&mut h, &c, SettingsIntent::Retry),
        RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(
        h.worker.state.sessions[&c.session]
            .settings
            .startup_selection()
            .model
            .unwrap()
            .id,
        "b"
    );
    h.worker
        .state
        .sessions
        .get_mut(&a.session)
        .unwrap()
        .settings
        .levels_model = Some(minipi_agent_protocol::ModelIdentity {
        provider: "p".into(),
        id: "b".into(),
    });
    let RequestPoll::Ready(Err(error)) = submit(
        &mut h,
        &a,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
    ) else {
        panic!("model-bound levels required")
    };
    assert_eq!(error.code, ErrorCode::Rejected);
    for intent in [SettingsIntent::Refresh, SettingsIntent::Retry] {
        assert!(matches!(
            submit(&mut h, &a, intent),
            RequestPoll::Ready(Ok(_))
        ));
    }
    let selected_a = h.worker.state.sessions[&a.session]
        .settings
        .startup_selection();
    let selected_b = h.worker.state.sessions[&b.session]
        .settings
        .startup_selection();
    assert_eq!(selected_a.model.unwrap().id, "a");
    assert_eq!(
        selected_a.thinking,
        Some(minipi_agent_protocol::ThinkingLevel::Low)
    );
    assert_eq!(selected_b.model.unwrap().id, "b");
    assert_eq!(
        selected_b.thinking,
        Some(minipi_agent_protocol::ThinkingLevel::Off)
    );
    for key in [&a, &b] {
        let settings = h.settings_snapshot(key);
        assert!(
            !h.worker.state.sessions[&key.session]
                .settings
                .runtime_confirmed
        );
        assert!(settings.confirmed_lease.is_none());
        assert!(h.worker.state.runtime.generation(&key.session).is_none());
        assert!(!h.worker.state.runtime.is_starting(&key.session));
    }
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(h.trace.lock().unwrap().commands.is_empty());
    let mut last = HashMap::new();
    let mut rejection_event = false;
    loop {
        match bootstrap.subscription.try_poll().unwrap() {
            minipi_api::events::SubscriptionPoll::Event(event) => {
                if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
                    rejection_event |= snapshot
                        .settings
                        .failure
                        .as_ref()
                        .is_some_and(|error| error.code == ErrorCode::Rejected);
                    last.insert(snapshot.key.session.clone(), snapshot.settings.clone());
                }
            }
            minipi_api::events::SubscriptionPoll::Empty => break,
            other => panic!("unexpected subscription result: {other:?}"),
        }
    }
    assert!(rejection_event);
    for key in [&a, &b, &c] {
        assert_eq!(
            format!("{:?}", last[&key.session]),
            format!("{:?}", h.settings_snapshot(key))
        );
    }
}

#[test]
fn dormant_settings_refuse_overlapping_operations_and_workspace_transition_without_starting() {
    use minipi_api::commands::{SettingsIntent, ThinkingChoice};
    let mut h = harness();
    let key = h.session_key("local-busy");
    h.worker.open_session(key.clone()).unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .begin(
            crate::sessions::SettingsStage::Loading,
            std::time::Instant::now(),
        );
    let submit = |h: &mut Harness, intent| {
        let handle = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent,
            })
            .unwrap();
        h.worker.run_once();
        let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
            panic!("expected eligibility refusal")
        };
        assert_eq!(error.code, ErrorCode::Busy);
    };
    submit(
        &mut h,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
    );
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .is_some()
    );
    let resource = h.worker.state.sessions.get_mut(&key.session).unwrap();
    resource.settings.operation = None;
    resource.prepare_workspace_switch(1).unwrap();
    submit(&mut h, SettingsIntent::Refresh);
    submit(
        &mut h,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
    );
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(h.trace.lock().unwrap().commands.is_empty());
    assert!(!h.worker.state.runtime.is_starting(&key.session));
}

#[test]
fn clear_queue_stop_work_and_release_use_the_exact_lease() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "lifecycle");
    let generation = h.worker.attached_generation(&key).unwrap();
    let lease = minipi_api::identity::RuntimeLease {
        service: h.backend.identity(),
        session: key.clone(),
        generation,
    };

    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(clear.try_poll().unwrap(), RequestPoll::Pending));
    let clear_id = h.issued("clear_queue");
    h.reply(
        &key,
        generation,
        &clear_id,
        true,
        Some(serde_json::json!({"steering":["  queued\n", ""],"followUp":["後で"]})),
    );
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::QueueControlled(receipt))) =
        clear.try_poll().unwrap()
    else {
        panic!("expected a clear acknowledgement");
    };
    assert_eq!(receipt.kind, minipi_api::QueueControlKind::ClearQueue);
    assert_eq!(receipt.lease, lease);
    assert_eq!(receipt.request, *clear.id());
    assert_eq!(receipt.operation, *clear.id());
    assert_eq!(
        receipt.clear.unwrap(),
        minipi_api::QueuedText {
            steering: vec!["  queued\n".into(), "".into()],
            follow_up: vec!["後で".into()],
            ..Default::default()
        }
    );
    assert_eq!(receipt.abort, None);

    let stop = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
    let stop_clear_id = h.issued("clear_queue");
    h.reply(
        &key,
        generation,
        &stop_clear_id,
        true,
        Some(serde_json::json!({"steering":["stop queue"],"followUp":["\t "]})),
    );
    assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
    let abort_id = h.issued("abort");
    h.reply(&key, generation, &abort_id, true, None);
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::QueueControlled(receipt))) =
        stop.try_poll().unwrap()
    else {
        panic!("expected a stop acknowledgement");
    };
    assert_eq!(receipt.kind, minipi_api::QueueControlKind::StopWork);
    assert_eq!(receipt.lease, lease);
    assert_eq!(receipt.request, *stop.id());
    assert_eq!(receipt.operation, *stop.id());
    assert_eq!(
        receipt.clear.unwrap(),
        minipi_api::QueuedText {
            steering: vec!["stop queue".into()],
            follow_up: vec!["\t ".into()],
            ..Default::default()
        }
    );
    assert_eq!(receipt.abort, Some(Ok(())));
    // Stop does not release the process: the generation is still attached.
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // A stale service epoch cannot release this generation.
    let mut stale = lease.clone();
    stale.service.epoch = stale.service.epoch.wrapping_add(1);
    let refused = h
        .backend
        .command(Command::ReleaseSession { lease: stale })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refused.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleService);

    // Release reports the lease only after the exact terminal acknowledgement.
    let release = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
    h.run_jobs();
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease: released })) =
        release.try_poll().unwrap()
    else {
        panic!("expected a release receipt");
    };
    assert_eq!(released, lease);
}

#[test]
fn session_close_prepare_cancel_and_commit_are_staged() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "close-1");
    let generation = h.worker.attached_generation(&key).unwrap();

    // Prepare captures the generation without releasing anything.
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared {
        token,
        session: prepared_session,
        lease,
    })) = prepare.try_poll().unwrap()
    else {
        panic!("expected a close preparation");
    };
    assert_eq!(prepared_session, key);
    assert_eq!(lease.unwrap().generation, generation);
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // Cancel restores the open phase and releases nothing.
    let cancel = h
        .backend
        .command(Command::CancelSessionClose {
            token: token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        cancel.try_poll().unwrap()
    else {
        panic!("expected cancel acceptance");
    };
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // A second prepare then commits the captured generation.
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("expected a second close preparation");
    };
    let commit = h
        .backend
        .command(Command::CommitSessionClose {
            token: token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    h.run_jobs();
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease })) =
        commit.try_poll().unwrap()
    else {
        panic!("expected a commit release");
    };
    assert_eq!(lease.generation, generation);
    // The committed token cannot be reused.
    let reuse = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = reuse.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn archive_and_restore_move_the_identity_between_orders() {
    let mut h = harness();
    let key = h.session_key("archive-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let archive = h
        .backend
        .command(Command::ArchiveSession {
            session: key.clone(),
            archived_at: 42,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        archive.try_poll().unwrap()
    else {
        panic!("expected an archive acknowledgement");
    };

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected records");
    };
    assert!(
        records.is_empty(),
        "an archived session leaves the active order"
    );

    let restore = h
        .backend
        .command(Command::RestoreSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        restore.try_poll().unwrap()
    else {
        panic!("expected a restore acknowledgement");
    };

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected records");
    };
    assert_eq!(records.len(), 1);
    // Restoring a non-archived identity is a typed not-found refusal.
    let again = h
        .backend
        .command(Command::RestoreSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = again.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn respond_to_extension_requires_a_current_lease() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "ext-1");
    let generation = h.worker.attached_generation(&key).unwrap();
    let lease = minipi_api::identity::RuntimeLease {
        service: h.backend.identity(),
        session: key.clone(),
        generation,
    };
    let version = routed_extension(&mut h, &key, "ext-req-1", "confirm", None);

    let respond = h
        .backend
        .command(Command::RespondToExtension {
            lease: lease.clone(),
            request: "ext-req-1".into(),
            version,
            answer: minipi_api::commands::ExtensionAnswer::Confirm(true),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        respond.try_poll().unwrap()
    else {
        panic!("expected an extension acknowledgement");
    };

    // A wrong generation cannot answer the extension.
    let mut wrong = lease;
    wrong.generation = wrong.generation.wrapping_add(3);
    let refused = h
        .backend
        .command(Command::RespondToExtension {
            lease: wrong,
            request: "ext-req-1".into(),
            version,
            answer: minipi_api::commands::ExtensionAnswer::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refused.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleGeneration);
}

fn routed_extension(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    request: &str,
    method: &str,
    timeout: Option<u64>,
) -> minipi_api::identity::ExtensionRequestVersion {
    let generation = h.worker.attached_generation(key).unwrap();
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(),
        generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request","id":request,"method":method,"timeout":timeout}),
        )),
    });
    h.worker.state.runtime.drain(Duration::from_millis(4));
    h.run_jobs();
    h.worker.inner.pump();
    h.drain_runtime();
    public_snapshot(h, key)
        .extension_request_version
        .expect("observed routed version")
}

fn extension_submit(
    h: &Harness,
    lease: &minipi_api::identity::RuntimeLease,
    version: minipi_api::identity::ExtensionRequestVersion,
    request: &str,
    answer: minipi_api::commands::ExtensionAnswer,
) -> minipi_api::RequestHandle<minipi_api::CommandResult> {
    h.backend
        .command(Command::RespondToExtension {
            lease: lease.clone(),
            request: request.into(),
            version,
            answer,
        })
        .unwrap()
}

fn extension_error(handle: &minipi_api::RequestHandle<minipi_api::CommandResult>) -> ErrorCode {
    let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
        panic!("expected refused extension reply");
    };
    error.code
}

#[test]
fn extension_dialog_methods_use_dedicated_wire_shape_and_coherent_publication() {
    use minipi_api::{
        commands::ExtensionAnswer,
        events::{BackendEvent, SubscriptionPoll},
    };
    for (method, answer, payload) in [
        (
            "select",
            ExtensionAnswer::Text("  選択 🦀\n".into()),
            serde_json::json!({"value":"  選択 🦀\n"}),
        ),
        (
            "input",
            ExtensionAnswer::Text("".into()),
            serde_json::json!({"value":""}),
        ),
        (
            "editor",
            ExtensionAnswer::Text("\t\n".into()),
            serde_json::json!({"value":"\t\n"}),
        ),
        (
            "confirm",
            ExtensionAnswer::Confirm(true),
            serde_json::json!({"confirmed":true}),
        ),
        (
            "confirm",
            ExtensionAnswer::Confirm(false),
            serde_json::json!({"confirmed":false}),
        ),
        (
            "select",
            ExtensionAnswer::Cancel,
            serde_json::json!({"cancelled":true}),
        ),
        (
            "input",
            ExtensionAnswer::Cancel,
            serde_json::json!({"cancelled":true}),
        ),
        (
            "editor",
            ExtensionAnswer::Cancel,
            serde_json::json!({"cancelled":true}),
        ),
        (
            "confirm",
            ExtensionAnswer::Cancel,
            serde_json::json!({"cancelled":true}),
        ),
    ] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "extension-shape");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let version = routed_extension(&mut h, &key, "dialog", method, Some(60_000));
        let before = public_snapshot(&mut h, &key);
        let bootstrap = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
        assert_eq!(
            bootstrap.snapshot.sessions[0].extension_request_version,
            Some(version)
        );
        let commands = h.trace.lock().unwrap().commands.clone();
        let respond = extension_submit(&h, &lease, version, "dialog", answer.clone());
        h.worker.inner.run_once();
        assert!(matches!(
            respond.try_poll().unwrap(),
            RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. }))
        ));
        let mut expected = payload;
        expected["type"] = "extension_ui_response".into();
        expected["id"] = "dialog".into();
        let trace = h.trace.lock().unwrap();
        assert_eq!(
            trace.commands, commands,
            "no ordinary transport command or receipt"
        );
        assert_eq!(trace.extension_responses.len(), 1);
        assert_eq!(trace.extension_responses[0].0, key.session);
        assert_eq!(
            serde_json::to_value(&trace.extension_responses[0].1).unwrap(),
            expected
        );
        drop(trace);
        let after = public_snapshot(&mut h, &key);
        assert!(after.extension_request_version.is_none());
        assert!(after.conversation.pending_extension_request.is_none());
        assert!(after.conversation.pending_extension_deadline.is_none());
        assert_eq!(after.runtime, crate::domain::RuntimeState::Running);
        assert_eq!(
            after.conversation.phase,
            crate::domain::ConversationPhase::Streaming
        );
        assert!(
            after.revision > before.revision,
            "the resource invalidates mutable source access"
        );
        let SubscriptionPoll::Event(minipi_api::events::Event {
            value: BackendEvent::SessionChanged(event),
            ..
        }) = bootstrap.subscription.try_poll().unwrap()
        else {
            panic!("coherent event");
        };
        assert_eq!(
            event.extension_request_version,
            after.extension_request_version
        );
        assert_eq!(event.runtime, after.runtime);
        assert!(event.conversation.pending_extension_request.is_none());
        assert!(
            h.backend
                .snapshot_subscribe(Vec::new(), None)
                .unwrap()
                .snapshot
                .sessions[0]
                .extension_request_version
                .is_none()
        );
        let duplicate = extension_submit(&h, &lease, version, "dialog", answer);
        h.worker.inner.run_once();
        assert_eq!(extension_error(&duplicate), ErrorCode::Rejected);
        assert_eq!(h.trace.lock().unwrap().extension_responses.len(), 1);
        assert!(matches!(
            prompt_outcome(&mut h, respond.id()),
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        ));
        assert_eq!(h.trace.lock().unwrap().extension_responses.len(), 1);
    }
}

#[test]
fn extension_same_id_replacement_rejects_queued_old_answer_and_preserves_new_deadline() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-replacement");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let old = routed_extension(&mut h, &key, "same-id", "input", Some(60_000));
    let queued = extension_submit(
        &h,
        &lease,
        old,
        "same-id",
        ExtensionAnswer::Text("old".into()),
    );
    let new = routed_extension(&mut h, &key, "same-id", "input", Some(60_000));
    assert_ne!(old, new);
    assert_eq!(extension_error(&queued), ErrorCode::StaleRevision);
    let snapshot = public_snapshot(&mut h, &key);
    let deadline = snapshot.conversation.pending_extension_deadline;
    assert_eq!(snapshot.extension_request_version, Some(new));
    for (request, version, answer, code) in [
        ("other", new, ExtensionAnswer::Cancel, ErrorCode::Rejected),
        (
            "same-id",
            old,
            ExtensionAnswer::Cancel,
            ErrorCode::StaleRevision,
        ),
        (
            "same-id",
            minipi_api::identity::ExtensionRequestVersion::new(
                std::num::NonZeroU64::new(u64::MAX).unwrap(),
            ),
            ExtensionAnswer::Cancel,
            ErrorCode::StaleRevision,
        ),
        (
            "same-id",
            new,
            ExtensionAnswer::Confirm(true),
            ErrorCode::InvalidInput,
        ),
    ] {
        let refused = extension_submit(&h, &lease, version, request, answer);
        h.worker.inner.run_once();
        assert_eq!(extension_error(&refused), code);
        let current = public_snapshot(&mut h, &key);
        assert_eq!(current.extension_request_version, Some(new));
        assert_eq!(current.conversation.pending_extension_deadline, deadline);
        assert_eq!(current.runtime, snapshot.runtime);
    }
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
    let fresh = extension_submit(
        &h,
        &lease,
        new,
        "same-id",
        ExtensionAnswer::Text("fresh".into()),
    );
    h.worker.inner.run_once();
    assert!(matches!(
        fresh.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(h.trace.lock().unwrap().extension_responses.len(), 1);
}

#[test]
fn extension_matched_expiry_publishes_running_diagnostic_without_send() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-expiry");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let version = routed_extension(&mut h, &key, "expires", "confirm", Some(0));
    let bootstrap = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    let mismatch = extension_submit(&h, &lease, version, "different", ExtensionAnswer::Cancel);
    h.worker.inner.run_once();
    assert_eq!(extension_error(&mismatch), ErrorCode::Rejected);
    assert!(
        public_snapshot(&mut h, &key)
            .conversation
            .pending_extension_request
            .is_some()
    );
    let reply = extension_submit(
        &h,
        &lease,
        version,
        "expires",
        ExtensionAnswer::Confirm(true),
    );
    h.worker.inner.run_once();
    assert_eq!(extension_error(&reply), ErrorCode::DeadlineExceeded);
    let snapshot = public_snapshot(&mut h, &key);
    assert_eq!(snapshot.runtime, crate::domain::RuntimeState::Running);
    assert_eq!(
        snapshot.conversation.phase,
        crate::domain::ConversationPhase::Streaming
    );
    assert!(snapshot.extension_request_version.is_none());
    assert!(snapshot.conversation.pending_extension_request.is_none());
    assert!(snapshot.conversation.timeline.iter().any(|item| matches!(item, crate::domain::TimelineItem::Diagnostic { message, .. } if message.contains("expires expired"))));
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        minipi_api::events::SubscriptionPoll::Event(_)
    ));
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}

#[test]
fn extension_refusal_retry_cancellation_observer_drop_and_resync_never_replay() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-refusal");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let version = routed_extension(&mut h, &key, "retry", "editor", Some(60_000));
    let initial = public_snapshot(&mut h, &key);
    let runtime = h.worker.state.runtime.test_runtime();
    for error in [
        RuntimeCommandError::Backpressure {
            session_id: key.session.clone(),
            capacity: 1,
        },
        RuntimeCommandError::Disconnected {
            session_id: key.session.clone(),
        },
    ] {
        let expected = if matches!(error, RuntimeCommandError::Backpressure { .. }) {
            ErrorCode::Backpressure
        } else {
            ErrorCode::NotRunning
        };
        runtime.lock().unwrap().send_error = Some(error);
        let refused = extension_submit(
            &h,
            &lease,
            version,
            "retry",
            ExtensionAnswer::Text("text".into()),
        );
        h.worker.inner.run_once();
        assert_eq!(extension_error(&refused), expected);
        let current = public_snapshot(&mut h, &key);
        assert_eq!(
            current.extension_request_version,
            initial.extension_request_version
        );
        assert_eq!(
            current.conversation.pending_extension_deadline,
            initial.conversation.pending_extension_deadline
        );
        assert_eq!(current.runtime, initial.runtime);
    }
    runtime.lock().unwrap().send_error = None;
    let cancelled = extension_submit(&h, &lease, version, "retry", ExtensionAnswer::Cancel);
    assert_eq!(
        h.backend.cancel(cancelled.id()).unwrap(),
        Cancellation::CancelledBeforeExecution
    );
    h.worker.inner.run_once();
    assert_eq!(extension_error(&cancelled), ErrorCode::Cancelled);
    let slow = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    for _ in 0..=super::SUBSCRIPTION_CAPACITY {
        h.worker.publish_session(&key.session).unwrap();
    }
    assert!(matches!(
        slow.subscription.try_poll().unwrap(),
        minipi_api::events::SubscriptionPoll::ResyncRequired { .. }
    ));
    let fresh = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    assert_eq!(
        fresh.snapshot.sessions[0].extension_request_version,
        Some(version)
    );
    assert_eq!(
        fresh.snapshot.sessions[0]
            .conversation
            .pending_extension_deadline,
        initial.conversation.pending_extension_deadline
    );
    let accepted = extension_submit(
        &h,
        &lease,
        version,
        "retry",
        ExtensionAnswer::Text("  later 🦀\n".into()),
    );
    let request = accepted.id().clone();
    drop(accepted);
    drop(fresh);
    h.worker.inner.run_once();
    for _ in 0..3 {
        assert!(matches!(
            prompt_outcome(&mut h, &request),
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        ));
    }
    assert_eq!(h.trace.lock().unwrap().extension_responses.len(), 1);
    assert!(
        public_snapshot(&mut h, &key)
            .extension_request_version
            .is_none()
    );
}

#[test]
fn extension_version_exhaustion_invalidates_identical_replacement_without_wrap_or_send() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-exhaustion");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    h.worker.state.extensions.next_version = u64::MAX - 1;
    let last = routed_extension(&mut h, &key, "same", "confirm", Some(60_000));
    assert_eq!(last.get(), u64::MAX);
    assert_eq!(
        serde_json::to_value(last).unwrap(),
        serde_json::json!(u64::MAX)
    );
    assert_eq!(
        serde_json::from_value::<minipi_api::identity::ExtensionRequestVersion>(serde_json::json!(
            u64::MAX
        ))
        .unwrap(),
        last
    );
    assert!(
        serde_json::from_value::<minipi_api::identity::ExtensionRequestVersion>(serde_json::json!(
            0
        ))
        .is_err()
    );
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"extension_ui_request","id":"same","method":"confirm","timeout":60_000}))),
    });
    h.drain_runtime();
    let current = public_snapshot(&mut h, &key);
    assert!(current.extension_request_version.is_none());
    assert!(current.conversation.pending_extension_request.is_some());
    assert_eq!(h.worker.state.extensions.next_version, u64::MAX);
    let refused = extension_submit(&h, &lease, last, "same", ExtensionAnswer::Confirm(true));
    h.worker.inner.run_once();
    assert_eq!(extension_error(&refused), ErrorCode::StaleRevision);
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}

#[test]
fn extension_actual_lock_deadline_busy_poison_and_generation_admission_are_truthful() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-lock");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let version = routed_extension(&mut h, &key, "lock", "confirm", Some(60_000));
    let original = public_snapshot(&mut h, &key);
    let bootstrap = h.backend.snapshot_subscribe(Vec::new(), None).unwrap();
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let busy = extension_submit(&h, &lease, version, "lock", ExtensionAnswer::Confirm(true));
    h.worker.inner.run_once();
    assert_eq!(extension_error(&busy), ErrorCode::Busy);
    drop(guard);
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(public_snapshot(&mut h, &key).revision, original.revision);
    runtime.lock().unwrap().extension_status_delay = Duration::from_millis(10);
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .pending_extension_deadline = Some(std::time::Instant::now() + Duration::from_millis(2));
    let expired = extension_submit(&h, &lease, version, "lock", ExtensionAnswer::Confirm(true));
    h.worker.inner.run_once();
    assert_eq!(extension_error(&expired), ErrorCode::DeadlineExceeded);
    runtime.lock().unwrap().extension_status_delay = Duration::ZERO;
    let after = public_snapshot(&mut h, &key);
    assert!(after.conversation.pending_extension_request.is_none());
    assert_eq!(after.runtime, crate::domain::RuntimeState::Running);
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Event(_)
    ));
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
    let version = routed_extension(&mut h, &key, "poison", "confirm", None);
    let observed = public_snapshot(&mut h, &key);
    let poisoned = runtime.clone();
    let _ = std::thread::spawn(move || {
        let _guard = poisoned.lock().unwrap();
        panic!("extension backend poison fixture");
    })
    .join();
    let refused = extension_submit(&h, &lease, version, "poison", ExtensionAnswer::Cancel);
    h.worker.inner.run_once();
    assert_eq!(extension_error(&refused), ErrorCode::WorkerFailed);
    let unchanged = public_snapshot(&mut h, &key);
    assert_eq!(
        unchanged.extension_request_version,
        observed.extension_request_version
    );
    assert_eq!(unchanged.revision, observed.revision);
    assert_eq!(
        unchanged.conversation.pending_extension_deadline,
        observed.conversation.pending_extension_deadline
    );
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}

#[test]
fn extension_scope_stale_event_preparation_and_queue_guards_preserve_pending_owner() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-guards");
    let other = open_and_attach(&mut h, "extension-other");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let version = routed_extension(&mut h, &key, "guarded", "confirm", Some(60_000));
    let other_version = routed_extension(&mut h, &other, "guarded", "confirm", Some(60_000));
    let original = public_snapshot(&mut h, &key);
    let mut foreign_service = lease.clone();
    foreign_service.service.epoch += 1;
    let mut foreign_workspace = lease.clone();
    foreign_workspace.session.workspace.workspace = WorkspaceId::parse("foreign").unwrap();
    let mut wrong_generation = lease.clone();
    wrong_generation.generation += 1;
    for (invalid, token, expected) in [
        (foreign_service, version, ErrorCode::StaleService),
        (foreign_workspace, version, ErrorCode::WrongBackend),
        (
            wrong_generation.clone(),
            version,
            ErrorCode::StaleGeneration,
        ),
        (lease.clone(), other_version, ErrorCode::StaleRevision),
    ] {
        let refused = extension_submit(&h, &invalid, token, "guarded", ExtensionAnswer::Cancel);
        h.worker.inner.run_once();
        assert_eq!(extension_error(&refused), expected);
    }
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation: lease.generation + 500,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request","id":"guarded","method":"confirm"}),
        )),
    });
    h.drain_runtime();
    assert_eq!(
        public_snapshot(&mut h, &key).extension_request_version,
        Some(version)
    );
    for workspace in [false, true] {
        let prepared = h
            .backend
            .command(if workspace {
                Command::PrepareWorkspaceRelease {
                    workspace: h.workspace.clone(),
                }
            } else {
                Command::PrepareSessionClose {
                    session: key.clone(),
                }
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(result)) = prepared.try_poll().unwrap() else {
            panic!("actual preparation");
        };
        let token = match result {
            minipi_api::CommandResult::SessionClosePrepared { token, .. } => token,
            minipi_api::CommandResult::Prepared(p) => p.token,
            _ => panic!("preparation token"),
        };
        let refused = extension_submit(
            &h,
            &lease,
            version,
            "guarded",
            ExtensionAnswer::Confirm(true),
        );
        h.worker.inner.run_once();
        assert_eq!(extension_error(&refused), ErrorCode::Busy);
        let cancel = h
            .backend
            .command(if workspace {
                Command::CancelWorkspaceRelease { token }
            } else {
                Command::CancelSessionClose { token }
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let current = public_snapshot(&mut h, &key);
        assert_eq!(current.extension_request_version, Some(version));
        assert_eq!(
            current.conversation.pending_extension_deadline,
            original.conversation.pending_extension_deadline
        );
    }
    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(clear.try_poll().unwrap(), RequestPoll::Pending));
    let stale = extension_submit(
        &h,
        &wrong_generation,
        version,
        "guarded",
        ExtensionAnswer::Cancel,
    );
    let busy = extension_submit(&h, &lease, version, "guarded", ExtensionAnswer::Cancel);
    h.worker.inner.run_once();
    assert_eq!(extension_error(&stale), ErrorCode::StaleGeneration);
    assert_eq!(extension_error(&busy), ErrorCode::Busy);
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
    assert_eq!(
        public_snapshot(&mut h, &key).extension_request_version,
        Some(version)
    );
}

#[test]
fn extension_close_reopen_and_runtime_replacement_never_reuse_old_version() {
    use minipi_api::commands::ExtensionAnswer;
    let mut h = harness();
    let key = open_and_attach(&mut h, "extension-reopen");
    let old_lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let old_version = routed_extension(&mut h, &key, "same", "input", None);
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("close preparation");
    };
    let committed = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.inner.run_once();
    h.run_jobs();
    h.worker.inner.pump();
    assert!(matches!(
        committed.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(!h.worker.state.extensions.pending.contains_key(&key.session));
    let reopened = open_and_attach(&mut h, "extension-reopen");
    assert_eq!(reopened, key);
    let new_lease = h.worker.state.runtime.lease(&key.session).unwrap();
    assert_ne!(old_lease.generation, new_lease.generation);
    let new_version = routed_extension(&mut h, &key, "same", "input", None);
    assert!(new_version.get() > old_version.get());
    let stale = extension_submit(
        &h,
        &old_lease,
        old_version,
        "same",
        ExtensionAnswer::Text("old".into()),
    );
    let stale_token =
        extension_submit(&h, &new_lease, old_version, "same", ExtensionAnswer::Cancel);
    h.worker.inner.run_once();
    assert_eq!(extension_error(&stale), ErrorCode::StaleGeneration);
    assert_eq!(extension_error(&stale_token), ErrorCode::StaleRevision);
    let runtime = h.worker.state.runtime.test_runtime();
    runtime
        .lock()
        .unwrap()
        .start(minipi_agent_protocol::AgentLaunchRequest {
            session: key.session.clone(),
            workspace: h.project_root.to_path_buf(),
            storage_root: Some(h.worker.state.runtime.session_root().to_path_buf()),
            resume: None,
            selection: RecordedSelection::default(),
        })
        .unwrap();
    let actual_replaced =
        extension_submit(&h, &new_lease, new_version, "same", ExtensionAnswer::Cancel);
    h.worker.inner.run_once();
    assert_eq!(
        extension_error(&actual_replaced),
        ErrorCode::StaleGeneration
    );
    assert!(
        public_snapshot(&mut h, &key)
            .conversation
            .pending_extension_request
            .is_some()
    );
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}

#[test]
fn workspace_release_is_a_two_phase_capture() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "release-1");
    let generation = h.worker.attached_generation(&key).unwrap();

    let prepare = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        prepare.try_poll().unwrap()
    else {
        panic!("expected a prepared release");
    };
    assert_eq!(preparation.leases.len(), 1);
    assert_eq!(preparation.leases[0].generation, generation);

    // Validation confirms the exact captured generation.
    let validate = h
        .backend
        .query(Query::ValidateWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseValidated(validated))) =
        validate.try_poll().unwrap()
    else {
        panic!("expected a validated release");
    };
    assert_eq!(validated.leases, preparation.leases);

    // Approval must match the prepared leases exactly.
    let mismatched = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: vec![],
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = mismatched.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleGeneration);

    let approve = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: preparation.leases.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = approve.try_poll().unwrap() else {
        panic!("expected an approval");
    };

    // Progress reports the captured generation as still pending until commit.
    let progress = h
        .backend
        .query(Query::WorkspaceReleaseProgress {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseProgress(progress))) =
        progress.try_poll().unwrap()
    else {
        panic!("expected progress");
    };
    assert_eq!(progress.pending.len(), 1);
    assert!(progress.released.is_empty());

    // Commit waits for the exact-generation terminal stop acknowledgement.
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    h.run_jobs();
    h.worker.inner.pump();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        commit.try_poll().unwrap()
    else {
        panic!("expected a committed release");
    };

    // Cancel of an unknown token is a typed not-found refusal.
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = cancel.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn flush_persistence_reports_a_durable_revision() {
    let mut h = harness();
    let flush = h.backend.command(Command::FlushPersistence).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::PersistenceFlushed { revision })) =
        flush.try_poll().unwrap()
    else {
        panic!("expected a persistence flush");
    };
    // The registry already persisted both registrations at composition, so the
    // durable revision is nonzero and stable across the flush.
    assert!(revision >= 1);

    // A registry mutation advances the durable revision reported by flush.
    let project_root = h.project_root.join("flush-project");
    fs::create_dir_all(&project_root).unwrap();
    let register = h
        .backend
        .command(Command::RegisterProject {
            root: project_root,
            display_name: "Flush".into(),
            description: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = register.try_poll().unwrap() else {
        panic!("expected a registered project");
    };
    let flush = h.backend.command(Command::FlushPersistence).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::PersistenceFlushed { revision: later })) =
        flush.try_poll().unwrap()
    else {
        panic!("expected a persistence flush");
    };
    assert!(later > revision);
}

#[test]
fn query_session_and_settings_project_the_retained_resource() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "project-1");

    let session = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Session(snapshot))) =
        session.try_poll().unwrap()
    else {
        panic!("expected a session snapshot");
    };
    assert_eq!(snapshot.key, key);
    assert_eq!(snapshot.generation, h.worker.attached_generation(&key));

    let settings = h
        .backend
        .query(Query::Settings {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(_))) = settings.try_poll().unwrap()
    else {
        panic!("expected settings");
    };
}

#[test]
fn history_query_returns_an_empty_batch_for_a_dormant_identity() {
    let mut h = harness();
    let key = h.session_key("history-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::History(batch))) =
        history.try_poll().unwrap()
    else {
        panic!("expected a history batch");
    };
    // No session file: the identity has no history, and the batch is empty
    // rather than fabricated.
    assert!(batch.entries.is_empty());

    // History for an identity that was never opened is a typed refusal.
    let missing = h
        .backend
        .query(Query::History {
            session: h.session_key("never-opened"),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = missing.try_poll().unwrap() else {
        panic!("expected a not-open refusal");
    };
    assert_eq!(error.code, ErrorCode::NotOpen);
}

#[test]
fn settings_refresh_reads_the_offline_catalog_without_starting_pi() {
    let mut h = harness();
    // Open but do not attach: a refresh must not start Pi.
    let key = h.session_key("refresh-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        refresh.try_poll().unwrap()
    else {
        panic!("expected a catalog refresh");
    };
    // The refresh performed a real read and never started a runtime.
    assert_eq!(h.worker.attached_generation(&key), None);

    // The settings snapshot reflects the completed catalog read.
    let settings = h
        .backend
        .query(Query::Settings {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(snapshot))) =
        settings.try_poll().unwrap()
    else {
        panic!("expected settings");
    };
    assert!(!snapshot.pending, "the read completed and is not pending");
}

#[test]
fn a_failing_catalog_read_is_a_typed_error() {
    let mut h = harness();
    // Swap in a reader that fails; the same service must report a typed error.
    h.set_offline_reader(Arc::new(|_: &Path| Err("catalog is unreadable".to_owned())));
    let key = h.session_key("refresh-fail");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Retry,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refresh.try_poll().unwrap() else {
        panic!("expected a typed read failure");
    };
    assert_eq!(error.code, ErrorCode::ReadFailed);
}

fn public_snapshot(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
) -> minipi_api::snapshots::SessionSnapshot {
    let query = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Session(snapshot))) =
        query.try_poll().unwrap()
    else {
        panic!("public session query");
    };
    *snapshot
}

fn projection_equivalence(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    subscription: &minipi_api::Subscription<minipi_api::events::BackendEvent>,
) -> minipi_api::snapshots::SessionSnapshot {
    let snapshot = public_snapshot(h, key);
    let settings = h
        .backend
        .query(Query::Settings {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(settings))) =
        settings.try_poll().unwrap()
    else {
        panic!("public settings query");
    };
    assert_eq!(format!("{:?}", snapshot.settings), format!("{settings:?}"));
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let retained = bootstrap
        .snapshot
        .sessions
        .iter()
        .find(|s| s.key == *key)
        .unwrap();
    assert_eq!(format!("{snapshot:?}"), format!("{retained:?}"));
    let mut last = None;
    let mut cursor = None;
    while let minipi_api::SubscriptionPoll::Event(event) = subscription.try_poll().unwrap() {
        assert_eq!(event.cursor.service, bootstrap.snapshot.cursor.service);
        if let Some(previous) = cursor {
            assert!(event.cursor.revision > previous);
        }
        cursor = Some(event.cursor.revision);
        if let minipi_api::events::BackendEvent::SessionChanged(changed) = event.value
            && changed.key == *key
        {
            last = Some(changed);
        }
    }
    let last = last.expect("changed projection published");
    assert_eq!(format!("{snapshot:?}"), format!("{last:?}"));
    snapshot
}

#[test]
fn snapshot_projection_saved_reads_are_independent_and_summary_is_retained() {
    for catalog_first in [false, true] {
        let mut h = harness();
        let key = h.session_key("snapshot-saved");
        let (path, bytes) = h.saved_fixture(&key.session.0);
        let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
        h.held_saved_open(&key);
        let initial = projection_equivalence(&mut h, &key, &observation.subscription);
        assert_eq!(initial.summary.session_file.as_ref(), Some(&path));
        assert_eq!(
            initial.summary.workspace_root,
            fs::canonicalize(&h.project_root).unwrap()
        );
        assert!(initial.opening.as_ref().unwrap().history_loading);
        assert!(initial.settings.catalog_loading);
        assert!(!initial.settings.catalog_loaded);
        let progress = initial.settings.operation.unwrap();
        assert_eq!(
            progress.stage,
            minipi_api::snapshots::SettingsStage::Loading
        );
        assert!(!progress.state_done && !progress.levels_done && progress.history_done);
        let history = h.jobs.lock().unwrap().remove(1).unwrap();
        let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
        let (first, second) = if catalog_first {
            (catalog, history)
        } else {
            (history, catalog)
        };
        first();
        h.worker.inner.pump();
        let middle = projection_equivalence(&mut h, &key, &observation.subscription);
        assert_eq!(
            middle.opening.as_ref().unwrap().history_loading,
            catalog_first
        );
        assert_eq!(middle.settings.catalog_loading, !catalog_first);
        assert_eq!(middle.settings.catalog_loaded, catalog_first);
        second();
        h.worker.inner.pump();
        let final_snapshot = projection_equivalence(&mut h, &key, &observation.subscription);
        assert!(!final_snapshot.opening.as_ref().unwrap().history_loading);
        assert!(
            final_snapshot
                .opening
                .as_ref()
                .unwrap()
                .history_error
                .is_none()
        );
        assert_eq!(
            final_snapshot.opening.as_ref().unwrap().source_revision,
            final_snapshot.revision
        );
        assert_eq!(
            final_snapshot.opening.as_ref().unwrap().incarnation,
            initial.opening.unwrap().incarnation
        );
        assert_eq!(
            final_snapshot.summary.name.as_deref(),
            Some("Exact saved title")
        );
        assert_eq!(
            format!("{:?}", final_snapshot.summary),
            format!("{:?}", h.worker.state.sessions[&key.session].summary())
        );
        assert!(final_snapshot.settings.catalog_loaded);
        assert!(final_snapshot.settings.operation.is_none());
        assert!(
            final_snapshot
                .settings
                .recorded
                .as_ref()
                .unwrap()
                .selected_model
                .is_none()
        );
        let jobs = h.jobs.lock().unwrap().len();
        let source = final_snapshot.revision;
        for _ in 0..3 {
            assert_eq!(public_snapshot(&mut h, &key).revision, source);
            let _ = h.backend.snapshot_subscribe(vec![], None).unwrap();
        }
        assert_eq!(h.jobs.lock().unwrap().len(), jobs);
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        assert!(h.trace.lock().unwrap().commands.is_empty());
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn snapshot_projection_catalog_retry_publishes_loading_error_success_and_explicit_choice() {
    let mut h = harness();
    let key = h.session_key("snapshot-catalog");
    h.set_offline_reader(Arc::new(|_| Err("exact catalog failure 🦀".into())));
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.held_saved_open(&key);
    let initial = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(
        !initial.opening.unwrap().history_loading,
        "pathless history is ready independently of catalog"
    );
    h.run_jobs();
    h.worker.inner.pump();
    let failed = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(!failed.settings.catalog_loading && !failed.settings.catalog_loaded);
    assert_eq!(
        failed.settings.catalog_error.as_deref(),
        Some("exact catalog failure 🦀")
    );
    assert_eq!(
        failed.settings.failure.unwrap().detail,
        "exact catalog failure 🦀"
    );
    h.set_offline_reader(Arc::new(|_| Ok(local_catalog("a"))));
    let retry = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Retry,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(retry.try_poll().unwrap(), RequestPoll::Pending));
    let loading = projection_equivalence(&mut h, &key, &observation.subscription);
    assert_eq!(loading.revision, failed.revision);
    assert!(loading.settings.catalog_loading);
    assert!(loading.settings.catalog_error.is_none());
    assert_eq!(
        loading.settings.operation.unwrap().stage,
        minipi_api::snapshots::SettingsStage::Loading
    );
    h.run_jobs();
    h.worker.inner.pump();
    assert!(matches!(
        retry.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let ready = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(ready.settings.catalog_loaded && !ready.settings.pending);
    let choice = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "p".into(),
                    id: "b".into(),
                },
            ),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        choice.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let chosen = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(chosen.settings.local_explicit);
    assert_eq!(
        chosen
            .settings
            .local
            .unwrap()
            .selected_model
            .unwrap()
            .identity
            .id,
        "b"
    );
    assert!(chosen.settings.confirmed_lease.is_none());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn snapshot_model_levels_use_exact_capabilities_and_current_runtime_override() {
    let mut h = harness();
    h.set_offline_reader(Arc::new(|_| Ok(local_catalog("a"))));
    let key = h.session_key("per-model-levels");
    h.worker.open_session(key.clone()).unwrap();
    h.run_jobs();
    h.worker.pump();
    let snapshot = h.settings_snapshot(&key);
    let levels = |snapshot: &minipi_api::snapshots::SettingsSnapshot, id: &str| {
        snapshot
            .models
            .iter()
            .find(|m| m.identity.id == id)
            .unwrap()
            .levels
            .iter()
            .map(|l| l.0.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(levels(&snapshot, "a"), ["low", "high"]);
    assert_eq!(levels(&snapshot, "b"), ["off"]);
    let settings = &mut h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings;
    settings.levels = vec![minipi_agent_protocol::ThinkingLevel::Low];
    let snapshot = h.settings_snapshot(&key);
    assert_eq!(levels(&snapshot, "a"), ["low"]);
    assert_eq!(levels(&snapshot, "b"), ["off"]);
    let settings = &mut h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings;
    settings.levels_model.as_mut().unwrap().provider = "other-provider".into();
    let snapshot = h.settings_snapshot(&key);
    assert_eq!(levels(&snapshot, "a"), ["low", "high"]);
}

#[test]
fn snapshot_projection_settings_stages_partial_flags_and_absent_catalog_metadata() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "snapshot-stages");
    let generation = h.worker.attached_generation(&key).unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let setter = h.thinking_setter(&key);
    let setting = projection_equivalence(&mut h, &key, &observation.subscription);
    let progress = setting.settings.operation.unwrap();
    assert_eq!(
        progress.stage,
        minipi_api::snapshots::SettingsStage::Setting
    );
    assert!(!progress.state_done && !progress.levels_done && !progress.history_done);
    let deadline = h.worker.state.sessions[&key.session]
        .settings
        .operation
        .as_ref()
        .unwrap()
        .deadline;
    for _ in 0..3 {
        let _ = public_snapshot(&mut h, &key);
    }
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .deadline,
        deadline
    );
    assert_eq!(h.command_count("set_thinking_level"), 1);
    h.reply(&key, generation, &setter, true, None);
    let sync = projection_equivalence(&mut h, &key, &observation.subscription);
    let progress = sync.settings.operation.unwrap();
    assert_eq!(
        progress.stage,
        minipi_api::snapshots::SettingsStage::Synchronizing
    );
    assert!(!progress.state_done && !progress.levels_done && !progress.history_done);
    let state = h.issued("get_state");
    h.reply(&key, generation, &state, true, Some(serde_json::json!({"sessionId":key.session.0,"model":{"provider":"absent","id":"selected","name":" Exact selected 🦀 ","reasoning":false},"thinkingLevel":"off"})));
    let partial = projection_equivalence(&mut h, &key, &observation.subscription);
    let progress = partial.settings.operation.unwrap();
    assert!(progress.state_done && !progress.levels_done && !progress.history_done);
    let metadata = partial.settings.confirmed.unwrap().selected_model.unwrap();
    assert_eq!(metadata.identity.provider, "absent");
    assert_eq!(metadata.identity.id, "selected");
    assert_eq!(metadata.name, " Exact selected 🦀 ");
    assert!(!metadata.reasoning);
    assert!(
        !partial
            .settings
            .models
            .iter()
            .any(|m| m.identity == metadata.identity)
    );
    assert_eq!(
        partial.settings.confirmed_lease.unwrap().generation,
        generation
    );
    let levels = h.issued("get_available_thinking_levels");
    h.reply(
        &key,
        generation,
        &levels,
        true,
        Some(serde_json::json!({"levels":["off"]})),
    );
    let partial = projection_equivalence(&mut h, &key, &observation.subscription);
    let progress = partial.settings.operation.unwrap();
    assert!(progress.state_done && progress.levels_done && !progress.history_done);
    assert_eq!(partial.settings.levels_model.unwrap(), metadata.identity);
    let history = h.issued("get_entries");
    h.reply(
        &key,
        generation,
        &history,
        true,
        Some(serde_json::json!({"entries":[],"leafId":null})),
    );
    let done = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(!done.settings.pending && done.settings.operation.is_none());
    assert_eq!(
        done.settings.confirmed.unwrap().selected_model.unwrap(),
        metadata
    );
    assert!(
        done.settings
            .models
            .iter()
            .all(|model| model.levels.is_empty())
    );
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::process::RuntimeEventKind::Exited { code: Some(0) },
    });
    h.drain_runtime();
    let dormant = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(dormant.settings.confirmed.is_none() && dormant.settings.confirmed_lease.is_none());
    assert_eq!(
        dormant.settings.local.unwrap().selected_model.unwrap(),
        metadata
    );
    assert!(dormant.settings.levels.is_empty() && dormant.settings.levels_model.is_none());
    assert_eq!(h.command_count("set_thinking_level"), 1);
}

#[test]
fn snapshot_projection_prepare_cancel_stale_workers_and_reopen_identity() {
    let mut h = harness();
    let key = h.session_key("snapshot-incarnation");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.held_saved_open(&key);
    let before = projection_equivalence(&mut h, &key, &observation.subscription);
    let history = h.jobs.lock().unwrap().remove(1).unwrap();
    let catalog = h.jobs.lock().unwrap().remove(1).unwrap();
    let prepare = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        prepare.try_poll().unwrap()
    else {
        panic!("prepared");
    };
    let mut interrupted = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(interrupted.transition_prepared);
    let opening = interrupted.opening.as_ref().unwrap();
    assert_ne!(opening.incarnation, before.opening.unwrap().incarnation);
    assert!(!opening.history_loading);
    assert_eq!(
        opening.history_error.as_ref().unwrap().code,
        ErrorCode::ReadFailed
    );
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    // Only the new capture observation changes after actual cancellation. Keep
    // the original complete-snapshot assertion below for every prior field.
    interrupted.transition_prepared = false;
    history();
    catalog();
    h.worker.inner.pump();
    assert_eq!(
        format!("{:?}", public_snapshot(&mut h, &key)),
        format!("{interrupted:?}")
    );
    let query = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(query.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.detail == opening.history_error.as_ref().unwrap().detail)
    );
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("close prepared");
    };
    let close = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        close.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .sessions
            .is_empty()
    );
    let reopen = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        reopen.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let reopened = projection_equivalence(&mut h, &key, &observation.subscription);
    assert_ne!(reopened.opening.unwrap().incarnation, opening.incarnation);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn snapshot_projection_history_error_preserves_held_catalog_and_retry_error_details() {
    let mut h = harness();
    let key = h.session_key("snapshot-history-error");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.held_saved_open(&key);
    fs::remove_file(&path).unwrap();
    h.run_held_job(1);
    h.worker.inner.pump();
    let failed = projection_equivalence(&mut h, &key, &observation.subscription);
    let opening = failed.opening.unwrap();
    assert!(!opening.history_loading);
    let error = opening.history_error.unwrap();
    assert_eq!(error.code, ErrorCode::ReadFailed);
    assert_eq!(
        error.resource,
        Some(Box::new(minipi_api::identity::ResourceKey::Session(
            key.clone()
        )))
    );
    assert!(failed.settings.catalog_loading && failed.settings.pending);
    assert_eq!(
        failed.settings.operation.unwrap().stage,
        minipi_api::snapshots::SettingsStage::Loading
    );
    let query = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(query.try_poll().unwrap(), RequestPoll::Ready(Err(actual)) if actual == error)
    );
    h.run_held_job(1);
    h.worker.inner.pump();
    let catalog = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(catalog.settings.catalog_loaded && !catalog.settings.catalog_loading);
    assert_eq!(catalog.opening.unwrap().history_error.unwrap(), error);
    fs::write(&path, &bytes).unwrap();
    let retry = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Retry,
        })
        .unwrap();
    h.worker.inner.run_once();
    let loading = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(loading.opening.as_ref().unwrap().history_loading);
    assert!(loading.opening.unwrap().history_error.is_none());
    h.run_jobs();
    h.worker.inner.pump();
    assert!(matches!(
        retry.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let restored = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(restored.opening.as_ref().unwrap().history_error.is_none());
    assert!(!restored.opening.unwrap().history_loading);
    let unknown = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: Some("unavailable".into()),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(unknown.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected && error.detail == "History cursor is unavailable; request full history" && error.resource == Some(Box::new(minipi_api::identity::ResourceKey::Session(key))))
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn snapshot_projection_real_subscription_overflow_resync_never_replays_local_choices() {
    let mut h = harness();
    h.set_offline_reader(Arc::new(|_| Ok(local_catalog("a"))));
    let key = h.session_key("snapshot-resync");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let slow = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let before = slow.snapshot.cursor;
    for _ in 0..257 {
        let choice = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Model(
                    minipi_api::commands::ModelChoice {
                        provider: "p".into(),
                        id: "a".into(),
                    },
                ),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            choice.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
    let minipi_api::SubscriptionPoll::ResyncRequired { cursor } =
        slow.subscription.try_poll().unwrap()
    else {
        panic!("overflow requires resync");
    };
    assert_eq!(cursor.service, before.service);
    assert!(cursor.revision > before.revision);
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let retained = &fresh.snapshot.sessions[0];
    assert!(retained.settings.local_explicit);
    assert_eq!(
        format!("{retained:?}"),
        format!("{:?}", public_snapshot(&mut h, &key))
    );
    assert!(matches!(
        fresh.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .cursor,
        fresh.snapshot.cursor
    );
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn context_window_projection_preserves_integer_capacity_and_origin() {
    let cases = [
        (None, None),
        (Some(serde_json::Value::Null), None),
        (Some(serde_json::json!(-1)), None),
        (Some(serde_json::json!(1.5)), None),
        (Some(serde_json::json!(256.0)), None),
        (Some(serde_json::json!("256")), None),
        (Some(serde_json::json!(true)), None),
        (
            Some(serde_json::from_str("18446744073709551616").unwrap()),
            None,
        ),
        (Some(serde_json::json!(0)), Some(0)),
        (Some(serde_json::json!(256)), Some(256)),
        (Some(serde_json::json!(u64::MAX)), Some(u64::MAX)),
    ];
    for (value, expected) in cases {
        let mut raw = serde_json::json!({"provider":" exact provider ","id":"shared","name":" Exact 🦀 ","reasoning":true});
        if let Some(value) = value {
            raw["contextWindow"] = value;
        }
        let model = crate::test_support::decode_agent_model(raw.clone()).unwrap();
        let catalog = super::model_option(&model);
        let selection = crate::test_support::decode_agent_selection(serde_json::json!({
            "sessionId":"capacity", "model":raw, "thinkingLevel":"low"
        }))
        .unwrap();
        let selected = super::selection_from_snapshot(&selection);
        let metadata = selected.selected_model.unwrap();
        assert_eq!(catalog.context_window, expected);
        assert_eq!(metadata.context_window, expected);
        assert_eq!(catalog.identity, metadata.identity);
        assert_eq!(metadata.identity.provider, model.provider);
        assert_eq!(metadata.identity.id, model.id);
        assert_eq!(metadata.name, model.name);
        assert_eq!(catalog.name, model.name);
        assert!(metadata.reasoning && catalog.reasoning);
        assert_eq!(selected.thinking.unwrap().0, "low");
        assert!(catalog.levels.is_empty());
    }
}

#[test]
fn context_window_local_selection_keeps_its_capacity_across_catalog_refresh_and_overflow() {
    use minipi_api::commands::{ModelChoice, SettingsIntent};
    let mut h = harness();
    let catalog = |capacity| {
        let mut catalog = local_catalog("a");
        catalog.models[0]
            .metadata
            .insert("contextWindow".into(), serde_json::json!(capacity));
        catalog.models[1]
            .metadata
            .insert("contextWindow".into(), serde_json::json!(0));
        let mut other = catalog.models[0].clone();
        other.provider = "other".into();
        other
            .metadata
            .insert("contextWindow".into(), serde_json::json!(u64::MAX));
        catalog.models.push(other);
        catalog
    };
    let initial = catalog(256);
    h.set_offline_reader(Arc::new(move |_| Ok(initial.clone())));
    let key = h.session_key("capacity-local");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let choice = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "a".into(),
            }),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        choice.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let chosen = projection_equivalence(&mut h, &key, &observation.subscription);
    assert_eq!(
        chosen
            .settings
            .local
            .unwrap()
            .selected_model
            .unwrap()
            .context_window,
        Some(256)
    );
    let refreshed = catalog(512);
    h.set_offline_reader(Arc::new(move |_| Ok(refreshed.clone())));
    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        refresh.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let refreshed = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(refreshed.settings.local_explicit);
    assert_eq!(
        refreshed
            .settings
            .local
            .unwrap()
            .selected_model
            .unwrap()
            .context_window,
        Some(256)
    );
    let models = &refreshed.settings.models;
    assert_eq!(
        models
            .iter()
            .find(|m| m.identity.provider == "p" && m.identity.id == "a")
            .unwrap()
            .context_window,
        Some(512)
    );
    assert_eq!(
        models
            .iter()
            .find(|m| m.identity.provider == "other" && m.identity.id == "a")
            .unwrap()
            .context_window,
        Some(u64::MAX)
    );
    assert_eq!(
        models
            .iter()
            .find(|m| m.identity.id == "b")
            .unwrap()
            .context_window,
        Some(0)
    );
    assert!(refreshed.settings.confirmed.is_none() && refreshed.settings.confirmed_lease.is_none());
    let slow = h.backend.snapshot_subscribe(vec![], None).unwrap();
    for _ in 0..257 {
        h.worker.publish_session(&key.session).unwrap();
    }
    assert!(matches!(
        slow.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::ResyncRequired { .. }
    ));
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(
        format!("{:?}", fresh.snapshot.sessions[0]),
        format!("{:?}", public_snapshot(&mut h, &key))
    );
    let cursor = fresh.snapshot.cursor;
    for _ in 0..3 {
        let snapshot = public_snapshot(&mut h, &key);
        assert_eq!(
            snapshot
                .settings
                .local
                .unwrap()
                .selected_model
                .unwrap()
                .context_window,
            Some(256)
        );
        assert_eq!(
            h.backend
                .snapshot_subscribe(vec![], None)
                .unwrap()
                .snapshot
                .cursor,
            cursor
        );
        assert!(matches!(
            choice.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn context_window_confirmed_origin_and_used_tokens_survive_public_observation() {
    for (provider, capacity) in [("p", None), ("p", Some(0)), ("absent", Some(u64::MAX))] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "capacity-confirmed");
        let generation = h.worker.attached_generation(&key).unwrap();
        h.worker.state.sessions.get_mut(&key.session).unwrap().settings.models = vec![
            crate::test_support::decode_agent_model(serde_json::json!({"provider":"p","id":"m","name":"Catalog","reasoning":false,"contextWindow":256})).unwrap()
        ];
        let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let setter = h.thinking_setter(&key);
        h.reply(&key, generation, &setter, true, None);
        let state = h.issued("get_state");
        let mut model = serde_json::json!({"provider":provider,"id":"m","name":" Exact confirmed 🦀 ","reasoning":true});
        if let Some(capacity) = capacity {
            model["contextWindow"] = serde_json::json!(capacity);
        }
        let payload =
            serde_json::json!({"sessionId":key.session.0,"model":model,"thinkingLevel":"low"});
        let before = format!("{:?}", public_snapshot(&mut h, &key));
        h.reply(&key, generation + 1, &state, true, Some(payload.clone()));
        assert_eq!(format!("{:?}", public_snapshot(&mut h, &key)), before);
        h.reply(&key, generation, &state, true, Some(payload));
        let models = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Refresh,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(models.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
        let levels = h.issued("get_available_thinking_levels");
        let history = h.issued("get_entries");
        let partial = projection_equivalence(&mut h, &key, &observation.subscription);
        let selected = partial
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .selected_model
            .as_ref()
            .unwrap();
        assert_eq!(selected.context_window, capacity);
        assert_eq!(selected.identity.provider, provider);
        assert_eq!(selected.name, " Exact confirmed 🦀 ");
        assert!(selected.reasoning);
        assert_eq!(partial.settings.models[0].context_window, Some(256));
        assert_eq!(partial.settings.models[0].identity.id, selected.identity.id);
        assert_eq!(
            partial.settings.models[0].identity.provider == selected.identity.provider,
            provider == "p"
        );
        assert_eq!(
            partial
                .settings
                .confirmed_lease
                .as_ref()
                .unwrap()
                .generation,
            generation
        );
        assert_eq!(
            partial.settings.confirmed_lease.as_ref().unwrap().service,
            h.backend.identity()
        );
        let deadline = h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .deadline;
        let sends = h.trace.lock().unwrap().commands.len();
        let starts = h.trace.lock().unwrap().start_calls;
        let jobs = h.jobs.lock().unwrap().len();
        for _ in 0..3 {
            assert_eq!(
                format!("{:?}", public_snapshot(&mut h, &key)),
                format!("{partial:?}")
            );
            let _ = h.settings_snapshot(&key);
            let _ = h.backend.snapshot_subscribe(vec![], None).unwrap();
        }
        assert_eq!(
            h.worker.state.sessions[&key.session]
                .settings
                .operation
                .as_ref()
                .unwrap()
                .deadline,
            deadline
        );
        assert_eq!(h.trace.lock().unwrap().commands.len(), sends);
        assert_eq!(h.trace.lock().unwrap().start_calls, starts);
        assert_eq!(h.jobs.lock().unwrap().len(), jobs);
        h.reply(
            &key,
            generation,
            &levels,
            true,
            Some(serde_json::json!({"levels":["low","high"]})),
        );
        h.reply(&key, generation, &history, true, Some(serde_json::json!({"entries":[{"id":"usage","type":"message","message":{"role":"assistant","content":[],"usage":{"input":100,"cacheRead":20,"cacheWrite":3,"totalTokens":999}}}],"leafId":"usage"})));
        let done = projection_equivalence(&mut h, &key, &observation.subscription);
        assert_eq!(done.conversation.context_tokens, Some(123));
        assert_eq!(
            done.settings
                .confirmed
                .unwrap()
                .selected_model
                .unwrap()
                .context_window,
            capacity
        );
        assert!(!done.settings.pending);
        assert!(done.settings.failure.is_none());
        assert_eq!(h.command_count("set_thinking_level"), 1);
        assert_eq!(h.command_count("get_state"), 2); // automatic plus setter confirmation
        assert_eq!(h.command_count("get_entries"), 2);
        let slow = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let sends = h.trace.lock().unwrap().commands.len();
        for _ in 0..257 {
            h.worker.publish_session(&key.session).unwrap();
        }
        assert!(matches!(
            slow.subscription.try_poll().unwrap(),
            minipi_api::SubscriptionPoll::ResyncRequired { .. }
        ));
        let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
        assert_eq!(
            fresh.snapshot.sessions[0].conversation.context_tokens,
            Some(123)
        );
        assert_eq!(
            fresh.snapshot.sessions[0]
                .settings
                .confirmed
                .as_ref()
                .unwrap()
                .selected_model
                .as_ref()
                .unwrap()
                .context_window,
            capacity
        );
        assert_eq!(
            format!("{:?}", fresh.snapshot.sessions[0]),
            format!("{:?}", public_snapshot(&mut h, &key))
        );
        assert_eq!(h.trace.lock().unwrap().commands.len(), sends);
    }
}

#[test]
fn context_window_observation_retains_real_opening_work_and_original_completion() {
    let mut h = harness();
    let key = h.session_key("capacity-held");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let open = h.held_saved_open(&key);
    let before = projection_equivalence(&mut h, &key, &observation.subscription);
    let deadline = h.worker.state.sessions[&key.session]
        .settings
        .operation
        .as_ref()
        .unwrap()
        .deadline;
    let jobs = h.jobs.lock().unwrap().len();
    for _ in 0..3 {
        assert_eq!(
            format!("{:?}", public_snapshot(&mut h, &key)),
            format!("{before:?}")
        );
        let _ = h.backend.snapshot_subscribe(vec![], None).unwrap();
        assert!(matches!(
            open.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
    }
    assert_eq!(h.jobs.lock().unwrap().len(), jobs);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .deadline,
        deadline
    );
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
    h.run_jobs();
    h.worker.inner.pump();
    let done = projection_equivalence(&mut h, &key, &observation.subscription);
    assert!(done.settings.recorded.unwrap().selected_model.is_none());
    assert!(!done.opening.unwrap().history_loading);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
}

fn editor_event(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    generation: u64,
    raw: serde_json::Value,
) {
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
}

fn editor_arrival(h: &mut Harness, key: &minipi_api::SessionKey, text: &str) {
    let generation = h.worker.attached_generation(key).unwrap();
    editor_event(
        h,
        key,
        generation,
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":text}),
    );
}

#[test]
fn editor_observation_exact_empty_identical_and_tolerant_codec_share_public_projection() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-codec");
    let initial = public_snapshot(&mut h, &key);
    assert!(initial.editor_text.is_none());
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let mut previous = 0;
    for text in [" \t exact é 🦀\n", " \t exact é 🦀\n", ""] {
        editor_arrival(&mut h, &key, text);
        let snapshot = projection_equivalence(&mut h, &key, &observation.subscription);
        let editor = snapshot.editor_text.unwrap();
        assert_eq!(editor.lease, lease);
        assert_eq!(editor.text, text);
        assert_eq!(editor.version.get(), previous + 1);
        previous = editor.version.get();
        assert_eq!(snapshot.revision, initial.revision);
        assert_eq!(
            format!("{:?}", snapshot.transcript),
            format!("{:?}", initial.transcript)
        );
        assert_eq!(h.worker.state.sessions[&key.session].drafts().prompt, text);
    }
    for raw in [
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text"}),
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":null}),
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":[]}),
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":123}),
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":false}),
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":{}}),
    ] {
        let crate::pi::protocol::DecodedRecord::Event(decoded) =
            crate::pi::protocol::decode_record(raw.clone())
        else {
            panic!("known event");
        };
        assert!(
            matches!(*decoded, crate::pi::protocol::PiEvent::ExtensionEditorText { ref text, raw: ref retained } if text.is_empty() && *retained == raw)
        );
        editor_event(&mut h, &key, lease.generation, raw);
        let snapshot = projection_equivalence(&mut h, &key, &observation.subscription);
        let editor = snapshot.editor_text.unwrap();
        assert_eq!(editor.text, "");
        assert_eq!(editor.version.get(), previous + 1);
        previous += 1;
        assert_eq!(snapshot.revision, initial.revision);
    }
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}

#[test]
fn editor_observation_reads_overflow_and_unrelated_events_preserve_real_owners() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-read");
    editor_arrival(&mut h, &key, "retained");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let queue = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(queue.try_poll().unwrap(), RequestPoll::Pending));
    let queue_deadline = h.worker.state.queue_controls[&key.session].deadline;
    let dialog = routed_extension(&mut h, &key, "independent", "confirm", Some(60_000));
    let before = public_snapshot(&mut h, &key);
    let sequence = h.worker.state.editor_text.sequence();
    let sends = h.trace.lock().unwrap().commands.clone();
    let starts = h.trace.lock().unwrap().start_calls;
    let jobs = h.jobs.lock().unwrap().len();
    let slow = h.backend.snapshot_subscribe(vec![], None).unwrap();
    for _ in 0..3 {
        let query = h
            .backend
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        let request = query.id().clone();
        h.worker.inner.run_once();
        assert!(
            matches!(query.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) if format!("{snapshot:?}") == format!("{before:?}"))
        );
        assert_eq!(request.service, h.backend.identity());
        assert_eq!(
            format!(
                "{:?}",
                h.backend
                    .snapshot_subscribe(vec![], None)
                    .unwrap()
                    .snapshot
                    .sessions[0]
            ),
            format!("{before:?}")
        );
        assert!(matches!(queue.try_poll().unwrap(), RequestPoll::Pending));
    }
    for _ in 0..257 {
        h.worker.publish_session(&key.session).unwrap();
    }
    assert!(matches!(
        slow.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::ResyncRequired { .. }
    ));
    drop(slow);
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(
        format!("{:?}", fresh.snapshot.sessions[0]),
        format!("{before:?}")
    );
    assert_eq!(h.worker.state.editor_text.sequence(), sequence);
    assert_eq!(
        h.worker.state.queue_controls[&key.session].deadline,
        queue_deadline
    );
    assert_eq!(
        fresh.snapshot.sessions[0]
            .conversation
            .pending_extension_deadline,
        before.conversation.pending_extension_deadline
    );
    assert_eq!(
        fresh.snapshot.sessions[0].extension_request_version,
        Some(dialog)
    );
    assert_eq!(h.trace.lock().unwrap().commands, sends);
    assert_eq!(h.trace.lock().unwrap().start_calls, starts);
    assert_eq!(h.jobs.lock().unwrap().len(), jobs);
    editor_event(
        &mut h,
        &key,
        lease.generation,
        serde_json::json!({"type":"extension_ui_request","method":"setStatus","key":"other","text":"unrelated"}),
    );
    assert_eq!(
        public_snapshot(&mut h, &key).editor_text,
        before.editor_text
    );
    assert!(matches!(queue.try_poll().unwrap(), RequestPoll::Pending));
}

#[test]
fn editor_observation_refused_routes_and_direct_reducer_never_allocate_or_publish() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-route");
    editor_arrival(&mut h, &key, "valid");
    let before = public_snapshot(&mut h, &key);
    let sequence = h.worker.state.editor_text.sequence();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let generation = before.generation.unwrap();
    for (owner, generation) in [
        (key.clone(), generation + 1),
        (h.session_key("foreign"), generation),
    ] {
        editor_event(
            &mut h,
            &owner,
            generation,
            serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"refused"}),
        );
    }
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .apply_session_event(
            (crate::pi::protocol::PiEvent::ExtensionEditorText {
                text: "legacy-only".into(),
                raw: serde_json::Value::Null,
            })
            .into(),
        );
    assert_eq!(
        format!("{:?}", public_snapshot(&mut h, &key)),
        format!("{before:?}")
    );
    assert_eq!(h.worker.state.editor_text.sequence(), sequence);
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts().prompt,
        "legacy-only"
    );
}

#[test]
fn editor_observation_successful_preparations_cancel_and_multiple_owners_do_not_resurrect() {
    for workspace in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "editor-prepare");
        editor_arrival(&mut h, &key, "before prepare");
        let old = public_snapshot(&mut h, &key).editor_text.unwrap();
        let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let mut tokens = Vec::new();
        for _ in 0..2 {
            let command = if workspace {
                Command::PrepareWorkspaceRelease {
                    workspace: h.workspace.clone(),
                }
            } else {
                Command::PrepareSessionClose {
                    session: key.clone(),
                }
            };
            let handle = h.backend.command(command).unwrap();
            h.worker.inner.run_once();
            let RequestPoll::Ready(Ok(result)) = handle.try_poll().unwrap() else {
                panic!("successful preparation");
            };
            tokens.push(match result {
                minipi_api::CommandResult::Prepared(preparation) => preparation.token,
                minipi_api::CommandResult::SessionClosePrepared { token, .. } => token,
                _ => panic!("preparation token"),
            });
        }
        assert!(
            projection_equivalence(&mut h, &key, &observation.subscription)
                .editor_text
                .is_none()
        );
        for token in tokens {
            editor_arrival(&mut h, &key, "prepared refusal");
            assert!(public_snapshot(&mut h, &key).editor_text.is_none());
            assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
            let command = if workspace {
                Command::CancelWorkspaceRelease { token }
            } else {
                Command::CancelSessionClose { token }
            };
            let handle = h.backend.command(command).unwrap();
            h.worker.inner.run_once();
            assert!(matches!(
                handle.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            assert!(public_snapshot(&mut h, &key).editor_text.is_none());
        }
        editor_arrival(&mut h, &key, "after cancel");
        let new = projection_equivalence(&mut h, &key, &observation.subscription)
            .editor_text
            .unwrap();
        assert_eq!(new.version.get(), old.version.get() + 1);
        assert_eq!(new.lease, old.lease);
        assert_eq!(h.trace.lock().unwrap().start_calls, 1);
        assert_eq!(h.command_count("prompt"), 1);
    }
}

#[test]
fn editor_observation_failed_actual_preparation_capture_preserves_text_and_publication() {
    for workspace in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "editor-failed-prepare");
        editor_arrival(&mut h, &key, "must survive failure");
        let before = public_snapshot(&mut h, &key);
        let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
        let runtime = h.worker.state.runtime.test_runtime();
        let held = runtime.lock().unwrap();
        let command = if workspace {
            Command::PrepareWorkspaceRelease {
                workspace: h.workspace.clone(),
            }
        } else {
            Command::PrepareSessionClose {
                session: key.clone(),
            }
        };
        let handle = h.backend.command(command).unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
        drop(held);
        assert!(h.worker.state.session_closes.is_empty());
        assert!(h.worker.state.workspace_releases.is_empty());
        let after = public_snapshot(&mut h, &key);
        assert_eq!(after.editor_text, before.editor_text);
        assert_eq!(
            h.worker.state.editor_text.sequence(),
            before.editor_text.as_ref().unwrap().version.get()
        );
        let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
        assert_eq!(fresh.snapshot.sessions[0].editor_text, before.editor_text);
        while let minipi_api::SubscriptionPoll::Event(event) =
            observation.subscription.try_poll().unwrap()
        {
            if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
                assert_eq!(snapshot.editor_text, before.editor_text);
            }
        }
        editor_arrival(&mut h, &key, "eligible again");
        assert_eq!(
            public_snapshot(&mut h, &key)
                .editor_text
                .unwrap()
                .version
                .get(),
            before.editor_text.unwrap().version.get() + 1
        );
    }
}

#[test]
fn editor_observation_lifecycle_exit_idle_quarantine_close_and_resource_refusal_retire_once() {
    for transition in ["exit", "idle", "quarantine", "close", "resource"] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "editor-lifecycle");
        editor_arrival(&mut h, &key, "live");
        let before = public_snapshot(&mut h, &key);
        let generation = before.generation.unwrap();
        let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
        match transition {
            "exit" => h.trace.lock().unwrap().events.push(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: key.session.clone(),
                generation,
                kind: crate::pi::process::RuntimeEventKind::Exited { code: None },
            }),
            "idle" => {
                h.worker.state.runtime.set_active_work(&key.session, false);
                assert_eq!(
                    h.worker
                        .state
                        .runtime
                        .tick_idle(std::time::Instant::now(), Duration::ZERO)
                        .len(),
                    1
                );
            }
            "quarantine" => h.worker.state.runtime.quarantine(&key.session, generation),
            "close" => h
                .worker
                .state
                .runtime
                .close_session(&key.session, Some(generation)),
            "resource" => {
                let resource = h.worker.state.sessions.get_mut(&key.session).unwrap();
                resource.request_close(std::time::Instant::now());
                resource
                    .confirm_stop_and_close(std::time::Instant::now())
                    .unwrap();
            }
            _ => unreachable!(),
        }
        h.drain_runtime();
        assert!(
            projection_equivalence(&mut h, &key, &observation.subscription)
                .editor_text
                .is_none()
        );
        editor_event(
            &mut h,
            &key,
            generation,
            serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"late"}),
        );
        assert!(public_snapshot(&mut h, &key).editor_text.is_none());
        assert_eq!(
            h.worker.state.editor_text.sequence(),
            before.editor_text.unwrap().version.get()
        );
        assert!(matches!(
            observation.subscription.try_poll().unwrap(),
            minipi_api::SubscriptionPoll::Empty
        ));
    }
}

#[test]
fn editor_observation_close_reopen_replacement_and_retirement_keep_service_sequence() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-reopen");
    editor_arrival(&mut h, &key, "old");
    let old = public_snapshot(&mut h, &key).editor_text.unwrap();
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("prepare close");
    };
    let close = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(close.try_poll().unwrap(), RequestPoll::Pending));
    h.drain_runtime();
    assert!(matches!(
        close.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .sessions
            .is_empty()
    );
    let key = open_and_attach(&mut h, "editor-reopen");
    assert!(public_snapshot(&mut h, &key).editor_text.is_none());
    editor_arrival(&mut h, &key, "new");
    let new = public_snapshot(&mut h, &key).editor_text.unwrap();
    assert!(new.lease.generation > old.lease.generation);
    assert_eq!(new.version.get(), old.version.get() + 1);
    let runtime = h.worker.state.runtime.test_runtime();
    runtime
        .lock()
        .unwrap()
        .running
        .insert(key.session.clone(), new.lease.generation + 1);
    h.worker
        .state
        .runtime
        .attach_started_runtime(&key.session, new.lease.generation + 1)
        .unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.worker.inner.pump();
    assert!(
        projection_equivalence(&mut h, &key, &observation.subscription)
            .editor_text
            .is_none()
    );
    editor_arrival(&mut h, &key, "replacement");
    let replacement = public_snapshot(&mut h, &key).editor_text.unwrap();
    assert_eq!(replacement.version.get(), new.version.get() + 1);
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    h.worker.inner.pump();
    assert!(h.worker.state.editor_text.snapshot(&key.session).is_none());
    let mut invalidated = false;
    while let minipi_api::SubscriptionPoll::Event(event) =
        observation.subscription.try_poll().unwrap()
    {
        if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
            assert!(snapshot.editor_text.is_none());
            invalidated = true;
        }
    }
    assert!(invalidated);
    assert_eq!(
        h.worker.state.editor_text.sequence(),
        replacement.version.get()
    );
    assert_eq!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .err()
            .unwrap()
            .code,
        ErrorCode::Closed
    );
}

#[test]
fn editor_observation_first_attachment_pump_survives_opening_token_transition() {
    let mut h = harness();
    let key = h.session_key("editor-first-pump");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    h.run_jobs();
    let runtime = h.worker.state.runtime.test_runtime();
    let generation = runtime.lock().unwrap().running[&key.session];
    h.worker.state.runtime.drain(Duration::from_millis(4));
    let before = public_snapshot(&mut h, &key);
    assert!(before.generation.is_none());
    h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(), generation, kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"first attached event"}))) });
    h.run_jobs();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.worker.inner.pump();
    let after = projection_equivalence(&mut h, &key, &observation.subscription);
    assert_ne!(
        after.opening.unwrap().incarnation,
        before.opening.unwrap().incarnation
    );
    let editor = after.editor_text.unwrap();
    assert_eq!(editor.text, "first attached event");
    assert_eq!(editor.lease.generation, generation);
    assert_eq!(
        editor.lease,
        h.worker.state.runtime.lease(&key.session).unwrap()
    );
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
    ));
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
}

#[test]
fn editor_observation_checked_exhaustion_invalidates_only_eligible_affected_owner_once() {
    let mut h = harness();
    let first = open_and_attach(&mut h, "editor-max-first");
    let second = open_and_attach(&mut h, "editor-max-second");
    h.worker
        .state
        .editor_text
        .advance_clean_sequence(u64::MAX - 2);
    editor_arrival(&mut h, &first, "unaffected");
    editor_arrival(&mut h, &second, "final valid");
    let one = public_snapshot(&mut h, &first).editor_text.unwrap();
    let two = public_snapshot(&mut h, &second).editor_text.unwrap();
    assert_eq!(one.version.get(), u64::MAX - 1);
    assert_eq!(two.version.get(), u64::MAX);
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    editor_event(
        &mut h,
        &first,
        one.lease.generation + 1,
        serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"stale"}),
    );
    assert_eq!(
        public_snapshot(&mut h, &first).editor_text,
        Some(one.clone())
    );
    assert_eq!(public_snapshot(&mut h, &second).editor_text, Some(two));
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    editor_arrival(&mut h, &second, "cannot allocate");
    assert!(
        projection_equivalence(&mut h, &second, &observation.subscription)
            .editor_text
            .is_none()
    );
    for _ in 0..2 {
        editor_arrival(&mut h, &second, "still refused");
    }
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(public_snapshot(&mut h, &first).editor_text, Some(one));
    assert!(public_snapshot(&mut h, &second).editor_text.is_none());
    assert_eq!(h.worker.state.editor_text.sequence(), u64::MAX);
    assert_eq!(h.trace.lock().unwrap().start_calls, 2);
    assert_eq!(h.command_count("prompt"), 2);
}

#[test]
fn editor_observation_settings_and_history_keep_issued_receipts_and_original_deadline() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-settings");
    editor_arrival(&mut h, &key, "retained through synchronization");
    let original = public_snapshot(&mut h, &key).editor_text.unwrap();
    let generation = original.lease.generation;
    let setter = h.thinking_setter(&key);
    h.reply(&key, generation, &setter, true, None);
    let state = h.issued("get_state");
    let before = public_snapshot(&mut h, &key);
    let deadline = h.worker.state.sessions[&key.session]
        .settings
        .operation
        .as_ref()
        .unwrap()
        .deadline;
    let sends = h.trace.lock().unwrap().commands.clone();
    let starts = h.trace.lock().unwrap().start_calls;
    let jobs = h.jobs.lock().unwrap().len();
    for _ in 0..3 {
        assert_eq!(
            format!("{:?}", public_snapshot(&mut h, &key)),
            format!("{before:?}")
        );
        assert_eq!(
            h.backend
                .snapshot_subscribe(vec![], None)
                .unwrap()
                .snapshot
                .sessions[0]
                .editor_text,
            Some(original.clone())
        );
        let handle = h
            .backend
            .query(Query::History {
                session: key.clone(),
                since: None,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Ok(QueryResult::History(_)))
        ));
    }
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .deadline,
        deadline
    );
    assert_eq!(h.trace.lock().unwrap().commands, sends);
    assert_eq!(h.trace.lock().unwrap().start_calls, starts);
    assert_eq!(h.jobs.lock().unwrap().len(), jobs);
    h.reply(&key, generation, &state, true, Some(serde_json::json!({"sessionId":key.session.0,"model":{"provider":"p","id":"a","name":"A","reasoning":true},"thinkingLevel":"low"})));
    let levels = h.issued("get_available_thinking_levels");
    let history = h.issued("get_entries");
    assert!(h.worker.state.runtime.history_pending(&key.session));
    let partial = public_snapshot(&mut h, &key);
    let sends = h.trace.lock().unwrap().commands.clone();
    for _ in 0..3 {
        assert_eq!(
            format!("{:?}", public_snapshot(&mut h, &key)),
            format!("{partial:?}")
        );
        let _ = h.backend.snapshot_subscribe(vec![], None).unwrap();
        assert!(h.worker.state.runtime.history_pending(&key.session));
    }
    assert_eq!(h.trace.lock().unwrap().commands, sends);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .deadline,
        deadline
    );
    h.reply(
        &key,
        generation,
        &levels,
        true,
        Some(serde_json::json!({"levels":["low","high"]})),
    );
    h.reply(
        &key,
        generation,
        &history,
        true,
        Some(serde_json::json!({"entries":[],"leafId":null})),
    );
    let done = public_snapshot(&mut h, &key);
    assert!(!done.settings.pending);
    assert!(done.settings.failure.is_none());
    assert_eq!(done.editor_text, Some(original));
    assert_eq!(h.command_count("set_thinking_level"), 1);
    assert_eq!(h.command_count("get_entries"), 2); // automatic plus setter history
}

#[test]
fn editor_retirement_held_admission_refuses_retained_batch_and_invalidates_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-retirement-held");
    editor_arrival(&mut h, &key, "old exact text");
    let old = public_snapshot(&mut h, &key).editor_text.unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let original = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(),
        generation: old.lease.generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"retained retirement arrival"}),
        )),
    });
    h.worker.state.runtime.drain(Duration::from_millis(4));
    h.run_jobs();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    let outcome = h
        .backend
        .query(Query::RequestOutcome {
            request: original.id().clone(),
        })
        .unwrap();
    let backend = LocalBackend {
        inner: Arc::clone(&h.backend.inner),
    };
    backend
        .test_with_admission_held(|_| {
            h.worker.inner.pump();
            assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
            assert!(h.worker.state.editor_text.snapshot(&key.session).is_none());
        })
        .unwrap();
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) if snapshot.editor_text.is_none())
    );
    assert!(matches!(
        outcome.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::RequestOutcome(_)))
    ));
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts().prompt,
        "retained retirement arrival"
    );
    let mut invalidations = 0;
    while let minipi_api::SubscriptionPoll::Event(event) =
        observation.subscription.try_poll().unwrap()
    {
        if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
            assert!(snapshot.editor_text.is_none());
            invalidations += 1;
        }
    }
    assert_eq!(invalidations, 1);
    let retained = h
        .backend
        .inner
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::MIN, None)
        .unwrap();
    assert!(retained.snapshot.sessions[0].editor_text.is_none());
    h.worker.inner.pump();
    assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
}

#[test]
fn editor_retirement_active_contention_preserves_observation_and_later_arrival_mints_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-active-held");
    editor_arrival(&mut h, &key, "old exact text");
    let old = public_snapshot(&mut h, &key).editor_text.unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let original = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    let sends = h.trace.lock().unwrap().commands.clone();
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: key.session.clone(),
        generation: old.lease.generation,
        kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request","method":"set_editor_text","text":"contended arrival"}),
        )),
    });
    h.worker.state.runtime.drain(Duration::from_millis(4));
    h.run_jobs();
    let backend = LocalBackend {
        inner: Arc::clone(&h.backend.inner),
    };
    backend
        .test_with_admission_held(|_| {
            h.worker.inner.pump();
            assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
            assert_eq!(
                h.worker.state.editor_text.snapshot(&key.session),
                Some(old.clone())
            );
            h.worker.inner.pump();
            assert_eq!(
                h.worker.state.editor_text.snapshot(&key.session),
                Some(old.clone())
            );
        })
        .unwrap();
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) if snapshot.editor_text == Some(old.clone()))
    );
    assert_eq!(public_snapshot(&mut h, &key).editor_text, Some(old.clone()));
    assert_eq!(
        h.backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .sessions[0]
            .editor_text,
        Some(old.clone())
    );
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts().prompt,
        "contended arrival"
    );
    assert_eq!(h.trace.lock().unwrap().commands, sends);
    editor_arrival(&mut h, &key, "later eligible arrival");
    let new = projection_equivalence(&mut h, &key, &observation.subscription)
        .editor_text
        .unwrap();
    assert_eq!(new.lease, old.lease);
    assert_eq!(new.version.get(), old.version.get() + 1);
    assert_eq!(new.text, "later eligible arrival");
    assert_eq!(h.trace.lock().unwrap().commands, sends);
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
}

#[test]
fn editor_retirement_active_poison_preserves_observation_without_allocation() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-active-poison");
    editor_arrival(&mut h, &key, "old exact text");
    let old = public_snapshot(&mut h, &key).editor_text.unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let original = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    let poison = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        h.backend
            .test_with_admission_held(|_| panic!("genuine active admission poison"))
            .unwrap();
    }));
    assert!(poison.is_err());
    assert!(h.backend.inner.admission.is_poisoned());
    editor_arrival(&mut h, &key, "poisoned arrival");
    assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
    assert_eq!(
        h.worker.state.editor_text.snapshot(&key.session),
        Some(old.clone())
    );
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) if snapshot.editor_text == Some(old.clone()))
    );
    let retained = h
        .backend
        .inner
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::MIN, None)
        .unwrap();
    assert_eq!(retained.snapshot.sessions[0].editor_text, Some(old));
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts().prompt,
        "poisoned arrival"
    );
    assert!(h.backend.inner.admission.is_poisoned());
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
}

#[test]
fn editor_retirement_poison_after_real_fence_invalidates_once_without_allocation() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "editor-retirement-poison");
    editor_arrival(&mut h, &key, "old exact text");
    let old = public_snapshot(&mut h, &key).editor_text.unwrap();
    let observation = h.backend.snapshot_subscribe(vec![], None).unwrap();
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    let poison = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        h.backend
            .test_with_admission_held(|_| panic!("genuine retiring admission poison"))
            .unwrap();
    }));
    assert!(poison.is_err());
    assert!(h.backend.inner.admission.is_poisoned());
    editor_arrival(&mut h, &key, "retiring poisoned arrival");
    assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
    assert!(h.worker.state.editor_text.snapshot(&key.session).is_none());
    let mut invalidations = 0;
    while let minipi_api::SubscriptionPoll::Event(event) =
        observation.subscription.try_poll().unwrap()
    {
        if let minipi_api::events::BackendEvent::SessionChanged(snapshot) = event.value {
            assert!(snapshot.editor_text.is_none());
            invalidations += 1;
        }
    }
    assert_eq!(invalidations, 1);
    let retained = h
        .backend
        .inner
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::MIN, None)
        .unwrap();
    assert!(retained.snapshot.sessions[0].editor_text.is_none());
    h.worker.inner.pump();
    assert_eq!(h.worker.state.editor_text.sequence(), old.version.get());
    assert!(matches!(
        observation.subscription.try_poll().unwrap(),
        minipi_api::SubscriptionPoll::Empty
    ));
    assert!(h.backend.inner.admission.is_poisoned());
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts().prompt,
        "retiring poisoned arrival"
    );
    assert_eq!(h.trace.lock().unwrap().start_calls, 1);
    assert_eq!(h.command_count("prompt"), 1);
}

fn opening_producer_outcome(
    h: &mut Harness,
    request: &minipi_api::RequestId,
) -> minipi_api::requests::RetainedOutcome {
    let lookup = h
        .backend
        .query(Query::RequestOutcome {
            request: request.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(QueryResult::RequestOutcome(outcome))) = lookup.try_poll().unwrap()
    else {
        panic!("original outcome lookup must complete");
    };
    outcome
}

fn opening_producer_retire(h: &mut Harness) {
    h.backend.begin_retirement().unwrap();
    h.worker.inner.begin_retirement();
    h.run_jobs();
    h.worker.inner.pump();
    assert!(h.worker.inner.finish_retirement().unwrap());
    assert!(h.worker.inner.finish_retirement().unwrap());
}

#[test]
fn opening_producer_discover_busy_completes_original_and_retires_directly() {
    let mut h = harness();
    let request = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker
        .inner
        .test_with_opening_producers_held(|worker| worker.run_once());
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(h.worker.state.opening.retirement_ready().unwrap());
    for _ in 0..2 {
        assert!(
            matches!(opening_producer_outcome(&mut h, request.id()), minipi_api::requests::RetainedOutcome::Query(Err(error)) if error.code == ErrorCode::Busy)
        );
        h.worker.inner.pump();
    }
    opening_producer_retire(&mut h);
    assert!(
        matches!(opening_producer_outcome(&mut h, request.id()), minipi_api::requests::RetainedOutcome::Query(Err(error)) if error.code == ErrorCode::Busy)
    );
}

#[test]
fn opening_producer_open_busy_completes_original_and_retires_directly() {
    let mut h = harness();
    let key = h.session_key("refused-open");
    h.saved_fixture(&key.session.0);
    let request = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker
        .inner
        .test_with_opening_producers_held(|worker| worker.run_once());
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(!h.worker.state.sessions.contains_key(&key.session));
    assert!(h.worker.state.opening.retirement_ready().unwrap());
    for _ in 0..2 {
        assert!(
            matches!(opening_producer_outcome(&mut h, request.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::Busy)
        );
        h.worker.inner.pump();
    }
    opening_producer_retire(&mut h);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
}

#[test]
fn opening_producer_saved_refusal_retains_identity_and_truthful_history_error() {
    let mut h = harness();
    let key = h.session_key("saved-refusal");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let request = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
    h.run_held_job(0);
    h.worker.inner.test_hold_next_saved_opening_registration();
    h.worker.inner.pump();
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionOpened(opened))) if opened == key)
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .summary()
            .session_file
            .as_ref(),
        Some(&path)
    );
    let snapshot = h.worker.state.opening.snapshot(&key.session).unwrap();
    assert!(!snapshot.history_loading);
    let error = snapshot.history_error.unwrap();
    assert_eq!(error.code, ErrorCode::Busy);
    assert_eq!(
        error.resource,
        Some(Box::new(minipi_api::identity::ResourceKey::Session(
            key.clone()
        )))
    );
    let settings = h.settings_snapshot(&key);
    assert!(!settings.catalog_loading);
    assert!(
        settings
            .catalog_error
            .as_ref()
            .is_some_and(|detail| detail.contains("busy"))
    );
    assert!(settings.operation.is_none());
    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(history.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    for _ in 0..2 {
        h.worker.inner.pump();
        assert!(
            matches!(opening_producer_outcome(&mut h, history.id()), minipi_api::requests::RetainedOutcome::Query(Err(error)) if error.code == ErrorCode::Busy)
        );
    }
    assert!(h.worker.state.opening.retirement_ready().unwrap());
    opening_producer_retire(&mut h);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn opening_producer_failed_history_refresh_retry_refusals_keep_registered_catalog() {
    for intent in [
        minipi_api::commands::SettingsIntent::Refresh,
        minipi_api::commands::SettingsIntent::Retry,
    ] {
        for catalog_first in [false, true] {
            let mut h = harness();
            let key = h.session_key("failed-history-refusal");
            let (path, bytes) = h.saved_fixture(&key.session.0);
            h.held_saved_open(&key);
            let history_job = h.jobs.lock().unwrap().remove(1).unwrap();
            fs::write(
                &path,
                format!(
                    "{}invalid-json\n",
                    String::from_utf8(bytes.clone()).unwrap()
                ),
            )
            .unwrap();
            history_job();
            h.worker.inner.pump();
            assert_eq!(
                h.worker
                    .inner
                    .session_history(key.clone(), None)
                    .unwrap_err()
                    .code,
                ErrorCode::ReadFailed
            );
            fs::write(&path, &bytes).unwrap();
            let resource = &h.worker.state.sessions[&key.session];
            let context = resource.settings.context;
            let operation = format!("{:?}", resource.settings.operation);
            let guard = h.worker.inner.prompt_opening_guard(&key.session);
            let before = h.worker.state.opening.snapshot(&key.session).unwrap();
            let jobs = h.jobs.lock().unwrap().len();
            let refused = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent: intent.clone(),
                })
                .unwrap();
            h.worker
                .inner
                .test_with_opening_producers_held(|worker| worker.run_once());
            assert!(
                matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
            );
            let after = h.worker.state.opening.snapshot(&key.session).unwrap();
            assert!(!after.history_loading);
            assert_eq!(after.history_error.unwrap().code, ErrorCode::Busy);
            assert_eq!(after.incarnation, before.incarnation);
            assert_eq!(after.source_revision, before.source_revision);
            assert_eq!(h.worker.inner.prompt_opening_guard(&key.session), guard);
            let resource = &h.worker.state.sessions[&key.session];
            assert!(resource.settings.catalog_loading);
            assert_eq!(resource.settings.context, context);
            assert_eq!(format!("{:?}", resource.settings.operation), operation);
            assert_eq!(h.jobs.lock().unwrap().len(), jobs);
            let history = h
                .backend
                .query(Query::History {
                    session: key.clone(),
                    since: None,
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(
                matches!(history.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
            );
            assert!(
                matches!(opening_producer_outcome(&mut h, refused.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::Busy)
            );
            let retry = h
                .backend
                .command(Command::Settings {
                    session: key.clone(),
                    intent: minipi_api::commands::SettingsIntent::Retry,
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(retry.try_poll().unwrap(), RequestPoll::Pending));
            let catalog = h.jobs.lock().unwrap().pop_back().unwrap();
            let history_job = h.jobs.lock().unwrap().pop_back().unwrap();
            if catalog_first {
                catalog();
                h.worker.inner.pump();
                history_job();
            } else {
                history_job();
                h.worker.inner.pump();
                catalog();
            }
            h.worker.inner.pump();
            assert!(matches!(
                retry.try_poll().unwrap(),
                RequestPoll::Ready(Ok(_))
            ));
            assert!(h.worker.inner.session_history(key.clone(), None).is_ok());
            assert!(
                matches!(opening_producer_outcome(&mut h, refused.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::Busy)
            );
            assert_eq!(fs::read(path).unwrap(), bytes);
            opening_producer_retire(&mut h);
        }
    }
}

#[test]
fn opening_producer_refused_catalog_replacement_preserves_original_observers_and_other_session() {
    for reverse in [false, true] {
        let mut h = harness();
        let a = h.session_key("registered-a");
        let b = h.session_key("registered-b");
        let (path_a, bytes_a) = h.saved_fixture(&a.session.0);
        let (path_b, bytes_b) = h.saved_fixture(&b.session.0);
        h.held_saved_open(&a);
        let open_b = h
            .backend
            .command(Command::OpenSession { session: b.clone() })
            .unwrap();
        h.worker.inner.run_once();
        let discovery_b = h.jobs.lock().unwrap().pop_back().unwrap();
        discovery_b();
        h.worker.inner.pump();
        assert!(matches!(
            open_b.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        let history_a = h
            .backend
            .query(Query::History {
                session: a.clone(),
                since: None,
            })
            .unwrap();
        let history_b = h
            .backend
            .query(Query::History {
                session: b.clone(),
                since: None,
            })
            .unwrap();
        let refresh = h
            .backend
            .command(Command::Settings {
                session: a.clone(),
                intent: minipi_api::commands::SettingsIntent::Refresh,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(refresh.try_poll().unwrap(), RequestPoll::Pending));
        assert!(matches!(
            history_a.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        assert!(matches!(
            history_b.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        let guard_a = h.worker.inner.prompt_opening_guard(&a.session);
        let guard_b = h.worker.inner.prompt_opening_guard(&b.session);
        let settings = &h.worker.state.sessions[&a.session].settings;
        let context = settings.context;
        let operation = format!("{:?}", settings.operation);
        let before_a = h.worker.state.opening.snapshot(&a.session).unwrap();
        let before_b = h.worker.state.opening.snapshot(&b.session).unwrap();
        let count = h.jobs.lock().unwrap().len();
        let refused = h
            .backend
            .command(Command::Settings {
                session: a.clone(),
                intent: minipi_api::commands::SettingsIntent::Retry,
            })
            .unwrap();
        h.worker
            .inner
            .test_with_opening_producers_held(|worker| worker.run_once());
        assert!(
            matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
        assert_eq!(h.worker.inner.prompt_opening_guard(&a.session), guard_a);
        assert_eq!(h.worker.inner.prompt_opening_guard(&b.session), guard_b);
        assert_eq!(
            format!("{:?}", h.worker.state.opening.snapshot(&a.session).unwrap()),
            format!("{before_a:?}")
        );
        assert_eq!(
            format!("{:?}", h.worker.state.opening.snapshot(&b.session).unwrap()),
            format!("{before_b:?}")
        );
        assert_eq!(
            h.worker.state.sessions[&a.session].settings.context,
            context
        );
        assert_eq!(
            format!(
                "{:?}",
                h.worker.state.sessions[&a.session].settings.operation
            ),
            operation
        );
        assert_eq!(h.jobs.lock().unwrap().len(), count);
        assert!(!h.worker.state.opening.retirement_ready().unwrap());
        let mut jobs = std::mem::take(&mut *h.jobs.lock().unwrap());
        while let Some(job) = if reverse {
            jobs.pop_back()
        } else {
            jobs.pop_front()
        } {
            job();
            assert!(!h.worker.state.opening.retirement_ready().unwrap());
        }
        h.worker.inner.pump();
        assert!(matches!(
            refresh.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(matches!(
            history_a.try_poll().unwrap(),
            RequestPoll::Ready(Ok(QueryResult::History(_)))
        ));
        assert!(matches!(
            history_b.try_poll().unwrap(),
            RequestPoll::Ready(Ok(QueryResult::History(_)))
        ));
        for _ in 0..2 {
            assert!(matches!(
                opening_producer_outcome(&mut h, refresh.id()),
                minipi_api::requests::RetainedOutcome::Command(Ok(_))
            ));
            assert!(
                matches!(opening_producer_outcome(&mut h, refused.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == ErrorCode::Busy)
            );
        }
        assert_eq!(fs::read(path_a).unwrap(), bytes_a);
        assert_eq!(fs::read(path_b).unwrap(), bytes_b);
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
        opening_producer_retire(&mut h);
    }
}

#[test]
fn opening_producer_refused_discovery_does_not_supersede_registered_discovery() {
    let mut h = harness();
    let key = h.session_key("discover-preserved");
    h.saved_fixture(&key.session.0);
    let first = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let refused = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker
        .inner
        .test_with_opening_producers_held(|worker| worker.run_once());
    assert!(
        matches!(refused.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert_eq!(h.jobs.lock().unwrap().len(), 1);
    h.run_jobs();
    h.worker.inner.pump();
    assert!(
        matches!(first.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Sessions(summaries))) if summaries.iter().any(|summary| summary.key == key))
    );
    assert!(matches!(
        opening_producer_outcome(&mut h, first.id()),
        minipi_api::requests::RetainedOutcome::Query(Ok(_))
    ));
    assert!(
        matches!(opening_producer_outcome(&mut h, refused.id()), minipi_api::requests::RetainedOutcome::Query(Err(error)) if error.code == ErrorCode::Busy)
    );
    opening_producer_retire(&mut h);
}

#[test]
fn opening_producer_poison_and_exhaustion_keep_distinct_terminal_errors() {
    for poisoned in [true, false] {
        let mut h = harness();
        if poisoned {
            let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                h.worker
                    .inner
                    .test_with_opening_producers_held(|_| panic!("poison genuine opening ledger"));
            }));
            assert!(panic.is_err());
        } else {
            h.worker.state.opening.test_producer_sequence(u64::MAX);
        }
        let expected = if poisoned {
            ErrorCode::WorkerFailed
        } else {
            ErrorCode::Closed
        };
        let discover = h
            .backend
            .query(Query::DiscoverSessions {
                workspace: h.workspace.clone(),
            })
            .unwrap();
        let open = h
            .backend
            .command(Command::OpenSession {
                session: h.session_key("broken-ledger"),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(
            matches!(discover.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        assert!(
            matches!(open.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(
            h.worker.state.opening.retirement_ready().unwrap_err().code,
            ErrorCode::WorkerFailed
        );
        assert!(
            matches!(opening_producer_outcome(&mut h, discover.id()), minipi_api::requests::RetainedOutcome::Query(Err(error)) if error.code == expected)
        );
        assert!(
            matches!(opening_producer_outcome(&mut h, open.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error.code == expected)
        );
        h.backend.begin_retirement().unwrap();
        h.worker.inner.begin_retirement();
        assert_eq!(
            h.worker.inner.finish_retirement().unwrap_err().code,
            ErrorCode::WorkerFailed
        );
        assert_eq!(
            h.worker.inner.finish_retirement().unwrap_err().code,
            ErrorCode::WorkerFailed
        );
    }
}

mod catalog;

impl minipi_agent_protocol::SubagentObserver for FakeRuntime {
    fn validate(
        &mut self,
        _: &SessionId,
        action: &minipi_agent_protocol::SubagentAction,
    ) -> Result<(), RuntimeCommandError> {
        crate::pi::agent::subagents::encode_action(action).map(|_| ())
    }
    fn discover(
        &mut self,
        session: &SessionId,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        self.send(
            session,
            minipi_agent_protocol::SessionIntent::DiscoverCommands,
        )
    }
    fn refresh(
        &mut self,
        session: &SessionId,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        self.send_child_fixture(session, minipi_agent_protocol::SubagentAction::Refresh)
    }
    fn inspect(
        &mut self,
        session: &SessionId,
        request: minipi_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        self.send_child_fixture(
            session,
            minipi_agent_protocol::SubagentAction::Inspect(request),
        )
    }
    fn steer(
        &mut self,
        session: &SessionId,
        request: minipi_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        self.send_child_fixture(
            session,
            minipi_agent_protocol::SubagentAction::Steer(request),
        )
    }
}
impl FakeRuntime {
    fn send_child_fixture(
        &mut self,
        session: &SessionId,
        action: minipi_agent_protocol::SubagentAction,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        let command = crate::pi::agent::subagents::encode_action(&action)?;
        self.send(
            session,
            crate::pi::agent::commands::intent_from_command(command)?,
        )
    }
}
