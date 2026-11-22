//! Backend-wide observation. Scope is the authenticated registry, not the set
//! of workspace leases on this connection. No session body is read here.
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use octarium_api::{
    BackendHandle, ErrorCode, SubscriptionPoll, WorkspaceKey,
    observe::{
        Control, Cursor, Interest, Open,
        summary::{Inventory, ResidentChange, ResidentSubscription, WorkspaceChange},
    },
};
use octarium_protocol::{FrameKind, OperationRequest, OperationResult};
use octarium_store::workspaces::{RegistryAccess, WorkspaceRegistryAdapter};
use octarium_sync::PoisonExt;
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionEventBody},
    observe::{
        WireBaseline, WireChange, WireControl, WireDelivery, WireEvent, WireInterest, WireStreamId,
    },
};

use super::{
    subscription::{MAX_SUBSCRIPTIONS, SubscriptionHandle, Subscriptions},
    writer::{CloseReason, Writer},
};
use crate::{backend::state::DaemonState, ipc::dispatch};

const POLL: Duration = Duration::from_millis(100);
const MAX_ROWS: usize = 4096;

pub(super) fn open(
    state: &Arc<DaemonState>,
    request: OperationRequest,
    writer: &Writer,
    subscriptions: &Subscriptions,
) {
    let id = request.id;
    let open = match serde_json::from_value::<WireControl>(request.arguments)
        .ok()
        .and_then(|control| Control::try_from(control).ok())
    {
        Some(Control::Open(open)) if matches!(open.interest, Interest::MemberSummaries { .. }) => {
            open
        }
        _ => {
            return writer.send_failed(
                id,
                WireBackendError::invalid("expected a member summary Open"),
            );
        }
    };
    let service = state
        .bootstrap()
        .service
        .to_api()
        .expect("daemon service identity");
    if open.stream.service != service
        || id.backend != state.info().backend_id
        || id.epoch != state.info().epoch
        || open.request.sequence != id.sequence
    {
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "member observation names a different service or request",
            ),
        );
    }
    let subscription = open.stream.subscription.0.get();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut slots = subscriptions.lock_or_recover();
        if slots.contains_key(&subscription)
            || slots.len() >= MAX_SUBSCRIPTIONS
            || slots.values().any(|slot| slot.members)
        {
            return writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    "member observation slot unavailable",
                ),
            );
        }
        slots.insert(
            subscription,
            SubscriptionHandle {
                stop: stop.clone(),
                files: None,
                members: true,
            },
        );
    }
    let (start, accepted) = std::sync::mpsc::channel();
    let result = thread::Builder::new()
        .name("octarium-member-summaries".into())
        .spawn({
            let state = state.clone();
            let writer = writer.clone();
            let slots = Arc::downgrade(subscriptions);
            move || {
                if accepted.recv().is_ok() {
                    run(&state, &open, &writer, &stop);
                }
                if let Some(slots) = slots.upgrade() {
                    let mut slots = slots.lock_or_recover();
                    if slots
                        .get(&subscription)
                        .is_some_and(|slot| Arc::ptr_eq(&slot.stop, &stop))
                    {
                        slots.remove(&subscription);
                    }
                }
            }
        });
    if result.is_err() {
        subscriptions.lock_or_recover().remove(&subscription);
        return writer.send_failed(
            id,
            WireBackendError::new(WireErrorCode::WorkerFailed, "cannot start member observer"),
        );
    }
    if writer.deliver_result(OperationResult::new(id, dispatch::completed(&subscription))) {
        let _ = start.send(());
    }
}

struct Source {
    owner: BackendHandle,
    feed: ResidentSubscription,
}

