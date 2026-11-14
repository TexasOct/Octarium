//! Syntax resources and incremental parsing off the UI thread.
//!
//! [`SyntaxService`] owns the accepted [`ResourceRegistry`] and the only parser
//! checkpoints, on its worker thread. The UI holds cloneable catalog/status
//! snapshots and typed resource actions; a [`SyntaxBinding`] carries exactly one
//! source and publishes a result only for the newest attempted edit revision, the
//! binding's incarnation, its canonical language and the accepted syntax
//! allocation/revision. Closing cancels the worker's work independently of
//! command admission, and a theme change never reaches the parser:
//! [`SyntaxBinding::paint`] re-projects accepted scopes.
//!
//! Admission is bounded by ownership, not by deltas: every **admitted** source
//! generation carries a lease that stays counted until the last holder (queued
//! command, worker pending/last, checkpoint, accepted update, active parse) drops
//! it; the caller's retry/raw input is caller-owned and outside this quota. Every
//! live binding carries a binding lease held by the foreground binding and the
//! worker state alike. Resource action receipts are reserved before admission,
//! claimed by request ID, and an abnormal worker exit turns unresolved requests
//! into `Unknown`.
//!
//! Attempted intent and admitted parse identity are kept apart: every attempt
//! advances the source fence, but only a successful send takes the admitted
//! revision, so a worker-lost terminal can never describe a parse that was never
//! admitted.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, TryLockError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    LanguageInfo, ResourceStatus, ThemeInfo,
    highlight::Highlight,
    parsing::{self, ParsedDocument, ScopeDocument, ScopeRun, SourceText},
    registry::{self, ResourceRegistry, Snapshot},
};

/// Canonical identity of the source a binding parses. Files owns admission and
/// supplies it; the adapter only fences publications with it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceKey(Arc<str>);

impl SourceKey {
    pub fn new(key: impl Into<Arc<str>>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The accepted grammar allocation and its revision. The address is an
/// observation of the live `Arc<SyntaxSet>`, never a persisted ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxGeneration {
    pub revision: u64,
    pub allocation: usize,
}

/// Exactly what an accepted or failed parse was produced for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptanceContext {
    /// Binding incarnation; never reused.
    pub binding: u64,
    pub key: SourceKey,
    pub language: String,
    pub edit_revision: u64,
    pub syntax: SyntaxGeneration,
}

/// Why a retained update may not be adopted or painted now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaleAcceptance {
    Closed,
    ForeignBinding {
        expected: u64,
        found: u64,
    },
    ForeignSource {
        expected: SourceKey,
        found: SourceKey,
    },
    ForeignLanguage {
        expected: String,
        found: String,
    },
    Superseded {
        accepted: u64,
        current: u64,
    },
    ReplacedSyntax {
        accepted: SyntaxGeneration,
        current: SyntaxGeneration,
    },
    /// A real scopes/failure update was offered without a real accepted catalog.
    NoCatalog,
    /// A `WorkerLost` terminal named a revision this binding never admitted.
    NotAdmitted {
        revision: u64,
    },
}

impl fmt::Display for StaleAcceptance {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "syntax binding is closed"),
            Self::ForeignBinding { expected, found } => {
                write!(
                    formatter,
                    "accepted update belongs to binding {found}, not {expected}"
                )
            }
            Self::ForeignSource { expected, found } => write!(
                formatter,
                "accepted update is for source '{}', not '{}'",
                found.as_str(),
                expected.as_str()
            ),
            Self::ForeignLanguage { expected, found } => write!(
                formatter,
                "accepted update is for language '{found}', not '{expected}'"
            ),
            Self::Superseded { accepted, current } => write!(
                formatter,
                "accepted update is for edit revision {accepted}; the newest attempted revision is {current}"
            ),
            Self::ReplacedSyntax { accepted, current } => write!(
                formatter,
                "accepted update is for grammar revision {} (allocation {}); the accepted revision is {} (allocation {})",
                accepted.revision, accepted.allocation, current.revision, current.allocation
            ),
            Self::NoCatalog => write!(
                formatter,
                "a real parse result cannot be validated without an accepted catalog"
            ),
            Self::NotAdmitted { revision } => write!(
                formatter,
                "worker-lost terminal names edit revision {revision}, which this binding never admitted"
            ),
        }
    }
}

/// The accepted resource catalogs and the exact snapshot that produced them. A
/// clone is cheap and holds no lock; `None` until the worker accepted the
/// bundled resources.
#[derive(Clone)]
pub struct CatalogSnapshot {
    snapshot: Arc<Snapshot>,
    generation: SyntaxGeneration,
    languages: Arc<[LanguageInfo]>,
    themes: Arc<[ThemeInfo]>,
    status: ResourceStatus,
}

impl CatalogSnapshot {
    pub fn status(&self) -> &ResourceStatus {
        &self.status
    }

    pub fn languages(&self) -> &[LanguageInfo] {
        &self.languages
    }

    pub fn themes(&self) -> &[ThemeInfo] {
        &self.themes
    }

