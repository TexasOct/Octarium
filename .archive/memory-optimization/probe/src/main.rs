//! Synthetic allocation attribution through the current public API.
//! This process measures requested Rust allocation sizes, not malloc usable
//! sizes, RSS, physical footprint, native rendering or production queue depth.
mod accounting;

use std::{hint::black_box, num::NonZeroUsize, sync::Arc, time::Instant};

use accounting::{Counters, Metrics};
use octarium_api::{
    BackendId, ServiceId, SessionKey, Subscription, SubscriptionPoll, WorkspaceKey,
    events::{BackendEvent, EventHub},
    identity::EventCursor,
    snapshots::{BackendSnapshot, SessionSnapshot},
};
use octarium_domain::{
    ConversationSnapshot, ConversationState, HistoryApplyMode, RuntimeState, SessionId,
    SessionSummary, TimelineItem,
    session::{
        history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
    workspace::WorkspaceId,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const ROWS: usize = 2_000;
const BODY_BYTES: usize = 256;
const UPDATES: usize = 256;
const BODY: &str = "synthetic fixed history text; no user content; ";

fn service() -> ServiceId {
    ServiceId {
        backend: BackendId::parse("memory-probe").unwrap(),
        epoch: 1,
    }
}

fn fixture(rows: usize) -> ConversationState {
    let mut entries = Vec::with_capacity(rows);
    let mut previous = None;
    for index in 0..rows {
        let id = format!("entry-{index:04}");
        let mut text = format!("row-{index:04}: ");
        while text.len() < BODY_BYTES {
            text.push_str(BODY);
        }
        text.truncate(BODY_BYTES);
        let raw = json!({
            "role": "assistant",
            "content": [{"type": "text", "text": text}],
            "stopReason": "stop"
        });
        let message =
            NormalizedMessage::new(MessageRole::Assistant, vec![ContentBlock::Text(text)], raw);
        let meta = EntryMeta::new(
            Some(id.clone()),
            previous,
            None,
            json!({"type": "message", "id": id, "message": message.raw}),
        );
        entries.push(SessionEntry {
            meta,
            kind: SessionEntryKind::Message(message),
        });
        previous = Some(id);
    }
    let mut state = ConversationState::default();
    state.apply_history_batch(
        HistoryBatch {
            entries,
            leaf_id: previous,
        },
        HistoryApplyMode::Full,
    );
    assert_eq!(state.timeline.len(), rows);
    assert_eq!(state.history_entries.len(), rows);
    state
}

fn session(conversation: ConversationSnapshot) -> SessionSnapshot {
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service().backend,
            workspace: WorkspaceId::parse("synthetic-workspace").unwrap(),
        },
        session: SessionId::new("synthetic-session"),
    };
    let summary = SessionSummary {
        id: key.session.clone(),
        session_file: None,
        workspace_root: "/synthetic-not-opened".into(),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    };
    SessionSnapshot {
        key,
        summary,
        opening: None,
        generation: None,
        transition_prepared: false,
        extension_request_version: None,
        editor_text: None,
        revision: 0,
        transcript: Default::default(),
        conversation,
        settings: Default::default(),
        runtime: RuntimeState::Dormant,
        queue: Vec::new(),
    }
}

fn backend(snapshot: SessionSnapshot) -> BackendSnapshot {
    BackendSnapshot {
        queue_recoveries: Vec::new(),
        cursor: EventCursor {
            service: service(),
            revision: 0,
        },
        registry: Default::default(),
        sessions: vec![Arc::new(snapshot)],
    }
}

