use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, Instant},
};

use octarium_api::{BackendId, ServiceId, WorkspaceKey};
use octarium_domain::workspace::WorkspaceId;
use octarium_logging::{LoggingGuard, LoggingOptions};
use octarium_wire::{
    ids::{WireSessionKey, WireWorkspaceKey},
    lifecycle::{WireSubscriptionEventBody, WireSubscriptionMode},
};
use serde_json::Value;

use super::{ResyncReason, SubscriptionLog, SubscriptionMode, UpdateKind};

fn start(directory: &Path) -> LoggingGuard {
    octarium_logging::start(
        LoggingOptions::new()
            .with_directory(directory)
            .unwrap()
            .with_stderr(false)
            .with_filter("octarium=debug")
            .unwrap(),
    )
    .unwrap()
}

fn records(directory: &Path, event: &str) -> Vec<Value> {
    records_matching(directory, |record| record["event"] == event)
}

fn records_matching(directory: &Path, keep: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    paths.sort();
    let mut records = Vec::new();
    for path in paths {
        let json = std::fs::read_to_string(path).unwrap();
        records.extend(
            json.lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|record| keep(record)),
        );
    }
    records
}

fn all_text(directory: &Path) -> String {
    let mut text = String::new();
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();
    for path in paths {
        text.push_str(&std::fs::read_to_string(path).unwrap());
    }
    text
}

fn backend() -> BackendId {
    BackendId::parse("SECRET-backend").unwrap()
}

fn service() -> ServiceId {
    ServiceId {
        backend: backend(),
        epoch: 19,
    }
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        backend: backend(),
        workspace: WorkspaceId::parse("SECRET-workspace").unwrap(),
    }
}

fn fields(record: &Value) -> BTreeSet<&str> {
    record["fields"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn subscription_context_is_stable_per_service_workspace_and_request() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let service = service();
    let workspace = workspace();
    let cases = [
        (service.clone(), 7, 9, SubscriptionMode::Full),
        (service.clone(), 7, 9, SubscriptionMode::Windowed),
        (
            ServiceId {
                epoch: 20,
                ..service.clone()
            },
            7,
            9,
            SubscriptionMode::Metadata,
        ),
        (service.clone(), 8, 9, SubscriptionMode::Full),
    ];
    for (service, origin, subscription, mode) in cases {
        SubscriptionLog::new(
            Some(logger.clone()),
            &service,
            &workspace,
            origin,
            subscription,
        )
        .opened(mode, 10, 2);
    }
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());

    let opened = records(&directory, "daemon.subscription.opened");
    assert_eq!(opened.len(), 4);
    let contexts: Vec<_> = opened.iter().map(|record| &record["context"]).collect();
    assert_eq!(contexts[0], contexts[1]);
    assert_ne!(contexts[0], contexts[2], "the service epoch scopes refs");
    assert_ne!(contexts[0], contexts[3], "the operation origin scopes refs");
    for context in &contexts {
        let context = context.as_object().unwrap();
        assert_eq!(context.len(), 3);
        for slot in ["service_ref", "workspace_ref", "request_ref"] {
            assert!(
                context[slot]
                    .as_str()
                    .is_some_and(|value| !value.is_empty()),
                "missing {slot}"
            );
        }
    }
    let text = all_text(&directory);
    assert!(!text.contains("SECRET"));
    assert!(!text.contains("SECRET-backend"));
    assert!(!text.contains("SECRET-workspace"));
}