    /// The accepted grammar allocation/revision. Theme-only adoption changes
    /// `status().theme_revision` but not this generation.
    pub fn generation(&self) -> SyntaxGeneration {
        self.generation
    }

    /// The canonical language ID for this accepted grammar allocation. Pure; the
    /// path and first line come from the owning file resource and admission of a
    /// language ID stays with Files.
    pub fn detect(&self, path: &Path, first_line: &str) -> String {
        self.snapshot.detect(path, first_line)
    }

    /// The accepted theme's canvas color, resolved with the same missing-ID
    /// fallback as token projection. Read-only previews need an honest light or
    /// dark canvas even when the surrounding application has the opposite mode.
    pub fn theme_background(
        &self,
        appearance: &SyntaxAppearance,
    ) -> Option<crate::highlight::Rgba> {
        let (theme, _) = self
            .snapshot
            .theme(appearance.dark, appearance.theme.as_deref());
        theme
            .settings
            .background
            .map(|color| crate::highlight::Rgba {
                r: color.r,
                g: color.g,
                b: color.b,
                a: color.a,
            })
    }

    /// Theme projection only; the caller must have validated the acceptance
    /// against a live binding first ([`SyntaxBinding::paint`] is that gate).
    fn project(
        &self,
        accepted: &AcceptedHighlight,
        appearance: &SyntaxAppearance,
        range: &Range<usize>,
    ) -> Highlight {
        crate::highlight::project(
            &accepted.document,
            &self.snapshot,
            appearance.dark,
            appearance.theme.as_deref(),
            range,
        )
    }
}

/// What the service can say about the accepted catalog right now. A busy
/// mailbox and a bootstrap that has not published yet are both `Pending`, never
/// terminal: a consumer must keep its request pending instead of reporting the
/// range current.
#[derive(Clone)]
pub enum CatalogRead {
    Ready(CatalogSnapshot),
    Pending,
    Unavailable,
}

/// The theme selection a paint uses. Settings owns the persisted choice; the
/// adapter only resolves it against accepted resources.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyntaxAppearance {
    pub dark: bool,
    pub theme: Option<String>,
}

/// One typed resource action. `Completed` carries the accepted status after the
/// action (including candidate diagnostics); `Rejected` means the worker could
/// not run the action at all; `Unknown` means the worker stopped before
/// reporting — the mutation may or may not have happened and must not be
/// replayed automatically.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceOutcome {
    Completed {
        request: u64,
        status: ResourceStatus,
    },
    Rejected {
        request: u64,
        error: String,
    },
    Unknown {
        request: u64,
    },
}

impl ResourceOutcome {
    pub fn request(&self) -> u64 {
        match self {
            Self::Completed { request, .. }
            | Self::Rejected { request, .. }
            | Self::Unknown { request } => *request,
        }
    }
}

/// Observable worker/consumer diagnostics. Parse failures keep their exact
/// acceptance context; admission failures name the binding (0 when no binding
/// was admitted) and the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxDiagnostic {
    Parse(ParseFailure),
    Admission { binding: u64, error: String },
}

/// The accepted parse result for exactly one submitted edit revision. The
/// source lease keeps that generation counted for as long as any consumer holds
/// this value or the worker keeps the update.
#[derive(Clone)]
pub struct AcceptedHighlight {
    context: AcceptanceContext,
    document: Arc<ScopeDocument>,
    #[expect(
        dead_code,
        reason = "held for its Drop: keeps the source generation counted"
    )]
    source: SourceTicket,
}

impl AcceptedHighlight {
    pub fn context(&self) -> &AcceptanceContext {
        &self.context
    }

    pub fn key(&self) -> &SourceKey {
        &self.context.key
    }

    pub fn language(&self) -> &str {
        &self.context.language
    }

    pub fn edit_revision(&self) -> u64 {
        self.context.edit_revision
    }

    /// The accepted grammar revision that produced these scopes.
    pub fn syntax_revision(&self) -> u64 {
        self.context.syntax.revision
    }

    /// A borrowed view of the accepted scopes for exactly the submitted source.
    /// The view cannot outlive this highlight, so the source lease travels with
    /// every accepted clone; only the values [`ScopeView::runs`] returns are the
    /// caller's own output allocation.
    pub fn scopes(&self) -> ScopeView<'_> {
        ScopeView {
            document: &self.document,
        }
    }

    /// Why the last parse reused or re-parsed lines, for bounded diagnostics.
    pub fn parsed_lines(&self) -> usize {
        self.document.parsed_lines
    }

    pub fn reused_lines(&self) -> usize {
        self.document.reused_lines
    }
}

/// Borrowed access to accepted scopes. It never exposes the internal
/// `ScopeDocument`/`SourceText`, so no caller can keep document storage after the
/// accepted highlight (and its source lease) is dropped; the derived vector from
/// [`Self::runs`] is the caller's own output.
pub struct ScopeView<'a> {
    document: &'a ScopeDocument,
}