// Canonical fixture identity is computed outside measured regions. Include
// both normalized and raw owned representations; never hash Debug or pointers.
fn fixture_hash(snapshot: &ConversationSnapshot) -> (String, usize) {
    let mut hasher = Sha256::new();
    let mut bytes = 0;
    for item in &snapshot.timeline {
        let TimelineItem::HistoryMessage(message) = item else {
            panic!("fixture must contain history messages only")
        };
        for block in &message.blocks {
            let ContentBlock::Text(text) = block else {
                panic!("fixture must contain text only")
            };
            hasher.update((text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
            bytes += text.len();
        }
        let raw = serde_json::to_vec(&message.raw).unwrap();
        hasher.update((raw.len() as u64).to_le_bytes());
        hasher.update(raw);
    }
    for meta in &snapshot.history_entries {
        let raw = serde_json::to_vec(&meta.raw).unwrap();
        hasher.update((raw.len() as u64).to_le_bytes());
        hasher.update(raw);
    }
    (format!("{:x}", hasher.finalize()), bytes)
}

fn projection_sample(state: &ConversationState, expected_hash: &str) -> Metrics {
    let before = Counters::capture();
    let start = Instant::now();
    let projected = black_box(ConversationSnapshot::from(state));
    let elapsed = start.elapsed();
    let retained = Counters::capture();
    let metrics = retained.delta(&before, elapsed);
    assert_eq!(fixture_hash(&projected).0, expected_hash);
    drop(projected);
    let released = Counters::capture();
    assert_eq!(released.live_bytes, before.live_bytes);
    assert_eq!(released.live_blocks, before.live_blocks);
    metrics
}

fn clone_sample(snapshot: &SessionSnapshot, expected_hash: &str) -> Metrics {
    let before = Counters::capture();
    let start = Instant::now();
    let cloned = black_box(snapshot.clone());
    let elapsed = start.elapsed();
    let retained = Counters::capture();
    let metrics = retained.delta(&before, elapsed);
    assert_eq!(fixture_hash(&cloned.conversation).0, expected_hash);
    drop(cloned);
    let released = Counters::capture();
    assert_eq!(released.live_bytes, before.live_bytes);
    assert_eq!(released.live_blocks, before.live_blocks);
    metrics
}

fn drain(
    subscriptions: &[Subscription<BackendEvent>],
    previous: &mut [u64],
    latest: &EventCursor,
    expected_per_listener: usize,
) {
    for (subscription, previous) in subscriptions.iter().zip(previous) {
        for _ in 0..expected_per_listener {
            let SubscriptionPoll::Event(event) = subscription.try_poll().unwrap() else {
                panic!("normal queue must deliver every event")
            };
            assert_eq!(event.cursor.service, latest.service);
            assert_eq!(event.cursor.revision, *previous + 1);
            let BackendEvent::SessionChanged(snapshot) = event.value else {
                panic!("normal queue must contain session events")
            };
            assert_eq!(snapshot.revision, event.cursor.revision);
            assert_eq!(snapshot.conversation.timeline.len(), ROWS);
            *previous = event.cursor.revision;
        }
        assert_eq!(*previous, latest.revision);
        assert!(matches!(
            subscription.try_poll().unwrap(),
            SubscriptionPoll::Empty
        ));
    }
}

fn delivery_sample(state: &ConversationState, listeners: usize, batch: usize) -> Value {
    let mut subscriptions = Vec::with_capacity(listeners);
    let mut previous = vec![0; listeners];
    let mut publish_times = Vec::with_capacity(UPDATES);
    let mut latest = EventCursor {
        service: service(),
        revision: 0,
    };
    let before_hub = Counters::capture();
    let hub = EventHub::new(
        service(),
        backend(session(ConversationSnapshot::from(state))),
    );
    let before_bootstrap = Counters::capture();
    for _ in 0..listeners {
        let bootstrap = hub
            .snapshot_subscribe(NonZeroUsize::new(UPDATES).unwrap(), None)
            .unwrap();
        assert_eq!(bootstrap.cursor.revision, 0);
        assert_eq!(
            bootstrap.snapshot.sessions[0].conversation.timeline,
            state.timeline
        );
        assert_eq!(
            bootstrap.snapshot.sessions[0].conversation.history_entries,
            state.history_entries
        );
        subscriptions.push(bootstrap.subscription);
        // This scenario drops the bootstrap payload immediately, like an
        // observer that has already adopted it before ordinary event delivery.
        drop(bootstrap.snapshot);
    }
    let after_bootstrap = Counters::capture();
    let before_updates = Counters::capture();
    let start = Instant::now();
    let mut max_live = before_updates.live_bytes;
    let mut max_blocks = before_updates.live_blocks;
    for index in 0..UPDATES {
        // This mirrors publish_session's ownership chain without claiming to
        // execute its private service method: fresh projection -> retained hub
        // clone -> event clone -> real public EventHub listener clones.
        let mut snapshot = session(ConversationSnapshot::from(state));
        snapshot.revision = index as u64 + 1;
        let snapshot = Arc::new(snapshot);
        let publish_start = Instant::now();
        latest = hub
            .publish(|retained| {
                retained.cursor.revision += 1;
                retained.sessions[0] = snapshot.clone();
                BackendEvent::SessionChanged(snapshot.clone())
            })
            .unwrap();
        publish_times.push(publish_start.elapsed().as_nanos() as u64);
        drop(snapshot);
        let queued = Counters::capture();
        max_live = max_live.max(queued.live_bytes);
        max_blocks = max_blocks.max(queued.live_blocks);
        if (index + 1) % batch == 0 {
            drain(&subscriptions, &mut previous, &latest, batch);
        }
    }
    assert_eq!(UPDATES % batch, 0);
    let after_updates = Counters::capture();
    let updates = after_updates.delta(&before_updates, start.elapsed());
    let before_fresh = Counters::capture();
    let fresh = hub
        .snapshot_subscribe(NonZeroUsize::new(1).unwrap(), None)
        .unwrap();
    assert_eq!(fresh.cursor, latest);
    assert_eq!(fresh.snapshot.cursor, latest);
    assert_eq!(fresh.snapshot.sessions[0].revision, latest.revision);
    assert_eq!(
        fresh.snapshot.sessions[0].conversation.timeline,
        state.timeline
    );
    assert_eq!(
        fresh.snapshot.sessions[0].conversation.history_entries,
        state.history_entries
    );
    drop(fresh);
    let after_fresh = Counters::capture();
    assert_eq!(after_fresh.live_bytes, before_fresh.live_bytes);
    assert_eq!(after_fresh.live_blocks, before_fresh.live_blocks);
    // Keep the probe's Vec capacity present in before_hub. Only application
    // subscriptions and hub state belong in this lifecycle comparison.
    subscriptions.clear();
    drop(hub);
    let released = Counters::capture();
    assert_eq!(released.live_bytes, before_hub.live_bytes);
    assert_eq!(released.live_blocks, before_hub.live_blocks);
    publish_times.sort_unstable();
    json!({
        "listeners": listeners,
        "drain_every_updates": batch,
        "updates": UPDATES,
        "bootstrap": after_bootstrap.delta(&before_bootstrap, Default::default()).json(),
        "updates_accounting": updates.json(),
        "max_live_increase_over_ready_bytes": max_live - before_updates.live_bytes,
        "max_live_block_increase_over_ready": max_blocks - before_updates.live_blocks,
        "sampled_peak_boundary": "after publish and local snapshot drop; before queue drain",
        "publish_only_p50_ns": publish_times[UPDATES / 2],
        "publish_only_p95_ns": publish_times[UPDATES * 95 / 100],
        "bootstrap_and_final_timeline_and_history_equal": true,
        "all_cursors_contiguous": true,
        "live_bytes_returned_after_drop": true
    })
}

fn overflow_control() {
    let hub = EventHub::new(service(), 0_u64);
    let bootstrap = hub
        .snapshot_subscribe(NonZeroUsize::new(1).unwrap(), None)
        .unwrap();
    for _ in 0..2 {
        hub.publish(|state| {
            *state += 1;
            *state
        })
        .unwrap();
    }
    for _ in 0..2 {
        let SubscriptionPoll::ResyncRequired { cursor } =
            bootstrap.subscription.try_poll().unwrap()
        else {
            panic!("overflow must remain sticky")
        };
        assert_eq!(cursor.revision, 2);
    }
    let fresh = hub
        .snapshot_subscribe(NonZeroUsize::new(1).unwrap(), None)
        .unwrap();
    assert_eq!(fresh.snapshot, 2);
    assert_eq!(fresh.cursor.revision, 2);
}

fn main() {
    accounting::self_check();
    overflow_control();
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "immediate".into());
    let listeners: usize = args.next().unwrap_or_else(|| "1".into()).parse().unwrap();
    assert!(
        args.next().is_none(),
        "usage: probe [immediate|backlog] [1|4]"
    );
    assert!(matches!(listeners, 1 | 4));
    let batch = match mode.as_str() {
        "immediate" => 1,
        // Bound this diagnostic's retained queue, rather than intentionally
        // retaining 256 complete histories per listener in the real machine.
        "backlog" => 8,
        _ => panic!("mode must be immediate or backlog"),
    };
    let state = fixture(ROWS);
    let snapshot = session(ConversationSnapshot::from(&state));
    let (hash, text_bytes) = fixture_hash(&snapshot.conversation);
    // Warm the same code paths once, without a timed native-process claim.
    drop(ConversationSnapshot::from(&state));
    drop(snapshot.clone());
    let projections: Vec<_> = (0..8).map(|_| projection_sample(&state, &hash)).collect();
    let clones: Vec<_> = (0..8).map(|_| clone_sample(&snapshot, &hash)).collect();
    let delivery = delivery_sample(&state, listeners, batch);
    let output = json!({
        "schema": 1,
        "scope": "synthetic Rust requested-allocation attribution; shared publication and COW payload candidate",
        "fixture": {
            "version": "w1-history-v1",
            "rows": ROWS,
            "normalized_text_bytes": text_bytes,
            "body_bytes_per_row": BODY_BYTES,
            "sha256": hash
        },
        "projection_samples": projections.iter().map(Metrics::json).collect::<Vec<_>>(),
        "session_clone_samples": clones.iter().map(Metrics::json).collect::<Vec<_>>(),
        "delivery": delivery,
        "allocator_self_check": "passed",
        "sticky_overflow_control": "passed",
        "native_memory_acceptance": false
    });
    println!("{output}");
}