fn run(state: &DaemonState, open: &Open, writer: &Writer, stop: &AtomicBool) {
    let registry = state.member_registry();
    let mut sources = HashMap::new();
    let mut previous = None;
    let mut cursor = Cursor(0);
    let mut contended_since = None;
    while !stop.load(Ordering::Acquire) && !writer.is_closed() {
        let inventory = match capture(state, &registry, &mut sources) {
            Ok(Some(inventory)) => {
                contended_since = None;
                inventory
            }
            Ok(None)
                if contended_since
                    .get_or_insert_with(std::time::Instant::now)
                    .elapsed()
                    < Duration::from_secs(1) =>
            {
                thread::sleep(POLL);
                continue;
            }
            _ => break,
        };
        let (next, delivery) = match &previous {
            None => (
                cursor,
                WireDelivery::Baseline {
                    opened: (&open.request).into(),
                    cursor,
                    value: Box::new(WireBaseline::MemberSummaries((&inventory).into())),
                },
            ),
            Some(before) => {
                let changes = changes(before, &inventory);
                if changes.is_empty() {
                    thread::sleep(POLL);
                    continue;
                }
                let Some(next) = cursor.0.checked_add(1).map(Cursor) else {
                    break;
                };
                (
                    next,
                    WireDelivery::Change {
                        base: cursor,
                        cursor: next,
                        value: Box::new(WireChange::MemberSummaries(
                            changes.iter().map(Into::into).collect(),
                        )),
                    },
                )
            }
        };
        let event = WireSubscriptionEvent {
            subscription: open.stream.subscription.0.get(),
            revision: next.0,
            event: WireSubscriptionEventBody::MemberObservation {
                observation: Box::new(WireEvent {
                    stream: WireStreamId::from(&open.stream),
                    interest: WireInterest::try_from(&open.interest)
                        .expect("validated member interest"),
                    delivery,
                }),
            },
        };
        if stop.load(Ordering::Acquire) {
            return;
        }
        if !writer.send_event(event) {
            break;
        }
        cursor = next;
        previous = Some(inventory);
        thread::sleep(POLL);
    }
    if !stop.load(Ordering::Acquire)
        && !writer.is_closed()
        && !writer.try_frame(
            FrameKind::Resync,
            &WireResync {
                subscription: open.stream.subscription.0.get(),
                revision: cursor.0,
                reason: "member observation unavailable".into(),
            },
        )
    {
        writer.close(CloseReason::SubscriptionLoss);
    }
}

fn capture(
    state: &DaemonState,
    registry: &WorkspaceRegistryAdapter,
    sources: &mut HashMap<WorkspaceKey, Source>,
) -> Result<Option<Inventory>, octarium_api::BackendError> {
    let RegistryAccess::Ready(mut inventory) = registry.try_member_inventory(MAX_ROWS)? else {
        return Ok(None);
    };
    let owners = state.resident_sources();
    sources.retain(|key, source| {
        owners
            .get(key)
            .is_some_and(|owner| Arc::ptr_eq(owner, &source.owner))
    });
    for row in &mut inventory.workspaces {
        if let Some(owner) = owners.get(&row.workspace)
            && !sources.contains_key(&row.workspace)
            && let Ok(feed) = owner.resident_summaries(None)
        {
            sources.insert(
                row.workspace.clone(),
                Source {
                    owner: owner.clone(),
                    feed,
                },
            );
        }
        let Some(source) = sources.get_mut(&row.workspace) else {
            continue;
        };
        let mut valid = false;
        for _ in 0..=octarium_service::SUBSCRIPTION_CAPACITY {
            match source.feed.subscription.try_poll() {
                Ok(SubscriptionPoll::Event(event)) => match event.value {
                    ResidentChange::Upsert(member) => {
                        source.feed.snapshot.insert(member.session.clone(), member);
                    }
                    ResidentChange::Withdraw(key) => {
                        source.feed.snapshot.remove(&key);
                    }
                },
                Ok(SubscriptionPoll::Empty) => {
                    valid = true;
                    break;
                }
                Err(error) if error.code == ErrorCode::Busy => return Ok(None),
                _ => break,
            }
        }
        if !valid {
            sources.remove(&row.workspace);
            continue;
        }
        for member in &mut row.members {
            if let Some(facts) = source.feed.snapshot.get(&member.session)
                && facts.membership_epoch == member.membership_epoch
            {
                *member = facts.clone();
            }
        }
    }
    let visible: std::collections::HashSet<_> = inventory
        .workspaces
        .iter()
        .map(|row| &row.workspace)
        .collect();
    sources.retain(|key, _| visible.contains(key));
    Ok(Some(inventory))
}

fn changes(before: &Inventory, after: &Inventory) -> Vec<WorkspaceChange> {
    let old: HashMap<_, _> = before
        .workspaces
        .iter()
        .map(|row| (&row.workspace, row))
        .collect();
    let next: HashMap<_, _> = after
        .workspaces
        .iter()
        .map(|row| (&row.workspace, row))
        .collect();
    old.keys()
        .filter(|key| !next.contains_key(*key))
        .map(|key| WorkspaceChange::Remove((*key).clone()))
        .chain(
            after
                .workspaces
                .iter()
                .filter(|row| old.get(&row.workspace) != Some(row))
                .map(|row| WorkspaceChange::Upsert(row.clone())),
        )
        .collect()
}
