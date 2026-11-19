//! One buffer's syntax leaf: revision allocation, retained-update polling, the
//! worker-lost terminal and the acceptance/paint fences.
use std::{
    ops::Range,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::SyncSender,
    },
    time::{Duration, Instant},
};

use super::{
    acceptance::{
        AcceptanceContext, AcceptedHighlight, AcceptedUpdate, ParseUpdate, Slot, SourceKey,
        StaleAcceptance, SyntaxGeneration, WorkerLost,
    },
    admission::{BindingTicket, SyntaxAdmissionError, admission_error, reserve_source},
    catalog::{CatalogSnapshot, SyntaxAppearance},
    worker::Command,
};
use crate::{highlight::Highlight, parsing::SourceText};

/// Slice for `SyntaxBinding::wait`: the worker-death flag has no waker, so a
/// bounded poll is required instead of waiting the whole budget once.
const WORKER_LOSS_POLL: Duration = Duration::from_millis(25);
/// The exact context a worker-lost terminal was produced for: the admitted
/// revision plus the grammar generation the caller required (`None` = no
/// catalog was known). Cached terminals are reused only for the same context, so
/// a stale/absent catalog view cannot mask a real result for another generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LostContext {
    revision: u64,
    expected: Option<SyntaxGeneration>,
}

/// One buffer's owned syntax leaf. `submit` takes `&mut self`, so exactly one
/// submitter is enforced by the type system: revisions are allocated here and
/// are strictly increasing.
pub struct SyntaxBinding {
    pub(super) id: u64,
    pub(super) key: SourceKey,
    pub(super) language: String,
    /// Newest attempted intent (advanced before every admission attempt and
    /// never rolled back).
    pub(super) latest: Arc<AtomicU64>,
    /// Newest revision whose command was actually admitted to the worker.
    pub(super) admitted: Arc<AtomicU64>,
    pub(super) accepted: Slot,
    /// Retained worker-lost terminal for `admitted`; kept apart from `accepted`
    /// so real accepted history is never overwritten. The value is keyed by the
    /// exact context it was produced for (see [`LostContext`]).
    pub(super) lost: Mutex<Option<(LostContext, WorkerLost)>>,
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) alive: Arc<AtomicBool>,
    #[expect(
        dead_code,
        reason = "held for its Drop: keeps the binding slot counted"
    )]
    pub(super) lease: BindingTicket,
    pub(super) retained_total: Arc<AtomicUsize>,
    pub(super) next_revision: u64,
    pub(super) commands: SyncSender<Command>,
}