impl ScopeView<'_> {
    pub fn source_str(&self) -> &str {
        self.document.source.as_str()
    }

    pub fn len(&self) -> usize {
        self.document.source.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn line_count(&self) -> usize {
        self.document.starts.len()
    }

    /// LF-based UTF-8 line starts of the accepted source, borrowed for the life
    /// of this view.
    pub fn line_starts(&self) -> &[usize] {
        &self.document.starts
    }

    /// Scope runs clipped to `range`; the returned vector is the caller's own
    /// output, not additional retained service state.
    pub fn runs(&self, range: Range<usize>) -> Vec<ScopeRun> {
        self.document.runs(&range)
    }
}

/// A parse failure for exactly one attempted revision. The binding stays usable
/// and the next submission is a fresh revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseFailure {
    pub context: AcceptanceContext,
    pub error: String,
}

/// What a binding holds for its owner.
#[derive(Clone)]
pub enum ParseUpdate {
    Accepted(AcceptedHighlight),
    Failed(ParseFailure),
    /// The worker stopped after this revision was admitted and before any result
    /// for it was published. Retained once; not a fabricated parse result and
    /// never carrying an accepted grammar generation.
    WorkerLost(WorkerLost),
}

impl ParseUpdate {
    pub fn edit_revision(&self) -> u64 {
        match self {
            Self::Accepted(accepted) => accepted.context.edit_revision,
            Self::Failed(failure) => failure.context.edit_revision,
            Self::WorkerLost(lost) => lost.edit_revision,
        }
    }

    /// The accepted grammar generation of a real parse result; `None` for the
    /// worker-lost terminal state.
    pub fn syntax(&self) -> Option<SyntaxGeneration> {
        match self {
            Self::Accepted(accepted) => Some(accepted.context.syntax),
            Self::Failed(failure) => Some(failure.context.syntax),
            Self::WorkerLost(_) => None,
        }
    }
}

/// The terminal state of an admitted revision whose worker disappeared before
/// publishing any result. It names the exact binding/source/revision but carries
/// no grammar acceptance: the text has no current scopes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerLost {
    pub binding: u64,
    pub key: SourceKey,
    pub language: String,
    pub edit_revision: u64,
}

/// A validated update: adopting the scopes or clearing them is this consumer's
/// choice, but the fences above already held.
#[derive(Clone)]
pub enum AcceptedUpdate {
    Scopes(AcceptedHighlight),
    Failed(ParseFailure),
    WorkerLost(WorkerLost),
}

/// Non-blocking admission errors. `Backpressured` means "retry later with a
/// fresh attempt"; `WorkerUnavailable` means the worker channel is gone and
/// retrying cannot succeed; nothing was admitted in either case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxAdmissionError {
    Closed,
    BindingsExhausted { limit: usize },
    SourceBudget { retained: usize, limit: usize },
    ReceiptsExhausted { limit: usize },
    Backpressured(String),
    WorkerUnavailable(String),
}

impl fmt::Display for SyntaxAdmissionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "syntax binding is closed"),
            Self::BindingsExhausted { limit } => write!(
                formatter,
                "syntax service holds {limit} live bindings; close one before opening another"
            ),
            Self::SourceBudget { retained, limit } => write!(
                formatter,
                "syntax service retains {retained} source bytes; the budget is {limit}; close a binding or submit a smaller source"
            ),
            Self::ReceiptsExhausted { limit } => write!(
                formatter,
                "syntax service has {limit} unclaimed resource receipts; claim them before another resource action"
            ),
            Self::Backpressured(error) => {
                write!(formatter, "syntax worker is busy; retry later: {error}")
            }
            Self::WorkerUnavailable(error) => {
                write!(formatter, "syntax worker is unavailable: {error}")
            }
        }
    }
}

type Slot = Arc<(Mutex<Option<ParseUpdate>>, Condvar)>;

/// The exact context a worker-lost terminal was produced for: the admitted
/// revision plus the grammar generation the caller required (`None` = no
/// catalog was known). Cached terminals are reused only for the same context, so
/// a stale/absent catalog view cannot mask a real result for another generation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LostContext {
    revision: u64,
    expected: Option<SyntaxGeneration>,
}
/// One submitted source generation counted from reservation until its last
/// holder drops it.
type SourceTicket = Arc<SourceLease>;
/// One live-binding slot, shared by the foreground binding and the worker state.
type BindingTicket = Arc<BindingLease>;

struct SourceLease {
    retained: Arc<AtomicUsize>,
    bytes: usize,
}

impl SourceLease {
    fn reserve(retained: &Arc<AtomicUsize>, bytes: usize) -> Result<Self, SyntaxAdmissionError> {
        reserve_source(retained, bytes)?;
        Ok(Self {
            retained: retained.clone(),
            bytes,
        })
    }
}