#[test]
fn subscription_events_have_exhaustive_levels_and_bounded_fields() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let mut log = SubscriptionLog::new(Some(logger.clone()), &service(), &workspace(), 7, 9);
    log.opened(SubscriptionMode::Full, 10, 2);
    log.snapshot_failed();
    log.update_delivered(11, UpdateKind::SessionUpdated);
    log.queue_observed(octarium_api::events::SubscriptionQueueStats {
        depth: 2,
        capacity: 256,
        high_water: 8,
        overflows: 0,
        lagged: false,
    });
    log.resync_requested(12, ResyncReason::HubLagged);
    log.resync_delivered(12, ResyncReason::HubLagged);
    log.resync_cancelled(12, ResyncReason::HubLagged);
    log.resync_failed(12, ResyncReason::DeliveryLost);
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());

    let expected = [
        (
            "daemon.subscription.opened",
            "INFO",
            BTreeSet::from(["mode", "revision", "sessions"]),
        ),
        (
            "daemon.subscription.snapshot_failed",
            "WARN",
            BTreeSet::from(["reason"]),
        ),
        (
            "daemon.subscription.update.delivered",
            "DEBUG",
            BTreeSet::from(["kind", "revision", "updates"]),
        ),
        (
            "daemon.subscription.queue.observed",
            "DEBUG",
            BTreeSet::from(["capacity", "depth", "high_water", "lagged", "overflows"]),
        ),
        (
            "daemon.subscription.resync.requested",
            "WARN",
            BTreeSet::from(["reason", "revision"]),
        ),
        (
            "daemon.subscription.resync.delivered",
            "INFO",
            BTreeSet::from(["reason", "revision"]),
        ),
        (
            "daemon.subscription.resync.cancelled",
            "DEBUG",
            BTreeSet::from(["reason", "revision"]),
        ),
        (
            "daemon.subscription.resync.failed",
            "ERROR",
            BTreeSet::from(["reason", "revision"]),
        ),
    ];
    for (event, level, fields_expected) in expected {
        let mut matching = records(&directory, event);
        assert_eq!(matching.len(), 1, "missing {event}");
        let record = matching.pop().unwrap();
        assert_eq!(record["level"], level, "{event}");
        assert_eq!(record["target"], "octarium::daemon::subscription");
        assert_eq!(fields(&record), fields_expected, "{event}");
    }

    let all = records_matching(&directory, |record| {
        record["event"]
            .as_str()
            .is_some_and(|event| event.starts_with("daemon.subscription."))
    });
    assert_eq!(all.len(), 8);
    for record in &all {
        for forbidden in ["error", "cursor", "payload", "path", "token", "detail"] {
            assert!(
                !record["fields"]
                    .as_object()
                    .unwrap()
                    .contains_key(forbidden),
                "{} exposed {forbidden}",
                record["event"]
            );
        }
    }
    let opened = records(&directory, "daemon.subscription.opened").remove(0);
    assert_eq!(opened["fields"]["mode"], "full");
    assert_eq!(opened["fields"]["revision"], 10);
    assert_eq!(opened["fields"]["sessions"], 2);
    let failed = records(&directory, "daemon.subscription.snapshot_failed").remove(0);
    assert_eq!(failed["fields"]["reason"], "delivery");
    let update = records(&directory, "daemon.subscription.update.delivered").remove(0);
    assert_eq!(update["fields"]["updates"], 1);
    assert_eq!(update["fields"]["kind"], "session_updated");
    let requested = records(&directory, "daemon.subscription.resync.requested").remove(0);
    assert_eq!(requested["fields"]["reason"], "hub_lagged");
    let failed = records(&directory, "daemon.subscription.resync.failed").remove(0);
    assert_eq!(failed["fields"]["reason"], "delivery_lost");
    assert!(!all_text(&directory).contains("SECRET"));
}

#[test]
fn update_logging_is_sampled_with_a_cumulative_count() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let mut log = SubscriptionLog::new(Some(logger.clone()), &service(), &workspace(), 7, 9);
    let started = Instant::now();
    log.update_delivered_at(10, UpdateKind::SessionChanged, started);
    log.update_delivered_at(
        11,
        UpdateKind::SessionUpdated,
        started + Duration::from_millis(500),
    );
    log.update_delivered_at(
        12,
        UpdateKind::SessionMetadata,
        started + Duration::from_secs(1),
    );
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());

    let update = records(&directory, "daemon.subscription.update.delivered");
    assert_eq!(update.len(), 2, "the middle update is sampled out");
    assert_eq!(update[0]["fields"]["updates"], 1);
    assert_eq!(update[0]["fields"]["revision"], 10);
    assert_eq!(update[0]["fields"]["kind"], "session_changed");
    assert_eq!(update[1]["fields"]["updates"], 3);
    assert_eq!(update[1]["fields"]["revision"], 12);
    assert_eq!(update[1]["fields"]["kind"], "session_metadata");
}

#[test]
fn queue_logging_is_sampled_and_reports_the_final_lag_once() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let mut log = SubscriptionLog::new(Some(logger.clone()), &service(), &workspace(), 7, 9);
    let stats = octarium_api::events::SubscriptionQueueStats {
        depth: 2,
        capacity: 256,
        high_water: 8,
        overflows: 0,
        lagged: false,
    };
    let started = Instant::now();
    assert!(log.queue_observation_due_at(started));
    log.queue_observed(stats);
    assert!(!log.queue_observation_due_at(started + Duration::from_millis(999)));
    assert!(log.queue_observation_due_at(started + Duration::from_secs(1)));
    log.queue_observed(stats);
    let lagged = octarium_api::events::SubscriptionQueueStats {
        depth: 0,
        high_water: 256,
        overflows: 1,
        lagged: true,
        ..stats
    };
    log.queue_observed(lagged);
    log.queue_observed(lagged);
    assert!(!SubscriptionLog::disabled().queue_observation_due_at(started));
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let observed = records(&directory, "daemon.subscription.queue.observed");
    assert_eq!(observed.len(), 3);
    assert_eq!(observed[0]["fields"]["depth"], 2);
    assert_eq!(observed[2]["fields"]["depth"], 0);
    assert_eq!(observed[2]["fields"]["high_water"], 256);
    assert_eq!(observed[2]["fields"]["overflows"], 1);
    assert_eq!(observed[2]["fields"]["lagged"], true);
    assert!(!all_text(&directory).contains("SECRET"));
}