impl SyntaxBinding {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn key(&self) -> &SourceKey {
        &self.key
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    /// Submits exactly `source` for a freshly allocated revision and returns it.
    /// The previous intent is invalidated before reservation/admission, so every
    /// rejection (budget, queue, disconnect, close) leaves older accepted results
    /// stale rather than current for the new text. A rejected attempt consumes
    /// only itself: the caller keeps its `SourceText` and retries, and the next
    /// call gets a strictly newer revision. That retried text is the caller's own
    /// input allocation, outside the service quota until a later attempt admits
    /// it and a `SourceLease` is created.
    pub fn submit(&mut self, source: SourceText) -> Result<u64, SyntaxAdmissionError> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(SyntaxAdmissionError::Closed);
        }
        let revision = self.next_revision;
        self.next_revision = revision.saturating_add(1);
        // Invalidate the previous intent first: no later rejection may leave the
        // old acceptance current for this new source.
        self.latest.store(revision, Ordering::Release);
        let source_lease = reserve_source(&self.retained_total, source.len())?;
        self.commands
            .try_send(Command::Parse {
                id: self.id,
                revision,
                source,
                source_lease,
            })
            .map_err(admission_error)?;
        // Only a successful send is a real admission; rejections above never take
        // this revision, so a worker-lost terminal can only describe a parse that
        // was actually admitted.
        self.admitted.store(revision, Ordering::Release);
        self.lost
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        Ok(revision)
    }

    /// The retained update, if any. Never blocks and never parses. An admitted
    /// revision whose worker stopped before publishing becomes a retained
    /// `WorkerLost` terminal state once; a real result for the same revision is
    /// never overwritten by it.
    /// The retained update that is current for `expected`. `expected` is the
    /// grammar generation the caller needs (the accepted catalog's generation);
    /// `None` means no catalog is available, so real scopes cannot be current.
    /// A retained real result for another generation is never relabelled: while
    /// the worker lives it is handed over (so `accept` rejects it as replaced),
    /// and once the worker is dead the newest **admitted** revision gets one
    /// retained `WorkerLost` terminal instead. Real accepted history stays in
    /// its slot untouched.
    pub fn poll_current(&self, expected: Option<SyntaxGeneration>) -> Option<ParseUpdate> {
        let slot = self.accepted.0.try_lock().ok()?;
        self.settle(slot.as_ref(), expected)
    }

    /// Waits up to `budget` for an update of exactly `revision` that is current
    /// for `expected` (see [`Self::poll_current`]). A superseded revision keeps
    /// waiting for its own result, so a caller cannot publish scopes of foreign
    /// source under its revision. The wait is sliced so the waker-less death
    /// flag is observed without sitting out the whole budget.
    pub fn wait_current(
        &self,
        revision: u64,
        expected: Option<SyntaxGeneration>,
        budget: Duration,
    ) -> Option<ParseUpdate> {
        if revision == 0 || revision != self.admitted.load(Ordering::Acquire) {
            return None;
        }
        let deadline = Instant::now() + budget;
        let (slot, ready) = &*self.accepted;
        let mut held = slot.lock().unwrap_or_else(|poison| poison.into_inner());
        loop {
            if let Some(update) = self.settle(held.as_ref(), expected) {
                return Some(update);
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let slice = (deadline - now).min(WORKER_LOSS_POLL);
            let (next, _) = ready
                .wait_timeout(held, slice)
                .unwrap_or_else(|poison| poison.into_inner());
            held = next;
        }
    }

    fn settle(
        &self,
        slot: Option<&ParseUpdate>,
        expected: Option<SyntaxGeneration>,
    ) -> Option<ParseUpdate> {
        let alive = self.alive.load(Ordering::Acquire);
        let admitted = self.admitted.load(Ordering::Acquire);
        if self.cancelled.load(Ordering::Acquire) || admitted == 0 {
            return None;
        }
        if let Some(update) = slot {
            let real = matches!(update, ParseUpdate::Accepted(_) | ParseUpdate::Failed(_));
            let revision = update.edit_revision();
            if real && revision == admitted {
                match expected {
                    // A real result always outranks a cached terminal. Without a
                    // catalog the caller must refresh and validate it itself.
                    None => return Some(update.clone()),
                    Some(required) if update.syntax() == Some(required) => {
                        return Some(update.clone());
                    }
                    Some(required) => {
                        let published = update.syntax().map_or(0, |syntax| syntax.revision);
                        if published > required.revision {
                            // The caller's catalog view is older than what the
                            // service already published: hand the real result over
                            // so it can refresh. A stale view is never a terminal.
                            return Some(update.clone());
                        }
                        if alive {
                            // The live worker is re-parsing; accept rejects the old
                            // generation and the caller keeps waiting for the new one.
                            return Some(update.clone());
                        }
                        // The required (newer) generation has no result and cannot
                        // get one any more: the only honest terminal for this context.
                        return Some(ParseUpdate::WorkerLost(
                            self.remember_lost(admitted, expected)?,
                        ));
                    }
                }
            }
            if real && revision != admitted && alive {
                // Older real history: hand it over; accept rejects it as superseded.
                return Some(update.clone());
            }
        }
        if !alive {
            return Some(ParseUpdate::WorkerLost(
                self.remember_lost(admitted, expected)?,
            ));
        }
        None
    }

    /// Caches/returns the terminal for exactly `(revision, expected)`. A different
    /// context replaces the cache, so an old expected or `None` read can never
    /// mask a real result for another generation.
    fn remember_lost(
        &self,
        revision: u64,
        expected: Option<SyntaxGeneration>,
    ) -> Option<WorkerLost> {
        let mut lost = self
            .lost
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let context = LostContext { revision, expected };
        if let Some((cached, worker_lost)) = lost.as_ref()
            && *cached == context
        {
            return Some(worker_lost.clone());
        }
        let next = WorkerLost {
            binding: self.id,
            key: self.key.clone(),
            language: self.language.clone(),
            edit_revision: revision,
        };
        *lost = Some((context, next.clone()));
        Some(next)
    }

    /// Validates `update` against this binding incarnation, its newest attempted
    /// edit revision and the accepted grammar allocation in `catalog`. Edit,
    /// replacement, close and syntax adoption reject old acceptance; a
    /// theme-only adoption keeps the same generation and therefore still
    /// validates. A real scopes/failure update requires a real catalog
    /// (`StaleAcceptance::NoCatalog` otherwise); a `WorkerLost` terminal has no
    /// accepted grammar, so it needs no catalog and is checked against the newest
    /// **admitted** revision, never a rejected attempt.
    pub fn accept(
        &self,
        update: ParseUpdate,
        catalog: Option<&CatalogSnapshot>,
    ) -> Result<AcceptedUpdate, StaleAcceptance> {
        match update {
            ParseUpdate::Accepted(accepted) => {
                let Some(catalog) = catalog else {
                    return Err(StaleAcceptance::NoCatalog);
                };
                self.validate(&accepted.context, catalog)?;
                Ok(AcceptedUpdate::Scopes(accepted))
            }
            ParseUpdate::Failed(failure) => {
                let Some(catalog) = catalog else {
                    return Err(StaleAcceptance::NoCatalog);
                };
                self.validate(&failure.context, catalog)?;
                Ok(AcceptedUpdate::Failed(failure))
            }
            ParseUpdate::WorkerLost(lost) => {
                self.validate_identity(
                    lost.binding,
                    &lost.key,
                    &lost.language,
                    lost.edit_revision,
                )?;
                if lost.edit_revision != self.admitted.load(Ordering::Acquire) {
                    return Err(StaleAcceptance::NotAdmitted {
                        revision: lost.edit_revision,
                    });
                }
                Ok(AcceptedUpdate::WorkerLost(lost))
            }
        }
    }

    /// The safe paint entry: the same acceptance gate as [`Self::accept`] is
    /// applied to the retained scopes before any theme projection, so a paint
    /// call cannot reuse an old validation as a permanent token. A theme-only
    /// adoption keeps the generation and repaints without a parse.
    pub fn paint(
        &self,
        accepted: &AcceptedHighlight,
        catalog: &CatalogSnapshot,
        appearance: &SyntaxAppearance,
        range: Range<usize>,
    ) -> Result<Highlight, StaleAcceptance> {
        self.validate(&accepted.context, catalog)?;
        Ok(catalog.project(accepted, appearance, &range))
    }

    fn validate(
        &self,
        context: &AcceptanceContext,
        catalog: &CatalogSnapshot,
    ) -> Result<(), StaleAcceptance> {
        self.validate_identity(
            context.binding,
            &context.key,
            &context.language,
            context.edit_revision,
        )?;
        if context.syntax != catalog.generation() {
            return Err(StaleAcceptance::ReplacedSyntax {
                accepted: context.syntax,
                current: catalog.generation(),
            });
        }
        Ok(())
    }

    fn validate_identity(
        &self,
        binding: u64,
        key: &SourceKey,
        language: &str,
        edit_revision: u64,
    ) -> Result<(), StaleAcceptance> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(StaleAcceptance::Closed);
        }
        if binding != self.id {
            return Err(StaleAcceptance::ForeignBinding {
                expected: self.id,
                found: binding,
            });
        }
        if key != &self.key {
            return Err(StaleAcceptance::ForeignSource {
                expected: self.key.clone(),
                found: key.clone(),
            });
        }
        if language != self.language {
            return Err(StaleAcceptance::ForeignLanguage {
                expected: self.language.clone(),
                found: language.to_owned(),
            });
        }
        let current = self.latest.load(Ordering::Acquire);
        if edit_revision != current {
            return Err(StaleAcceptance::Superseded {
                accepted: edit_revision,
                current,
            });
        }
        Ok(())
    }

    /// The accepted `(edit revision, grammar generation)`, for an owner that must
    /// invalidate retained paint without blocking.
    pub fn accepted_identity(&self) -> Option<(u64, SyntaxGeneration)> {
        match self.accepted.0.try_lock().ok()?.as_ref()? {
            ParseUpdate::Accepted(accepted) => {
                Some((accepted.edit_revision(), accepted.context.syntax))
            }
            ParseUpdate::Failed(_) | ParseUpdate::WorkerLost(_) => None,
        }
    }

    /// Cancels this binding's work. The cancel flag is independent of command
    /// admission: the worker's line fence and idle sweep observe it even when the
    /// `Close` command cannot be queued or the channel is disconnected. Quotas
    /// return when the binding object and the worker state actually drop their
    /// leases, not here.
    pub fn close(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _ = self.commands.try_send(Command::Close { id: self.id });
    }
}

impl Drop for SyntaxBinding {
    fn drop(&mut self) {
        self.close();
    }
}