impl Drop for SourceLease {
    fn drop(&mut self) {
        self.retained.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

struct BindingLease {
    live: Arc<AtomicUsize>,
}

impl Drop for BindingLease {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One buffer's owned syntax leaf. `submit` takes `&mut self`, so exactly one
/// submitter is enforced by the type system: revisions are allocated here and
/// are strictly increasing.
pub struct SyntaxBinding {
    id: u64,
    key: SourceKey,
    language: String,
    /// Newest attempted intent (advanced before every admission attempt and
    /// never rolled back).
    latest: Arc<AtomicU64>,
    /// Newest revision whose command was actually admitted to the worker.
    admitted: Arc<AtomicU64>,
    accepted: Slot,
    /// Retained worker-lost terminal for `admitted`; kept apart from `accepted`
    /// so real accepted history is never overwritten. The value is keyed by the
    /// exact context it was produced for (see [`LostContext`]).
    lost: Mutex<Option<(LostContext, WorkerLost)>>,
    cancelled: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    #[expect(
        dead_code,
        reason = "held for its Drop: keeps the binding slot counted"
    )]
    lease: BindingTicket,
    retained_total: Arc<AtomicUsize>,
    next_revision: u64,
    commands: SyncSender<Command>,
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
        let source_lease = Arc::new(SourceLease::reserve(&self.retained_total, source.len())?);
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

/// The resource owner and parser worker handle. Clones share one worker; the
/// worker thread ends only after every sender (service clones, live bindings and
/// registered highlighter factories) is dropped.
#[derive(Clone)]
pub struct SyntaxService {
    commands: SyncSender<Command>,
    output: Arc<Mutex<Mailbox>>,
    alive: Arc<AtomicBool>,
    live: Arc<AtomicUsize>,
    retained_total: Arc<AtomicUsize>,
    next_binding: Arc<AtomicU64>,
    next_request: Arc<AtomicU64>,
}

impl SyntaxService {
    /// Starts the worker, which builds the bundled resources and accepts
    /// `directory` (the production `syntax-resources` child) before any parse.
    /// A missing or invalid directory keeps the bundled assets and reports
    /// diagnostics through [`Self::catalog`].
    pub fn start(directory: PathBuf) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel(COMMAND_QUEUE);
        let output = Arc::new(Mutex::new(Mailbox::default()));
        let alive = Arc::new(AtomicBool::new(true));
        let worker_output = output.clone();
        let worker_alive = alive.clone();
        thread::Builder::new()
            .name("octarium-nsh-syntax".into())
            .spawn(move || Worker::new(directory, receiver, worker_output, worker_alive).run())
            .map_err(|error| format!("syntax worker did not start: {error}"))?;
        Ok(Self {
            commands,
            output,
            alive,
            live: Arc::new(AtomicUsize::new(0)),
            retained_total: Arc::new(AtomicUsize::new(0)),
            next_binding: Arc::new(AtomicU64::new(1)),
            next_request: Arc::new(AtomicU64::new(1)),
        })
    }

    /// The accepted catalog, or why it cannot be read right now. A momentarily
    /// busy mailbox and a not-yet-published bootstrap state are `Pending`, not
    /// terminal: the requested range must not be reported current in that case.
    /// A failed bootstrap **or a worker that died before publishing** is
    /// `Unavailable`, so a first-catalog worker loss can never stay `Pending`.
    pub fn catalog_state(&self) -> CatalogRead {
        let alive = self.alive.load(Ordering::Acquire);
        let classify = |mailbox: &Mailbox| match &mailbox.catalog {
            // A published catalog stays usable even after the worker stops.
            Some(catalog) => CatalogRead::Ready(catalog.clone()),
            // Only a dead worker that never published anything is terminal here.
            None if mailbox.bootstrap.is_some() || !alive => CatalogRead::Unavailable,
            None => CatalogRead::Pending,
        };
        match self.output.try_lock() {
            Ok(mailbox) => classify(&mailbox),
            // A busy (or momentarily poisoned) mailbox is never evidence that no
            // catalog exists: keep it retryable regardless of worker liveness.
            Err(TryLockError::WouldBlock) => CatalogRead::Pending,
            Err(TryLockError::Poisoned(poison)) => classify(&poison.into_inner()),
        }
    }

    /// Whether the parser worker is still running. A consumer uses this to tell
    /// a transient busy/pending read from a terminal worker loss.
    pub fn worker_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    /// Claims the terminal receipt of exactly `request`. `None` while the action
    /// is still pending (or the mailbox is momentarily busy): retry later. The
    /// alive check, the pending→`Unknown` conversion and the take happen under
    /// one mailbox guard, so an admission rollback cannot leave an orphan
    /// receipt. A receipt is delivered at most once; after an abnormal worker
    /// exit an unresolved request becomes `Unknown` (never a fabricated success,
    /// never an automatic replay).
    pub fn claim(&self, request: u64) -> Option<ResourceOutcome> {
        let mut mailbox = self.output.try_lock().ok()?;
        if mailbox.pending.contains(&request) {
            if self.alive.load(Ordering::Acquire) {
                return None;
            }
            mailbox.pending.remove(&request);
            mailbox
                .receipts
                .insert(request, ResourceOutcome::Unknown { request });
        }
        let outcome = mailbox.receipts.remove(&request)?;
        mailbox.unclaimed = mailbox.unclaimed.saturating_sub(1);
        Some(outcome)
    }

    /// Pops one observable diagnostic, oldest first.
    pub fn diagnostic(&self) -> Option<SyntaxDiagnostic> {
        self.output.try_lock().ok()?.diagnostics.pop_front()
    }

    /// Records a consumer-side admission failure so a plain fallback is
    /// observable rather than swallowed.
    pub fn note_admission_failure(&self, binding: u64, error: String) {
        self.push_diagnostic(SyntaxDiagnostic::Admission { binding, error });
    }

    /// Why the bundled resources could not be built at all; parsing is then
    /// unavailable and every binding stays plain.
    pub fn bootstrap_error(&self) -> Option<String> {
        self.output.try_lock().ok()?.bootstrap.clone()
    }

    /// Live bindings currently holding a binding lease.
    pub fn live_bindings(&self) -> usize {
        self.live.load(Ordering::Relaxed)
    }

    /// Logical source payload currently leased by the service (each submitted
    /// generation counted once until its last holder drops it).
    pub fn retained_source(&self) -> usize {
        self.retained_total.load(Ordering::Relaxed)
    }

    /// Explicit reload of the accepted resource directory, retrying resources
    /// whose last candidate failed. Returns the request ID whose receipt must be
    /// claimed; admission is refused instead of dropping a receipt.
    pub fn reload(&self) -> Result<u64, SyntaxAdmissionError> {
        self.admit_resource(|request| Command::Reload { request })
    }

    /// Imports one `.sublime-syntax`/`.tmTheme` file into the resource directory
    /// on the worker, then reloads. The accepted registry stays intact until the
    /// candidate validates.
    pub fn import(&self, source: PathBuf) -> Result<u64, SyntaxAdmissionError> {
        self.admit_resource(|request| Command::Import { request, source })
    }

    /// Opens one buffer leaf. The binding is admitted off the UI thread and owns
    /// its own cancellation. The worker state holds a clone of the same binding
    /// lease, so a not-yet-processed open cannot inflate `live_bindings`.
    pub fn open(
        &self,
        key: SourceKey,
        language: String,
    ) -> Result<SyntaxBinding, SyntaxAdmissionError> {
        reserve_binding(&self.live)?;
        let lease: BindingTicket = Arc::new(BindingLease {
            live: self.live.clone(),
        });
        let id = self.next_binding.fetch_add(1, Ordering::Relaxed);
        let latest = Arc::new(AtomicU64::new(0));
        let admitted = Arc::new(AtomicU64::new(0));
        let accepted = Arc::new((Mutex::new(None), Condvar::new()));
        let cancelled = Arc::new(AtomicBool::new(false));
        self.commands
            .try_send(Command::Open {
                id,
                key: key.clone(),
                language: language.clone(),
                latest: latest.clone(),
                accepted: accepted.clone(),
                cancelled: cancelled.clone(),
                lease: lease.clone(),
            })
            .map_err(admission_error)?;
        Ok(SyntaxBinding {
            id,
            key,
            language,
            latest,
            admitted,
            accepted,
            lost: Mutex::new(None),
            cancelled,
            alive: self.alive.clone(),
            lease,
            retained_total: self.retained_total.clone(),
            next_revision: 1,
            commands: self.commands.clone(),
        })
    }

    fn admit_resource(
        &self,
        command: impl FnOnce(u64) -> Command,
    ) -> Result<u64, SyntaxAdmissionError> {
        // One mailbox guard linearizes capacity reservation, pending registration,
        // the alive check and the nonblocking send: a concurrent claim can never
        // convert this reservation before the send outcome is known.
        let mut mailbox = self
            .output
            .try_lock()
            .map_err(|_| SyntaxAdmissionError::Backpressured("syntax mailbox is busy".into()))?;
        if !self.alive.load(Ordering::Acquire) {
            return Err(SyntaxAdmissionError::WorkerUnavailable(
                "syntax worker has stopped".into(),
            ));
        }
        if mailbox.unclaimed >= RECEIPT_LIMIT {
            return Err(SyntaxAdmissionError::ReceiptsExhausted {
                limit: RECEIPT_LIMIT,
            });
        }
        let request = self.next_request.fetch_add(1, Ordering::Relaxed);
        mailbox.pending.insert(request);
        mailbox.unclaimed += 1;
        match self.commands.try_send(command(request)) {
            Ok(()) => Ok(request),
            Err(error) => {
                // Remove exactly this reservation; never touch a published result.
                mailbox.pending.remove(&request);
                mailbox.unclaimed -= 1;
                Err(admission_error(error))
            }
        }
    }

    fn push_diagnostic(&self, diagnostic: SyntaxDiagnostic) {
        let mut mailbox = self
            .output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        mailbox.diagnostics.push_back(diagnostic);
        while mailbox.diagnostics.len() > DIAGNOSTIC_LIMIT {
            mailbox.diagnostics.pop_front();
            mailbox.dropped_diagnostics += 1;
        }
    }
}

const COMMAND_QUEUE: usize = 32;
/// Commands serviced per scheduling turn; at most one full queue, so a
/// continuous producer cannot starve ready parse work.
const COMMANDS_PER_TURN: usize = COMMAND_QUEUE;
/// Unclaimed resource receipts: admission is refused past this instead of
/// evicting a receipt.
const RECEIPT_LIMIT: usize = 8;
/// Observable diagnostics kept; older ones are counted in `dropped_diagnostics`.
const DIAGNOSTIC_LIMIT: usize = 8;
/// Live bindings per service. The binding lease returns the slot only when the
/// foreground binding and the worker state have both dropped it.
const LIVE_BINDINGS: usize = 64;
/// Logical source payload leased across all retained generations: at most 16
/// unreleased 1 MiB generations, the 17th is refused; `submit` reserves each
/// generation's full length, not a delta. This is a payload budget, not an RSS
/// claim. A checkpoint keeps the lease of the generation its lines came from,
/// but the original parser reuses `Rc<Line>` checkpoints from earlier
/// generations; those antecedent allocations are not separately metered and
/// this budget does not prove every ancestor holder is tracked. The honest
/// envelope is at most one checkpoint per live binding, its line-text partition
/// bounded by one counted generation, with grammar-dependent scope runs and
/// `ParseState` outside the byte budget.
const RETAINED_SOURCE: usize = 16 * 1024 * 1024;
/// Idle wake-up so a closed binding whose `Close` was refused is reclaimed.
const IDLE_POLL: Duration = Duration::from_millis(250);
/// Slice for `SyntaxBinding::wait`: the worker-death flag has no waker, so a
/// bounded poll is required instead of waiting the whole budget once.
const WORKER_LOSS_POLL: Duration = Duration::from_millis(25);

#[derive(Default)]
struct Mailbox {
    catalog: Option<CatalogSnapshot>,
    receipts: BTreeMap<u64, ResourceOutcome>,
    /// Admitted resource requests whose terminal receipt has not arrived.
    pending: BTreeSet<u64>,
    /// Admitted actions whose terminal receipt is still unclaimed; stays within
    /// `RECEIPT_LIMIT` because reservation and rollback share this guard.
    unclaimed: usize,
    diagnostics: VecDeque<SyntaxDiagnostic>,
    dropped_diagnostics: u64,
    bootstrap: Option<String>,
}

enum Command {
    Open {
        id: u64,
        key: SourceKey,
        language: String,
        latest: Arc<AtomicU64>,
        accepted: Slot,
        cancelled: Arc<AtomicBool>,
        lease: BindingTicket,
    },
    Parse {
        id: u64,
        revision: u64,
        source: SourceText,
        source_lease: SourceTicket,
    },
    Close {
        id: u64,
    },
    Reload {
        request: u64,
    },
    Import {
        request: u64,
        source: PathBuf,
    },
}

struct BindingState {
    key: SourceKey,
    language: String,
    latest: Arc<AtomicU64>,
    accepted: Slot,
    cancelled: Arc<AtomicBool>,
    pending: Option<(u64, SourceText, SourceTicket)>,
    /// The newest published attempt: what a grammar adoption must re-parse. It
    /// keeps that generation's source lease alive.
    last: Option<(u64, SourceText, SourceTicket)>,
    checkpoint: Option<(Rc<ParsedDocument>, SourceTicket)>,
    queued: bool,
    /// Holds the binding slot until this worker state is dropped.
    #[expect(dead_code, reason = "held for its Drop")]
    lease: BindingTicket,
}

/// One parse step: idle, progressed (including a skipped/cancelled entry) or a
/// failure that must also become observable on the service mailbox.
enum ParseStep {
    Idle,
    Progressed,
    Failed(ParseFailure),
}

/// The worker: accepted registry, all parser checkpoints and bounded intakes.
struct Worker {
    directory: PathBuf,
    registry: Option<ResourceRegistry>,
    commands: Receiver<Command>,
    output: Arc<Mutex<Mailbox>>,
    alive: Arc<AtomicBool>,
    bindings: BTreeMap<u64, BindingState>,
    ready: VecDeque<u64>,
}

impl Worker {
    fn new(
        directory: PathBuf,
        commands: Receiver<Command>,
        output: Arc<Mutex<Mailbox>>,
        alive: Arc<AtomicBool>,
    ) -> Self {
        Self {
            directory,
            registry: None,
            commands,
            output,
            alive,
            bindings: BTreeMap::new(),
            ready: VecDeque::new(),
        }
    }

