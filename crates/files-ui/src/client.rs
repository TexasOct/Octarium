//! Desktop adaptation of the existing file resource, executor and draft store.
//!
//! All synchronous methods are memory-only. Jobs run on a background executor.
//! Implementations retain canonical operation tokens until adoption; dropping a
//! job is never an acknowledgement of successful IO or durable draft removal.
use minipi_domain::workspace::{WorkspaceFileId, WorkspaceId};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Nonserialized factory capability. Clone only for that factory's store,
/// policies and outstanding tickets; unrelated factories construct distinct scopes.
#[derive(Clone)]
pub struct DraftDeliveryScope(Arc<AtomicU64>);
impl Default for DraftDeliveryScope {
    fn default() -> Self {
        Self::new()
    }
}
impl DraftDeliveryScope {
    pub fn new() -> Self {
        Self(Arc::new(AtomicU64::new(1)))
    }
    pub fn same_scope(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn allocate(&self) -> Result<u64, String> {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| "Draft delivery identity exhausted".into())
    }
}

/// An admitted original operation. Completion is queued into its adapter owner
/// and wakes the retained UI owner, including when its panel is inactive.
pub trait FileJob: Send {
    fn run(self: Box<Self>);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileIntent {
    Load,
    Stat,
    Save,
    RequestClose,
    CloseSave,
    CloseDiscard,
    CloseCancel,
    ConflictReload,
    ConflictOverwrite,
    ConflictCancel,
    Recreate,
    RecreateCancel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CloseState {
    Ready,
    DecisionRequired,
    ConflictDecisionRequired,
    RecreateConfirmationRequired,
    Deferred,
    Cancelled,
    Blocked(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EditorStatus {
    Loading,
    Clean,
    Dirty,
    Saving,
    Conflict,
    Deleted { dirty: bool },
    Unsupported { detail: String },
    Failed { detail: String, dirty: bool },
}

impl EditorStatus {
    pub fn is_dirty(&self) -> bool {
        matches!(
            self,
            Self::Dirty
                | Self::Saving
                | Self::Conflict
                | Self::Deleted { dirty: true }
                | Self::Failed { dirty: true, .. }
        )
    }

    /// Whether the retained editor can display and edit a buffer.
    pub fn is_editable(&self) -> bool {
        matches!(
            self,
            Self::Clean
                | Self::Dirty
                | Self::Saving
                | Self::Conflict
                | Self::Deleted { .. }
                | Self::Failed { .. }
        )
    }

    /// Whether the resource needs an explicit user decision before it can
    /// save or close.
    pub fn needs_decision(&self) -> bool {
        matches!(self, Self::Conflict | Self::Deleted { .. })
    }
}

/// Presentation only; no persisted draft schema or mutable policy copy.
pub struct EditorRead {
    pub status: EditorStatus,
    pub dirty: bool,
    pub draft_revision: Option<u64>,
    pub baseline: Option<Arc<String>>,
    pub pending_save: Option<Arc<String>>,
}

pub enum EditorEffect {
    Changed,
    ReplaceText(String),
    /// UI must install the admitted replacement before routing close ready.
    ReplaceTextAndClose(String),
    Close(CloseState),
    Error(String),
}

/// Canonical policy stays in Desktop's existing Backend FileResource instance.
pub trait FilePolicy: Send {
    fn read(&self) -> EditorRead;
    fn set_wake(&mut self, wake: Wake);
    fn observe_dirty(&mut self, dirty: bool, edit_revision: u64);
    fn command(
        &mut self,
        intent: FileIntent,
        materialize: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String>;
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>>;
    /// Adopt at most ONE original outcome. The caller recomputes rope equality
    /// before every call; effects from an earlier call may replace that rope.
    /// Adapter checks workspace/file/generation/incarnation before adoption.
    fn poll_one(&mut self, changed_since_pending_save: bool) -> Option<Vec<EditorEffect>>;
    fn capture(
        &self,
        edit_revision: u64,
        materialize: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String>;
    /// Memory-only acknowledgment after actual persistence. Adapter verifies
    /// scope/file/revision against its capture before adopting draft ownership.
    fn acknowledge_capture(
        &mut self,
        receipt: &DraftPersisted,
        current_edit_revision: u64,
    ) -> Result<(), String> {
        let _ = (receipt, current_edit_revision);
        Err("Draft capture acknowledgment adapter is unavailable".into())
    }
    /// Memory-only claim of the original queued draft against this exact policy
    /// incarnation. Implementations reject dirty/draft-owned/foreign targets.
    /// Default refuses restoration for adapters predating this additive port.
    fn restore(
        &mut self,
        ticket: Box<dyn DraftRestoreTicket>,
        incarnation: u64,
    ) -> Result<RestoredText, String> {
        let _ = (ticket, incarnation);
        Err("Draft restoration adapter is unavailable".into())
    }
}

/// Resolution job contains the original open request. No editor is created
/// until its result passes the caller's request/cutoff check and canonical
/// deduplication. An alias to an existing resource must reuse that resource.
pub trait ResolveFileJob: Send + 'static {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String>;
    /// Native default executes the original operation on the caller's existing
    /// background executor. Async transports may supply a nonblocking reply.
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<WorkspaceFileId, String>> + Send + 'static>,
    > {
        Box::pin(async move { self.run() })
    }
}

pub trait FilePolicyFactory: Send + Sync {
    fn resolve(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String>;
    /// Memory-only binding, called once after canonical deduplication.
    fn bind(
        &self,
        workspace: &WorkspaceId,
        canonical: &WorkspaceFileId,
    ) -> Result<Box<dyn FilePolicy>, String>;
}

/// Owns the original FileDraft internally, including exact persisted fields.
/// Capture must refuse Saving and must not materialize clean unowned drafts.
/// No Any/downcast or synthetic serialized representation crosses this port.
pub trait DraftCapture: Send {
    fn workspace(&self) -> &WorkspaceId;
    fn file(&self) -> &WorkspaceFileId;
    fn edit_revision(&self) -> u64;
    /// Background-only: returns the actual store acknowledgement or error.
    fn persist(self: Box<Self>) -> Result<DraftPersisted, String>;
}

pub struct DraftPersisted {
    pub workspace: WorkspaceId,
    pub file: WorkspaceFileId,
    pub edit_revision: u64,
}

/// Existing durable Discard boundary, through remove_through_revision.
/// UI fences its result with original entity/incarnation + retirement identity
/// + edit revision; errors retain the buffer and reopen its close decision.
pub trait DraftRetirement: Send {
    fn run(self: Box<Self>) -> Result<(), String>;
}

pub trait FileDraftStore: Send + Sync {
    fn retire(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
        through_revision: u64,
    ) -> Result<Box<dyn DraftRetirement>, String>;
}

/// A lease into the injected Desktop factory's delivery registry. Drop releases
/// the ORIGINAL FileDraft when not claimed. Identity is allocated independently
/// of draft revision and never reused within that factory's lifetime. The same
/// registry MUST be supplied to factory, store and policy adapters. No globals.
pub trait DraftRestoreTicket: Send {
    /// Adapter compares this capability BEFORE looking up the local delivery id.
    fn origin(&self) -> &DraftDeliveryScope;
    fn delivery_id(&self) -> u64;
    fn workspace(&self) -> &WorkspaceId;
    fn file(&self) -> &WorkspaceFileId;
    fn revision(&self) -> u64;
}

pub struct RestoredText {
    pub text: String,
    pub edit_revision: u64,
    pub draft_revision: u64,
}

/// Owns all queued leases; dropping a skipped/stale load releases every item.
pub struct WorkspaceDrafts {
    pub workspace: WorkspaceId,
    pub drafts: Vec<Box<dyn DraftRestoreTicket>>,
    pub warnings: Vec<String>,
}

pub trait WorkspaceDraftLoad: Send {
    /// Background-only original DraftStore::load_workspace and validation.
    fn run(self: Box<Self>) -> Result<WorkspaceDrafts, String>;
}

pub trait WorkspaceDraftSource: Send + Sync {
    fn load_workspace(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Box<dyn WorkspaceDraftLoad>, String>;
}

#[cfg(test)]
mod status_tests;

#[cfg(test)]
mod tests {
    use super::DraftDeliveryScope;
    use std::sync::atomic::Ordering;
    #[test]
    fn delivery_origin_distinguishes_equal_local_ids_and_exhaustion_never_reuses() {
        let a = DraftDeliveryScope::new();
        let b = DraftDeliveryScope::new();
        assert_eq!(a.allocate().unwrap(), b.allocate().unwrap());
        assert!(!a.same_scope(&b));
        assert!(a.same_scope(&a.clone()));
        assert_eq!(a.allocate().unwrap(), 2);
        a.0.store(u64::MAX, Ordering::Relaxed);
        assert!(a.allocate().is_err());
        assert!(a.allocate().is_err());
        assert_eq!(a.0.load(Ordering::Relaxed), u64::MAX);
    }
}
