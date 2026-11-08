//! Client-local draft IO. Disk admission/polling is nonblocking; execution
//! authority never owns this port. Only committed import receipts permit ACK.
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::AppContext;
use octarium_api::{
    BackendError, ErrorCode, QueueRecoveryKey, RequestHandle, SessionDraft,
    SessionDraftPersistence, SessionKey, requests::RequestPoll,
};

use super::{SessionController, SessionId};

pub(super) struct DraftPersistence {
    port: Arc<dyn SessionDraftPersistence>,
    wake: Option<octarium_api::Wake>,
    sessions: HashMap<SessionId, DraftState>,
}

struct DraftState {
    key: SessionKey,
    incarnation: u64,
    document: Option<SessionDraft>,
    pending: Option<Pending>,
    // Exact replacement survives an uncertain commit receipt. Newer edits may
    // follow it, but must never replace its old-revision retry.
    transaction: Option<SessionDraft>,
    staged: VecDeque<SessionDraft>,
    retry: Option<Instant>,
    failures: u32,
    error: Option<BackendError>,
    conflicted: bool,
}

struct Pending {
    handle: RequestHandle<SessionDraft>,
    expected: Option<SessionDraft>,
    notified: bool,
    check_at: Instant,
}

impl DraftPersistence {
    pub(super) fn new(
        port: Arc<dyn SessionDraftPersistence>,
        wake: Option<octarium_api::Wake>,
    ) -> Self {
        Self {
            port,
            wake,
            sessions: HashMap::new(),
        }
    }
}

impl SessionController {
    pub(super) fn begin_draft_loading(&mut self, id: &SessionId, incarnation: u64) {
        let Ok(key) = self.backend_key(id) else {
            return;
        };
        if let Some(persistence) = &mut self.draft_persistence {
            persistence.sessions.insert(
                id.clone(),
                DraftState {
                    key,
                    incarnation,
                    document: None,
                    pending: None,
                    transaction: None,
                    staged: VecDeque::new(),
                    retry: None,
                    failures: 0,
                    error: None,
                    conflicted: false,
                },
            );
        }
    }

    pub(super) fn draft_import_is_durable(&self, key: &QueueRecoveryKey) -> bool {
        self.draft_persistence.as_ref().is_none_or(|persistence| {
            persistence
                .sessions
                .get(&key.lease.session.session)
                .is_some_and(|state| {
                    state.key == key.lease.session
                        && state
                            .document
                            .as_ref()
                            .is_some_and(|document| document.imported().contains(key))
                })
        })
    }

    /// Freeze the payload and proof in the same transaction before allowing
    /// subsequent editor changes. An earlier write may still be in flight.
    pub(super) fn stage_draft_import<C: AppContext>(&mut self, id: &SessionId, cx: &C) {
        let Some(persistence) = &mut self.draft_persistence else {
            return;
        };
        let Some(state) = persistence.sessions.get_mut(id) else {
            return;
        };
        let Some(owned) = self
            .sessions
            .get(id)
            .filter(|owned| owned.open_token == state.incarnation)
        else {
            return;
        };
        let snapshot = owned.resource.read_with(cx, |resource, _| {
            SessionDraft::new(
                0,
                resource.drafts().clone(),
                resource.draft_imports().to_vec(),
            )
        });
        state.staged.push_back(snapshot);
    }