    fn run(&mut self) {
        self.bootstrap();
        loop {
            // Ready work must advance without another command: a multi-buffer
            // grammar adoption completes even when the channel stays empty.
            let progressed = match self.parse_one() {
                ParseStep::Idle => false,
                ParseStep::Progressed => true,
                ParseStep::Failed(failure) => {
                    self.push_diagnostic(SyntaxDiagnostic::Parse(failure));
                    true
                }
            };
            // Service a bounded number of already-admitted commands between
            // parse units, so a continuous producer cannot starve ready work.
            let mut handled = 0;
            while handled < COMMANDS_PER_TURN {
                match self.commands.try_recv() {
                    Ok(command) => {
                        self.handle(command);
                        handled += 1;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            // Cancellation sweep: closes whose command was refused are reclaimed
            // here, independent of any later command.
            self.bindings
                .retain(|_, binding| !binding.cancelled.load(Ordering::Acquire));
            if progressed || handled > 0 {
                continue;
            }
            match self.commands.recv_timeout(IDLE_POLL) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// The only registry construction. It runs on this worker so the foreground
    /// never builds a grammar set or scans the resource directory.
    fn bootstrap(&mut self) {
        match ResourceRegistry::bundled() {
            Ok(registry) => {
                let candidate = registry.prepare_reload(&self.directory, false);
                registry.accept(candidate);
                self.registry = Some(registry);
                self.publish_catalog(None);
            }
            Err(error) => {
                self.output
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .bootstrap = Some(format!("Bundled syntax resources are unavailable: {error}"));
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open {
                id,
                key,
                language,
                latest,
                accepted,
                cancelled,
                lease,
            } => {
                self.bindings.insert(
                    id,
                    BindingState {
                        key,
                        language,
                        latest,
                        accepted,
                        cancelled,
                        pending: None,
                        last: None,
                        checkpoint: None,
                        queued: false,
                        lease,
                    },
                );
            }
            Command::Parse {
                id,
                revision,
                source,
                source_lease,
            } => {
                let Self {
                    bindings, ready, ..
                } = self;
                let Some(binding) = bindings.get_mut(&id) else {
                    return;
                };
                if binding.cancelled.load(Ordering::Acquire)
                    || binding.latest.load(Ordering::Acquire) > revision
                {
                    return;
                }
                binding.pending = Some((revision, source, source_lease));
                queue_work(ready, binding, id);
            }
            Command::Close { id } => {
                self.bindings.remove(&id);
            }
            Command::Reload { request } => self.reload(request, true),
            Command::Import { request, source } => self.import(request, source),
        }
    }

    /// Parses at most one queued buffer snapshot, so resource actions and other
    /// buffers are not starved. A newer submission or a close stops the parse
    /// between lines through the binding fence.
    fn parse_one(&mut self) -> ParseStep {
        let Some(id) = self.ready.pop_front() else {
            return ParseStep::Idle;
        };
        let Self {
            bindings, registry, ..
        } = self;
        let Some(binding) = bindings.get_mut(&id) else {
            return ParseStep::Progressed;
        };
        binding.queued = false;
        if binding.cancelled.load(Ordering::Acquire) {
            binding.pending = None;
            return ParseStep::Progressed;
        }
        let Some((revision, source, source_lease)) = binding.pending.take() else {
            return ParseStep::Progressed;
        };
        let Some(registry) = registry.as_ref() else {
            return ParseStep::Progressed;
        };
        let resources = registry.snapshot();
        let generation = generation(&resources);
        let latest = binding.latest.clone();
        let cancelled = binding.cancelled.clone();
        let current =
            || !cancelled.load(Ordering::Acquire) && latest.load(Ordering::Acquire) == revision;
        let language = binding.language.clone();
        let key = binding.key.clone();
        let accepted = binding.accepted.clone();
        // Clone the checkpoint instead of moving it: a superseded or failed
        // parse must not discard reuse for the accepted source.
        let previous = binding
            .checkpoint
            .as_ref()
            .map(|(document, _)| Rc::clone(document));
        let retained = source.clone();
        let result = parsing::parse(source, language.clone(), resources, previous, current);
        match result {
            Ok(Some(document)) => {
                if !current() {
                    // Superseded while the last line parsed: the foreground
                    // fence, not this worker, decides what may publish.
                    return ParseStep::Progressed;
                }
                binding.checkpoint = Some((document.clone(), source_lease.clone()));
                binding.last = Some((revision, retained, source_lease.clone()));
                publish(
                    &accepted,
                    ParseUpdate::Accepted(AcceptedHighlight {
                        context: AcceptanceContext {
                            binding: id,
                            key,
                            language,
                            edit_revision: revision,
                            syntax: generation,
                        },
                        document: document.display.clone(),
                        source: source_lease,
                    }),
                );
                ParseStep::Progressed
            }
            Ok(None) => ParseStep::Progressed,
            Err(error) => {
                if !current() {
                    return ParseStep::Progressed;
                }
                binding.last = Some((revision, retained, source_lease));
                let failure = ParseFailure {
                    context: AcceptanceContext {
                        binding: id,
                        key,
                        language,
                        edit_revision: revision,
                        syntax: generation,
                    },
                    error,
                };
                publish(&accepted, ParseUpdate::Failed(failure.clone()));
                ParseStep::Failed(failure)
            }
        }
    }

    fn reload(&mut self, request: u64, force: bool) {
        let Some(registry) = self.registry.as_ref() else {
            self.reject(request, "syntax resources are unavailable");
            return;
        };
        let candidate = registry.prepare_reload(&self.directory, force);
        registry.accept(candidate);
        self.publish_catalog(Some(ResourceOutcome::Completed {
            request,
            status: registry.status(),
        }));
        self.reparse_adopted_syntax();
    }

    fn import(&mut self, request: u64, source: PathBuf) {
        if self.registry.is_none() {
            self.reject(request, "syntax resources are unavailable");
            return;
        }
        match registry::import_file(&source, &self.directory) {
            Ok(_) => self.reload(request, true),
            Err(error) => self.reject(request, error),
        }
    }

    /// A replaced syntax allocation changes scopes, so every live buffer
    /// re-parses the source it last submitted under the same edit revision. A
    /// theme-only adoption keeps the generation and queues nothing.
    fn reparse_adopted_syntax(&mut self) {
        let Some(registry) = self.registry.as_ref() else {
            return;
        };
        let snapshot = registry.snapshot();
        let generation = generation(&snapshot);
        let Self {
            bindings, ready, ..
        } = self;
        for (id, binding) in bindings.iter_mut() {
            if binding.cancelled.load(Ordering::Acquire) || binding.pending.is_some() {
                continue;
            }
            let Some((revision, source, source_lease)) = binding.last.clone() else {
                continue;
            };
            // A newer submission already supersedes the retained source.
            if revision != binding.latest.load(Ordering::Acquire) {
                continue;
            }
            let stale = {
                let slot = binding
                    .accepted
                    .0
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                slot.as_ref().is_some_and(
                    |update| matches!(update.syntax(), Some(syntax) if syntax != generation),
                )
            };
            if stale {
                binding.pending = Some((revision, source, source_lease));
                queue_work(ready, binding, *id);
            }
        }
    }

    fn publish_catalog(&self, outcome: Option<ResourceOutcome>) {
        let Some(registry) = self.registry.as_ref() else {
            return;
        };
        let snapshot = registry.snapshot();
        let catalog = CatalogSnapshot {
            generation: generation(&snapshot),
            snapshot,
            languages: registry.languages().into(),
            themes: registry.themes().into(),
            status: registry.status(),
        };
        let mut mailbox = self
            .output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        mailbox.catalog = Some(catalog);
        if let Some(outcome) = outcome {
            // Capacity was reserved at admission, so this never evicts.
            let request = outcome.request();
            mailbox.pending.remove(&request);
            mailbox.receipts.insert(request, outcome);
        }
    }

    fn reject(&self, request: u64, error: impl Into<String>) {
        let mut mailbox = self
            .output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        mailbox.pending.remove(&request);
        mailbox.receipts.insert(
            request,
            ResourceOutcome::Rejected {
                request,
                error: error.into(),
            },
        );
    }

    fn push_diagnostic(&self, diagnostic: SyntaxDiagnostic) {
        let mut mailbox = self
            .output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        mailbox.diagnostics.push_back(diagnostic);
        while mailbox.diagnostics.len() > DIAGNOSTIC_LIMIT {
            mailbox.diagnostics.pop_front();
            mailbox.dropped_diagnostics += 1;
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // The service observes this and turns unresolved receipts into `Unknown`.
        self.alive.store(false, Ordering::Release);
    }
}

fn generation(snapshot: &Snapshot) -> SyntaxGeneration {
    SyntaxGeneration {
        revision: snapshot.syntax_revision,
        allocation: Arc::as_ptr(&snapshot.syntaxes) as usize,
    }
}

fn queue_work(ready: &mut VecDeque<u64>, binding: &mut BindingState, id: u64) {
    if !binding.queued {
        binding.queued = true;
        ready.push_back(id);
    }
}

fn publish(slot: &Slot, update: ParseUpdate) {
    let (lock, ready) = &**slot;
    *lock.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(update);
    ready.notify_all();
}

fn admission_error(error: TrySendError<Command>) -> SyntaxAdmissionError {
    match error {
        TrySendError::Full(_) => {
            SyntaxAdmissionError::Backpressured("syntax command queue is full".into())
        }
        TrySendError::Disconnected(_) => {
            SyntaxAdmissionError::WorkerUnavailable("syntax worker channel disconnected".into())
        }
    }
}

fn reserve_binding(live: &AtomicUsize) -> Result<(), SyntaxAdmissionError> {
    let mut current = live.load(Ordering::Acquire);
    loop {
        if current >= LIVE_BINDINGS {
            return Err(SyntaxAdmissionError::BindingsExhausted {
                limit: LIVE_BINDINGS,
            });
        }
        match live.compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return Ok(()),
            Err(actual) => current = actual,
        }
    }
}

fn reserve_source(retained: &AtomicUsize, bytes: usize) -> Result<(), SyntaxAdmissionError> {
    let mut current = retained.load(Ordering::Acquire);
    loop {
        let next = current.saturating_add(bytes);
        if next > RETAINED_SOURCE {
            return Err(SyntaxAdmissionError::SourceBudget {
                retained: current,
                limit: RETAINED_SOURCE,
            });
        }
        match retained.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Ok(()),
            Err(actual) => current = actual,
        }
    }
}

#[cfg(test)]
mod tests;