#[test]
fn rejected_queue_sample_does_not_suppress_the_final_accepted_lag() {
    let root = tempfile::tempdir().unwrap();
    let rejected_guard = octarium_logging::start(
        LoggingOptions::new()
            .with_files(false)
            .with_stderr(false)
            .with_filter("octarium=debug")
            .unwrap(),
    )
    .unwrap();
    let mut log = SubscriptionLog::new(
        Some(rejected_guard.logger().clone()),
        &service(),
        &workspace(),
        7,
        9,
    );
    assert!(log.queue_observation_enabled());
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().unwrap().to_owned();
    let stats = octarium_api::events::SubscriptionQueueStats {
        depth: 0,
        capacity: 2,
        high_water: 2,
        overflows: 1,
        lagged: true,
    };
    log.queue_observed(stats);
    assert!(
        log.last_queue_stats.is_none(),
        "an enabled sample with no output sink was not submitted"
    );
    // Replace the rejecting sink with a working sink, preserving poller state.
    log.logger = Some(logger);
    assert!(log.queue_observation_enabled());
    log.queue_observed(stats);
    log.queue_observed(stats);
    assert_eq!(log.last_queue_stats, Some(stats));
    assert!(
        rejected_guard
            .shutdown(Duration::from_secs(2))
            .is_completed()
    );
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    assert_eq!(
        records(&directory, "daemon.subscription.queue.observed").len(),
        1
    );
}

#[test]
fn bounded_label_sets_cover_every_enum_variant() {
    assert_eq!(
        [
            SubscriptionMode::Metadata,
            SubscriptionMode::Windowed,
            SubscriptionMode::Full
        ]
        .map(SubscriptionMode::label),
        ["metadata", "windowed", "full"]
    );
    for mode in [
        WireSubscriptionMode::Metadata,
        WireSubscriptionMode::Windowed,
        WireSubscriptionMode::Full,
    ] {
        assert!(["metadata", "windowed", "full"].contains(&SubscriptionMode::from(mode).label()));
    }
    assert_eq!(
        [
            UpdateKind::SessionChanged,
            UpdateKind::SessionUpdated,
            UpdateKind::SessionMetadata,
            UpdateKind::SessionRemoved,
            UpdateKind::SessionReleased,
            UpdateKind::Registry,
            UpdateKind::TerminalAgents,
            UpdateKind::QueueRecoveries,
            UpdateKind::Other,
        ]
        .map(UpdateKind::label),
        [
            "session_changed",
            "session_updated",
            "session_metadata",
            "session_removed",
            "session_released",
            "registry",
            "terminal_agents",
            "queue_recoveries",
            "other",
        ]
    );
    assert_eq!(
        [
            ResyncReason::PollFailed,
            ResyncReason::WindowUnrepresentable,
            ResyncReason::UpdateUnrepresentable,
            ResyncReason::DeliveryLost,
            ResyncReason::HubLagged,
        ]
        .map(ResyncReason::label),
        [
            "poll_failed",
            "window_unrepresentable",
            "update_unrepresentable",
            "delivery_lost",
            "hub_lagged",
        ]
    );
    let workspace = WireWorkspaceKey {
        backend: "test".into(),
        workspace: "test".into(),
    };
    assert_eq!(
        UpdateKind::of(&WireSubscriptionEventBody::QueueRecoveriesChanged),
        UpdateKind::QueueRecoveries
    );
    assert_eq!(
        UpdateKind::of(&WireSubscriptionEventBody::WorkspaceReleased {
            workspace: workspace.clone(),
        }),
        UpdateKind::Other
    );
    assert_eq!(
        UpdateKind::of(&WireSubscriptionEventBody::SessionRemoved {
            session: WireSessionKey {
                workspace,
                session: "test".into(),
            },
        }),
        UpdateKind::SessionRemoved
    );
}