    /// Poll original handles, then capture all silent editor/resource changes.
    /// Accepted commits remain owned by the IO worker if this controller drops.
    pub(super) fn drive_draft_persistence<C: AppContext>(
        &mut self,
        now: Instant,
        cx: &mut C,
    ) -> bool {
        let Some(persistence) = &mut self.draft_persistence else {
            return false;
        };
        let mut changed = false;
        let mut notices = Vec::new();
        for (id, state) in &mut persistence.sessions {
            let Some(owned) = self
                .sessions
                .get(id)
                .filter(|owned| owned.open_token == state.incarnation)
            else {
                continue;
            };
            if let Some(pending) = &mut state.pending {
                pending.check_at = now + Duration::from_millis(100);
                if !pending.notified
                    && let Some(wake) = &persistence.wake
                {
                    pending.notified = pending.handle.notify_when_complete(wake.clone()).is_ok();
                }
                let outcome = match pending.handle.try_poll() {
                    Ok(RequestPoll::Pending) => None,
                    Ok(RequestPoll::Ready(result)) => Some(result),
                    Err(error) if error.code == ErrorCode::Busy => None,
                    Err(error) => Some(Err(error)),
                };
                if let Some(mut outcome) = outcome {
                    let pending = state.pending.take().unwrap();
                    if let (Ok(actual), Some(expected)) = (&outcome, &pending.expected)
                        && (actual.revision() < expected.revision()
                            || actual.drafts() != expected.drafts()
                            || !expected
                                .imported()
                                .iter()
                                .all(|receipt| actual.imported().contains(receipt)))
                    {
                        outcome = Err(BackendError::new(
                            ErrorCode::InvalidInput,
                            "invalid local draft commit receipt",
                        ));
                    }
                    match outcome {
                        Ok(document) => {
                            if state.document.is_none() {
                                owned.resource.update(cx, |resource, cx| {
                                    resource.hydrate_drafts(&document);
                                    cx.notify();
                                });
                            } else {
                                owned.resource.update(cx, |resource, cx| {
                                    if resource.reconcile_draft_imports(document.imported()) {
                                        cx.notify();
                                    }
                                });
                            }
                            state.document = Some(document);
                            state.transaction = None;
                            state.failures = 0;
                            state.retry = None;
                            state.error = None;
                        }
                        Err(error) => {
                            state.fail(error.clone(), now);
                            notices.push((id.clone(), error));
                        }
                    }
                    changed = true;
                }
            }
            if state.pending.is_some()
                || state.conflicted
                || state.retry.is_some_and(|retry| retry > now)
            {
                continue;
            }
            let admission = if let Some(document) = &state.document {
                owned.panel.update(cx, |panel, cx| {
                    panel.prepare_queue_restoration(cx);
                });
                if state.transaction.is_none() {
                    let desired = state.staged.pop_front().unwrap_or_else(|| {
                        owned.resource.read_with(cx, |resource, _| {
                            SessionDraft::new(
                                0,
                                resource.drafts().clone(),
                                resource.draft_imports().to_vec(),
                            )
                        })
                    });
                    let mut imported = document.imported().to_vec();
                    for receipt in desired.imported() {
                        if !imported.contains(receipt) {
                            imported.push(receipt.clone());
                        }
                    }
                    if desired.drafts() == document.drafts() && imported == document.imported() {
                        continue;
                    }
                    state.transaction = Some(SessionDraft::new(
                        document.revision(),
                        desired.drafts().clone(),
                        imported,
                    ));
                }
                let desired = state.transaction.as_ref().unwrap();
                persistence
                    .port
                    .commit(
                        state.key.clone(),
                        desired.revision(),
                        desired.drafts().clone(),
                        desired.imported().to_vec(),
                    )
                    .map(|handle| Pending {
                        handle,
                        expected: Some(desired.clone()),
                        notified: false,
                        check_at: now + Duration::from_millis(100),
                    })
            } else {
                persistence
                    .port
                    .load(state.key.clone())
                    .map(|handle| Pending {
                        handle,
                        expected: None,
                        notified: false,
                        check_at: now + Duration::from_millis(100),
                    })
            };
            match admission {
                Ok(mut pending) => {
                    if let Some(wake) = &persistence.wake {
                        pending.notified =
                            pending.handle.notify_when_complete(wake.clone()).is_ok();
                    }
                    state.pending = Some(pending);
                }
                Err(error) => {
                    state.fail(error.clone(), now);
                    notices.push((id.clone(), error));
                }
            }
        }
        for (id, error) in notices {
            self.diagnostic(&id, error.to_string(), cx);
        }
        changed
    }

    pub(super) fn forget_draft_state(&mut self, id: &SessionId) {
        if let Some(persistence) = &mut self.draft_persistence {
            persistence.sessions.remove(id);
        }
    }

    pub(super) fn draft_retry(&self) -> Option<Instant> {
        self.draft_persistence.as_ref().and_then(|persistence| {
            persistence
                .sessions
                .values()
                .flat_map(|state| {
                    state
                        .retry
                        .into_iter()
                        .chain(state.pending.as_ref().map(|pending| pending.check_at))
                })
                .min()
        })
    }

    pub(super) fn drafts_settled<C: AppContext>(&self, id: &SessionId, cx: &C) -> bool {
        self.draft_persistence.as_ref().is_none_or(|persistence| {
            persistence.sessions.get(id).is_some_and(|state| {
                state.pending.is_none()
                    && state.transaction.is_none()
                    && state.staged.is_empty()
                    && !state.conflicted
                    && state.document.as_ref().is_some_and(|document| {
                        self.sessions.get(id).is_some_and(|owned| {
                            owned.open_token == state.incarnation
                                && owned.resource.read_with(cx, |resource, _| {
                                    resource.drafts_ready()
                                        && resource.drafts() == document.drafts()
                                        && resource.draft_imports() == document.imported()
                                })
                        })
                    })
            })
        })
    }
}

impl DraftState {
    fn fail(&mut self, error: BackendError, now: Instant) {
        self.conflicted |= matches!(
            error.code,
            ErrorCode::StaleRevision | ErrorCode::InvalidInput
        );
        self.failures = self.failures.saturating_add(1);
        self.retry = (!self.conflicted)
            .then_some(now + std::time::Duration::from_millis(100 << self.failures.min(5)));
        self.error = Some(error);
    }
}
