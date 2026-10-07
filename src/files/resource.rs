use std::sync::Arc;

use super::service::{EditableText, FileFingerprint, FileOperationError, LineEnding};
use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedBaseline {
    /// The saved buffer text, shared with the in-flight write request.
    ///
    /// The handoff wraps the one materialized buffer in an [`Arc`], so the
    /// request, the pending write, and the new baseline all point at the same
    /// allocation instead of copying the document.
    pub text: Arc<String>,
    pub fingerprint: FileFingerprint,
    pub line_ending: LineEnding,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileResourceOperation {
    Load,
    Save,
    Stat,
    Reload,
    Overwrite,
    Recreate,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileResourceState {
    Loading {
        generation: u64,
    },
    Clean,
    Dirty,
    Saving {
        generation: u64,
    },
    Conflict {
        actual: FileFingerprint,
    },
    Deleted {
        dirty: bool,
    },
    Error {
        operation: FileResourceOperation,
        error: FileOperationError,
        dirty: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileLoadRequest {
    pub workspace_id: WorkspaceId,
    pub file_id: WorkspaceFileId,
    pub generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileStatRequest {
    pub workspace_id: WorkspaceId,
    pub file_id: WorkspaceFileId,
    pub generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileSaveTarget {
    Existing { expected: FileFingerprint },
    RecreateConfirmed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileSaveRequest {
    pub workspace_id: WorkspaceId,
    pub file_id: WorkspaceFileId,
    pub generation: u64,
    /// Logical buffer text, shared with the retained editor's materialization.
    pub text: Arc<String>,
    /// Line-ending convention the write must reproduce on disk.
    pub line_ending: LineEnding,
    pub target: FileSaveTarget,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseDecision {
    Save,
    Discard,
    Cancel,
}

/// A workspace-switch approval is bound to one edit revision. An edit followed
/// by undo still invalidates the approval, even if the buffer is clean again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatchApproval {
    AutoClean(u64),
    Discard(u64),
    Saved(u64),
}

#[cfg(test)]
impl BatchApproval {
    pub fn valid(self, edit_revision: u64, state: &FileResourceState) -> bool {
        let revision = match self {
            Self::AutoClean(revision) | Self::Discard(revision) | Self::Saved(revision) => revision,
        };
        revision == edit_revision
            && !matches!(state, FileResourceState::Saving { .. })
            && match self {
                Self::AutoClean(_) | Self::Saved(_) => matches!(state, FileResourceState::Clean),
                Self::Discard(_) => true,
            }
    }
}

#[cfg(test)]
mod batch_approval_tests {
    use super::{BatchApproval, FileResourceState};

    #[test]
    fn approval_rejects_any_new_edit_revision_even_after_undo() {
        assert!(BatchApproval::Discard(7).valid(7, &FileResourceState::Dirty));
        assert!(!BatchApproval::Discard(7).valid(8, &FileResourceState::Clean));
        assert!(!BatchApproval::Saved(7).valid(8, &FileResourceState::Clean));
        assert!(!BatchApproval::AutoClean(7).valid(7, &FileResourceState::Dirty));
        assert!(!BatchApproval::Discard(7).valid(7, &FileResourceState::Saving { generation: 3 }));
    }
}

/// What a retained file close needs next. No GPUI state is required to
/// describe or validate a close decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CloseRequest {
    Ready,
    DecisionRequired,
    ConflictDecisionRequired,
    RecreateConfirmationRequired,
    Deferred,
    Cancelled,
    Blocked(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictDecision {
    Reload,
    Overwrite,
    Cancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecreateDecision {
    Recreate,
    Cancel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileResourceCommand {
    None,
    IgnoredStale,
    ReplaceText(String),
    ReplaceTextAndClose(String),
    Load(FileLoadRequest),
    Save(FileSaveRequest),
    CloseReady,
    CloseDeferred,
    CloseDecisionRequired,
    ConflictDecisionRequired,
    RecreateConfirmationRequired,
    CloseBlocked,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileResourceActionError {
    Busy,
    Dirty,
    NotLoaded,
    NotInConflict,
    NotDeleted,
}

impl std::fmt::Display for FileResourceActionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for FileResourceActionError {}

#[derive(Clone, Debug)]
struct PendingSave {
    generation: u64,
    text: Arc<String>,
    line_ending: LineEnding,
    operation: FileResourceOperation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PendingClose {
    AwaitingDecision,
    Save,
    DiscardAfterSave,
}

#[derive(Clone, Debug)]
pub struct FileResource {
    workspace_id: WorkspaceId,
    file_id: WorkspaceFileId,
    baseline: Option<SavedBaseline>,
    state: FileResourceState,
    load_generation: u64,
    save_generation: u64,
    stat_generation: u64,
    pending_load_discards_edits: bool,
    pending_save: Option<PendingSave>,
    pending_close: Option<PendingClose>,
}

impl FileResource {
    pub fn new(workspace_id: WorkspaceId, file_id: WorkspaceFileId) -> Self {
        Self {
            workspace_id,
            file_id,
            baseline: None,
            state: FileResourceState::Loading { generation: 0 },
            load_generation: 0,
            save_generation: 0,
            stat_generation: 0,
            pending_load_discards_edits: false,
            pending_save: None,
            pending_close: None,
        }
    }

    #[cfg(test)]
    pub fn file_id(&self) -> &WorkspaceFileId {
        &self.file_id
    }

    pub fn state(&self) -> &FileResourceState {
        &self.state
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.workspace_id
    }

    pub fn baseline(&self) -> Option<&SavedBaseline> {
        self.baseline.as_ref()
    }

    /// Restores a retained unsaved buffer without reading or writing its source.
    pub fn restore_draft(
        &mut self,
        baseline: Option<SavedBaseline>,
        source: &crate::persistence::DraftSourceState,
    ) {
        self.load_generation = self.load_generation.wrapping_add(1);
        self.stat_generation = self.stat_generation.wrapping_add(1);
        self.baseline = baseline;
        self.pending_load_discards_edits = false;
        self.state = match source {
            crate::persistence::DraftSourceState::Dirty
            | crate::persistence::DraftSourceState::Restored
                if self.baseline.is_some() =>
            {
                FileResourceState::Dirty
            }
            crate::persistence::DraftSourceState::Conflict { actual } => {
                FileResourceState::Conflict {
                    actual: actual.clone(),
                }
            }
            crate::persistence::DraftSourceState::Deleted => {
                FileResourceState::Deleted { dirty: true }
            }
            crate::persistence::DraftSourceState::Failed => FileResourceState::Error {
                operation: FileResourceOperation::Save,
                error: FileOperationError::WriteFailed(
                    "previous save failed; retry to save".into(),
                ),
                dirty: true,
            },
            _ => FileResourceState::Deleted { dirty: true },
        };
    }

    pub fn is_dirty(&self) -> bool {
        match self.state {
            FileResourceState::Dirty
            | FileResourceState::Saving { .. }
            | FileResourceState::Conflict { .. } => true,
            FileResourceState::Deleted { dirty } | FileResourceState::Error { dirty, .. } => dirty,
            FileResourceState::Loading { .. } => self.pending_load_discards_edits,
            FileResourceState::Clean => false,
        }
    }

    /// The text handed to the in-flight save, if a write is pending.
    ///
    /// A retained editor compares its rope against this value without copying
    /// the document, so a save completion needs no second materialization.
    pub fn pending_save_text(&self) -> Option<&str> {
        self.pending_save
            .as_ref()
            .map(|pending| pending.text.as_str())
    }

    pub fn begin_load(&mut self) -> Result<FileLoadRequest, FileResourceActionError> {
        if self.is_dirty() || self.pending_save.is_some() {
            return Err(FileResourceActionError::Dirty);
        }
        Ok(self.start_load(false))
    }

    pub fn finish_load(
        &mut self,
        generation: u64,
        result: Result<EditableText, FileOperationError>,
    ) -> FileResourceCommand {
        if generation != self.load_generation
            || !matches!(
                self.state,
                FileResourceState::Loading {
                    generation: current
                } if current == generation
            )
        {
            return FileResourceCommand::IgnoredStale;
        }
        let was_discarding = self.pending_load_discards_edits;
        self.pending_load_discards_edits = false;
        match result {
            Ok(loaded) => {
                if loaded.file_id != self.file_id {
                    self.state = FileResourceState::Error {
                        operation: FileResourceOperation::Load,
                        error: FileOperationError::Denied,
                        dirty: was_discarding,
                    };
                    return if self.pending_close.is_some() {
                        FileResourceCommand::CloseBlocked
                    } else {
                        FileResourceCommand::None
                    };
                }
                let editor_text = loaded.text.clone();
                self.baseline = Some(SavedBaseline {
                    text: Arc::new(loaded.text),
                    fingerprint: loaded.fingerprint,
                    line_ending: loaded.line_ending,
                });
                self.state = FileResourceState::Clean;
                if self.pending_close.is_some() && was_discarding {
                    self.pending_close = None;
                    FileResourceCommand::ReplaceTextAndClose(editor_text)
                } else {
                    FileResourceCommand::ReplaceText(editor_text)
                }
            }
            Err(FileOperationError::Missing) => {
                self.state = FileResourceState::Deleted {
                    dirty: was_discarding,
                };
                if self.pending_close.is_some() {
                    FileResourceCommand::RecreateConfirmationRequired
                } else {
                    FileResourceCommand::None
                }
            }
            Err(error) => {
                self.state = FileResourceState::Error {
                    operation: if was_discarding {
                        FileResourceOperation::Reload
                    } else {
                        FileResourceOperation::Load
                    },
                    error,
                    dirty: was_discarding,
                };
                if self.pending_close.is_some() {
                    FileResourceCommand::CloseBlocked
                } else {
                    FileResourceCommand::None
                }
            }
        }
    }

    #[cfg(test)]
    pub fn observe_text(&mut self, text: &str) {
        let dirty = self
            .baseline
            .as_ref()
            .is_none_or(|baseline| baseline.text.as_str() != text);
        self.observe_dirty(dirty);
    }

    /// Applies a dirty comparison the caller already computed.
    ///
    /// A retained editor compares its rope against the saved baseline without
    /// building a full-text copy, so it must not route every keystroke through
    /// [`Self::observe_text`]. The state transitions are identical; only the
    /// comparison moves to the caller.
    pub fn observe_dirty(&mut self, dirty: bool) {
        if matches!(self.state, FileResourceState::Loading { .. })
            && (dirty || self.pending_load_discards_edits)
        {
            self.load_generation = self
                .load_generation
                .checked_add(1)
                .expect("load token exhausted");
            self.pending_load_discards_edits = false;
            self.state = FileResourceState::Dirty;
            return;
        }
        match &mut self.state {
            FileResourceState::Clean | FileResourceState::Dirty => {
                self.state = if dirty {
                    FileResourceState::Dirty
                } else {
                    FileResourceState::Clean
                };
            }
            FileResourceState::Deleted { dirty: state_dirty }
            | FileResourceState::Error {
                dirty: state_dirty, ..
            } => *state_dirty = dirty,
            FileResourceState::Loading { .. }
            | FileResourceState::Saving { .. }
            | FileResourceState::Conflict { .. } => {}
        }
    }

    pub fn begin_stat(&mut self) -> Result<FileStatRequest, FileResourceActionError> {
        if self.pending_save.is_some() || matches!(self.state, FileResourceState::Saving { .. }) {
            return Err(FileResourceActionError::Busy);
        }
        self.stat_generation = self.stat_generation.wrapping_add(1);
        Ok(FileStatRequest {
            workspace_id: self.workspace_id.clone(),
            file_id: self.file_id.clone(),
            generation: self.stat_generation,
        })
    }

    pub fn finish_stat(
        &mut self,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
    ) -> FileResourceCommand {
        if generation != self.stat_generation
            || self.pending_save.is_some()
            || matches!(self.state, FileResourceState::Saving { .. })
        {
            return FileResourceCommand::IgnoredStale;
        }
        let Some(baseline) = self.baseline.as_ref() else {
            return FileResourceCommand::None;
        };
        match result {
            Ok(actual) if actual == baseline.fingerprint => FileResourceCommand::None,
            Ok(actual) if self.is_dirty() => {
                self.state = FileResourceState::Conflict { actual };
                FileResourceCommand::ConflictDecisionRequired
            }
            Ok(_) => {
                let request = self.start_load(false);
                FileResourceCommand::Load(request)
            }
            Err(FileOperationError::Missing) => {
                let dirty = self.is_dirty();
                self.state = FileResourceState::Deleted { dirty };
                FileResourceCommand::None
            }
            Err(error) => {
                let dirty = self.is_dirty();
                self.state = FileResourceState::Error {
                    operation: FileResourceOperation::Stat,
                    error,
                    dirty,
                };
                FileResourceCommand::None
            }
        }
    }

    /// Starts a save when the current state allows one.
    ///
    /// `text` runs only when a write request is actually produced, so a caller
    /// holding a large retained buffer materializes it exactly once per
    /// handoff and never for a decision that starts no write.
    pub fn begin_save(
        &mut self,
        text: impl FnOnce() -> String,
    ) -> Result<FileResourceCommand, FileResourceActionError> {
        match self.state {
            FileResourceState::Clean => return Ok(FileResourceCommand::None),
            FileResourceState::Conflict { .. } => {
                return Ok(FileResourceCommand::ConflictDecisionRequired);
            }
            FileResourceState::Deleted { .. } => {
                return Ok(FileResourceCommand::RecreateConfirmationRequired);
            }
            FileResourceState::Loading { .. } | FileResourceState::Saving { .. } => {
                return Err(FileResourceActionError::Busy);
            }
            FileResourceState::Dirty | FileResourceState::Error { dirty: true, .. } => {}
            FileResourceState::Error { dirty: false, .. } => {
                return Err(FileResourceActionError::NotLoaded);
            }
        }
        let (expected, line_ending) = {
            let baseline = self
                .baseline
                .as_ref()
                .ok_or(FileResourceActionError::NotLoaded)?;
            (baseline.fingerprint.clone(), baseline.line_ending)
        };
        Ok(FileResourceCommand::Save(self.start_save(
            text(),
            FileSaveTarget::Existing { expected },
            FileResourceOperation::Save,
            line_ending,
        )))
    }

    pub fn finish_save(
        &mut self,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
        changed_during_save: bool,
    ) -> FileResourceCommand {
        let Some(pending) = self.pending_save.take() else {
            return FileResourceCommand::IgnoredStale;
        };
        if generation != self.save_generation || generation != pending.generation {
            self.pending_save = Some(pending);
            return FileResourceCommand::IgnoredStale;
        }
        let discard_after_save = matches!(self.pending_close, Some(PendingClose::DiscardAfterSave));
        match result {
            Ok(fingerprint) => {
                // The pending Arc moves into the baseline untouched, and the
                // written convention is the one the handoff encoded with.
                self.baseline = Some(SavedBaseline {
                    text: pending.text,
                    fingerprint,
                    line_ending: pending.line_ending,
                });
                self.state = if changed_during_save {
                    FileResourceState::Dirty
                } else {
                    FileResourceState::Clean
                };
                if discard_after_save || (self.pending_close.is_some() && !changed_during_save) {
                    self.pending_close = None;
                    FileResourceCommand::CloseReady
                } else if self.pending_close.is_some() {
                    self.pending_close = None;
                    FileResourceCommand::CloseDecisionRequired
                } else {
                    FileResourceCommand::None
                }
            }
            Err(FileOperationError::Conflict(conflict)) => {
                self.state = FileResourceState::Conflict {
                    actual: conflict.actual,
                };
                if discard_after_save {
                    self.pending_close = None;
                    FileResourceCommand::CloseReady
                } else {
                    FileResourceCommand::ConflictDecisionRequired
                }
            }
            Err(FileOperationError::Missing) => {
                self.state = FileResourceState::Deleted { dirty: true };
                if discard_after_save {
                    self.pending_close = None;
                    FileResourceCommand::CloseReady
                } else {
                    FileResourceCommand::RecreateConfirmationRequired
                }
            }
            Err(error) => {
                self.state = FileResourceState::Error {
                    operation: pending.operation,
                    error,
                    dirty: true,
                };
                if discard_after_save {
                    self.pending_close = None;
                    FileResourceCommand::CloseReady
                } else if self.pending_close.is_some() {
                    FileResourceCommand::CloseBlocked
                } else {
                    FileResourceCommand::None
                }
            }
        }
    }

    pub fn request_close(&mut self) -> FileResourceCommand {
        if self.is_dirty() {
            self.pending_close = Some(PendingClose::AwaitingDecision);
            FileResourceCommand::CloseDecisionRequired
        } else {
            FileResourceCommand::CloseReady
        }
    }

    pub fn resolve_close(
        &mut self,
        decision: CloseDecision,
        text: impl FnOnce() -> String,
    ) -> Result<FileResourceCommand, FileResourceActionError> {
        match decision {
            CloseDecision::Cancel => {
                self.pending_close = None;
                Ok(FileResourceCommand::None)
            }
            CloseDecision::Discard => {
                if self.pending_save.is_some()
                    || matches!(self.state, FileResourceState::Saving { .. })
                {
                    self.pending_close = Some(PendingClose::DiscardAfterSave);
                    Ok(FileResourceCommand::CloseDeferred)
                } else {
                    self.pending_close = None;
                    Ok(FileResourceCommand::CloseReady)
                }
            }
            CloseDecision::Save => {
                if self.pending_save.is_some()
                    || matches!(self.state, FileResourceState::Saving { .. })
                {
                    self.pending_close = Some(PendingClose::Save);
                    return Ok(FileResourceCommand::CloseDeferred);
                }
                if !self.is_dirty() {
                    self.pending_close = None;
                    return Ok(FileResourceCommand::CloseReady);
                }
                self.pending_close = Some(PendingClose::Save);
                self.begin_save(text)
            }
        }
    }

    pub fn resolve_conflict(
        &mut self,
        decision: ConflictDecision,
        text: impl FnOnce() -> String,
    ) -> Result<FileResourceCommand, FileResourceActionError> {
        if self.pending_save.is_some() || matches!(self.state, FileResourceState::Saving { .. }) {
            return Err(FileResourceActionError::Busy);
        }
        let actual = match &self.state {
            FileResourceState::Conflict { actual } => actual.clone(),
            _ => return Err(FileResourceActionError::NotInConflict),
        };
        match decision {
            ConflictDecision::Cancel => {
                self.pending_close = None;
                Ok(FileResourceCommand::None)
            }
            ConflictDecision::Reload => {
                let request = self.start_load(true);
                Ok(FileResourceCommand::Load(request))
            }
            ConflictDecision::Overwrite => {
                let line_ending = self.save_line_ending();
                Ok(FileResourceCommand::Save(self.start_save(
                    text(),
                    FileSaveTarget::Existing { expected: actual },
                    FileResourceOperation::Overwrite,
                    line_ending,
                )))
            }
        }
    }

    pub fn resolve_deleted(
        &mut self,
        decision: RecreateDecision,
        text: impl FnOnce() -> String,
    ) -> Result<FileResourceCommand, FileResourceActionError> {
        if self.pending_save.is_some() || matches!(self.state, FileResourceState::Saving { .. }) {
            return Err(FileResourceActionError::Busy);
        }
        if !matches!(self.state, FileResourceState::Deleted { .. }) {
            return Err(FileResourceActionError::NotDeleted);
        }
        match decision {
            RecreateDecision::Cancel => {
                self.pending_close = None;
                Ok(FileResourceCommand::None)
            }
            RecreateDecision::Recreate => {
                let line_ending = self.save_line_ending();
                Ok(FileResourceCommand::Save(self.start_save(
                    text(),
                    FileSaveTarget::RecreateConfirmed,
                    FileResourceOperation::Recreate,
                    line_ending,
                )))
            }
        }
    }

    fn start_load(&mut self, discards_edits: bool) -> FileLoadRequest {
        self.load_generation = self.load_generation.wrapping_add(1);
        self.stat_generation = self.stat_generation.wrapping_add(1);
        self.pending_load_discards_edits = discards_edits;
        self.state = FileResourceState::Loading {
            generation: self.load_generation,
        };
        FileLoadRequest {
            workspace_id: self.workspace_id.clone(),
            file_id: self.file_id.clone(),
            generation: self.load_generation,
        }
    }

    fn start_save(
        &mut self,
        text: String,
        target: FileSaveTarget,
        operation: FileResourceOperation,
        line_ending: LineEnding,
    ) -> FileSaveRequest {
        self.save_generation = self.save_generation.wrapping_add(1);
        self.stat_generation = self.stat_generation.wrapping_add(1);
        // One materialized buffer, wrapped once. The request and the pending
        // write share the allocation, so the handoff copies no bytes.
        let text = Arc::new(text);
        let request = FileSaveRequest {
            workspace_id: self.workspace_id.clone(),
            file_id: self.file_id.clone(),
            generation: self.save_generation,
            text: text.clone(),
            line_ending,
            target,
        };
        self.pending_save = Some(PendingSave {
            generation: request.generation,
            text,
            line_ending,
            operation,
        });
        self.state = FileResourceState::Saving {
            generation: request.generation,
        };
        request
    }

    /// The convention the next write must reproduce on disk.
    ///
    /// Every caller rejects a resource that never loaded, so a started write
    /// always has a baseline; `None` is the fallback for the defensive path.
    fn save_line_ending(&self) -> LineEnding {
        self.baseline
            .as_ref()
            .map_or(LineEnding::None, |baseline| baseline.line_ending)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{
        CloseDecision, ConflictDecision, FileResource, FileResourceActionError,
        FileResourceCommand, FileResourceOperation, FileResourceState, FileSaveTarget,
        RecreateDecision,
    };
    use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
    use crate::files::service::{EditableText, FileFingerprint, FileOperationError, LineEnding};

    fn fingerprint(size: u64, modified_nanos: u128) -> FileFingerprint {
        FileFingerprint {
            size,
            modified_nanos: Some(modified_nanos),
            identity: None,
            content_digest: [0; 32],
        }
    }

    fn resource() -> FileResource {
        let workspace_id = WorkspaceId::new();
        FileResource::new(workspace_id, WorkspaceFileId::new("src/main.rs").unwrap())
    }

    fn loaded(text: &str, fingerprint: FileFingerprint) -> EditableText {
        loaded_with(text, fingerprint, LineEnding::Lf)
    }

    fn loaded_with(
        text: &str,
        fingerprint: FileFingerprint,
        line_ending: LineEnding,
    ) -> EditableText {
        EditableText {
            file_id: WorkspaceFileId::new("src/main.rs").unwrap(),
            text: text.to_owned(),
            fingerprint,
            line_ending,
            logical_lines: 1,
        }
    }

    fn load(resource: &mut FileResource, text: &str, fingerprint: FileFingerprint) {
        load_with(resource, text, fingerprint, LineEnding::Lf);
    }

    fn load_with(
        resource: &mut FileResource,
        text: &str,
        fingerprint: FileFingerprint,
        line_ending: LineEnding,
    ) {
        let request = resource.begin_load().unwrap();
        assert!(matches!(
            resource.finish_load(
                request.generation,
                Ok(loaded_with(text, fingerprint, line_ending))
            ),
            FileResourceCommand::ReplaceText(_)
        ));
    }

    /// A one-shot buffer provider for a call that may start a write.
    fn text(value: &str) -> impl FnOnce() -> String + '_ {
        move || value.to_owned()
    }

    /// Completes a save with the removed `current_text` parameter's meaning:
    /// compare the caller's text against the in-flight save text.
    fn finish(
        resource: &mut FileResource,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
        current_text: &str,
    ) -> FileResourceCommand {
        let changed = resource
            .pending_save_text()
            .is_some_and(|pending| pending != current_text);
        resource.finish_save(generation, result, changed)
    }

    #[test]
    fn dirty_save_and_close_wait_for_matching_success() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("changed");
        assert_eq!(resource.state(), &FileResourceState::Dirty);
        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        let FileResourceCommand::Save(request) = resource
            .resolve_close(CloseDecision::Save, text("changed"))
            .unwrap()
        else {
            panic!("save decision should create a save request");
        };
        assert!(matches!(request.target, FileSaveTarget::Existing { .. }));
        assert_eq!(
            finish(
                &mut resource,
                request.generation - 1,
                Ok(fingerprint(7, 2)),
                "changed"
            ),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(
            finish(
                &mut resource,
                request.generation,
                Ok(fingerprint(7, 2)),
                "changed"
            ),
            FileResourceCommand::CloseReady
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);
    }

    #[test]
    fn edits_during_save_remain_dirty_and_prevent_close() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("first edit");
        resource.request_close();
        let FileResourceCommand::Save(request) = resource
            .resolve_close(CloseDecision::Save, text("first edit"))
            .unwrap()
        else {
            panic!("expected save request");
        };
        resource.observe_text("second edit");
        assert_eq!(
            finish(
                &mut resource,
                request.generation,
                Ok(fingerprint(10, 2)),
                "second edit"
            ),
            FileResourceCommand::CloseDecisionRequired
        );
        assert_eq!(resource.state(), &FileResourceState::Dirty);
    }

    #[test]
    fn interleaved_stat_cannot_replace_pending_save_or_its_baseline() {
        let mut resource = resource();
        let original = fingerprint(8, 1);
        load(&mut resource, "original", original.clone());
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        let FileResourceCommand::Save(save) = resource.begin_save(text("local")).unwrap() else {
            panic!("one save request expected");
        };
        assert_eq!(save.target, FileSaveTarget::Existing { expected: original });
        assert_eq!(resource.begin_stat(), Err(FileResourceActionError::Busy));
        assert_eq!(
            resource.finish_stat(stat.generation, Ok(fingerprint(8, 2))),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(
            resource.resolve_conflict(ConflictDecision::Overwrite, text("local")),
            Err(FileResourceActionError::Busy)
        );
        assert_eq!(
            resource.state(),
            &FileResourceState::Saving {
                generation: save.generation
            }
        );
        let written = fingerprint(5, 3);
        assert_eq!(
            finish(&mut resource, save.generation, Ok(written.clone()), "local"),
            FileResourceCommand::None
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);
        assert_eq!(resource.baseline().unwrap().fingerprint, written);
        assert_eq!(resource.baseline().unwrap().text.as_str(), "local");
        let next_stat = resource.begin_stat().unwrap();
        assert_eq!(
            resource.finish_stat(next_stat.generation, Ok(written)),
            FileResourceCommand::None
        );
    }

    #[test]
    fn external_change_requires_reload_or_second_checked_overwrite() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        assert_eq!(
            resource.finish_stat(stat.generation, Ok(fingerprint(9, 2))),
            FileResourceCommand::ConflictDecisionRequired
        );
        let FileResourceCommand::Save(request) = resource
            .resolve_conflict(ConflictDecision::Overwrite, text("local"))
            .unwrap()
        else {
            panic!("overwrite should create a save request");
        };
        assert_eq!(
            request.target,
            FileSaveTarget::Existing {
                expected: fingerprint(9, 2)
            }
        );

        finish(
            &mut resource,
            request.generation,
            Err(FileOperationError::conflict(
                fingerprint(9, 2),
                fingerprint(10, 3),
            )),
            "local",
        );
        assert_eq!(
            resource.state(),
            &FileResourceState::Conflict {
                actual: fingerprint(10, 3)
            }
        );
        let FileResourceCommand::Load(reload) = resource
            .resolve_conflict(ConflictDecision::Reload, text("local"))
            .unwrap()
        else {
            panic!("reload should create a load request");
        };
        assert_eq!(
            resource.finish_load(reload.generation, Ok(loaded("external", fingerprint(8, 4)))),
            FileResourceCommand::ReplaceText("external".to_owned())
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);
    }

    #[test]
    fn deletion_requires_confirmed_recreation_and_preserves_buffer() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        resource.finish_stat(stat.generation, Err(FileOperationError::Missing));
        assert_eq!(
            resource.state(),
            &FileResourceState::Deleted { dirty: true }
        );
        assert_eq!(
            resource.begin_save(text("local")).unwrap(),
            FileResourceCommand::RecreateConfirmationRequired
        );
        let FileResourceCommand::Save(request) = resource
            .resolve_deleted(RecreateDecision::Recreate, text("local"))
            .unwrap()
        else {
            panic!("recreate confirmation should create a save request");
        };
        assert_eq!(request.target, FileSaveTarget::RecreateConfirmed);
        assert_eq!(
            finish(
                &mut resource,
                request.generation,
                Ok(fingerprint(5, 2)),
                "local"
            ),
            FileResourceCommand::None
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);
    }

    #[test]
    fn discard_and_cancel_are_explicit_close_transitions() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("changed");
        resource.request_close();
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Cancel, text("changed"))
                .unwrap(),
            FileResourceCommand::None
        );
        assert_eq!(resource.state(), &FileResourceState::Dirty);
        resource.request_close();
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Discard, text("changed"))
                .unwrap(),
            FileResourceCommand::CloseReady
        );
    }

    #[test]
    fn discard_during_save_defers_close_until_matching_success() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("changed");
        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        let FileResourceCommand::Save(save) = resource
            .resolve_close(CloseDecision::Save, text("changed"))
            .unwrap()
        else {
            panic!("save request")
        };

        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Save, text("changed"))
                .unwrap(),
            FileResourceCommand::CloseDeferred
        );
        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Discard, text("changed"))
                .unwrap(),
            FileResourceCommand::CloseDeferred
        );
        assert_eq!(
            finish(
                &mut resource,
                save.generation - 1,
                Ok(fingerprint(7, 2)),
                "changed"
            ),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(
            resource.state(),
            &FileResourceState::Saving {
                generation: save.generation
            }
        );
        let written = fingerprint(7, 3);
        assert_eq!(
            finish(
                &mut resource,
                save.generation,
                Ok(written.clone()),
                "changed"
            ),
            FileResourceCommand::CloseReady
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);
        assert_eq!(resource.baseline().unwrap().fingerprint, written);
    }

    #[test]
    fn deferred_discard_processes_conflict_before_close() {
        let mut resource = resource();
        let original = fingerprint(8, 1);
        load(&mut resource, "original", original.clone());
        resource.observe_text("changed");
        let FileResourceCommand::Save(save) = resource.begin_save(text("changed")).unwrap() else {
            panic!("save request")
        };
        resource.request_close();
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Discard, text("changed"))
                .unwrap(),
            FileResourceCommand::CloseDeferred
        );

        let actual = fingerprint(9, 2);
        assert_eq!(
            finish(
                &mut resource,
                save.generation,
                Err(FileOperationError::conflict(
                    original.clone(),
                    actual.clone(),
                )),
                "changed",
            ),
            FileResourceCommand::CloseReady
        );
        assert_eq!(resource.state(), &FileResourceState::Conflict { actual });
        assert_eq!(resource.baseline().unwrap().fingerprint, original);
    }

    #[test]
    fn deferred_discard_processes_write_failure_before_close() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("changed");
        let FileResourceCommand::Save(save) = resource.begin_save(text("changed")).unwrap() else {
            panic!("save request")
        };
        resource.request_close();
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Discard, text("changed"))
                .unwrap(),
            FileResourceCommand::CloseDeferred
        );

        let error = FileOperationError::WriteFailed("disk full".into());
        assert_eq!(
            finish(
                &mut resource,
                save.generation,
                Err(error.clone()),
                "changed"
            ),
            FileResourceCommand::CloseReady
        );
        assert_eq!(
            resource.state(),
            &FileResourceState::Error {
                operation: FileResourceOperation::Save,
                error,
                dirty: true,
            }
        );
    }

    #[test]
    fn stale_load_and_stat_generations_are_ignored() {
        let mut resource = resource();
        let first = resource.begin_load().unwrap();
        let second = resource.begin_load().unwrap();
        assert_eq!(
            resource.finish_load(first.generation, Ok(loaded("old", fingerprint(3, 1)))),
            FileResourceCommand::IgnoredStale
        );
        resource.finish_load(second.generation, Ok(loaded("new", fingerprint(3, 2))));
        let first_stat = resource.begin_stat().unwrap();
        let second_stat = resource.begin_stat().unwrap();
        assert_eq!(
            resource.finish_stat(first_stat.generation, Err(FileOperationError::Missing)),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(
            resource.finish_stat(second_stat.generation, Ok(fingerprint(3, 2))),
            FileResourceCommand::None
        );
    }

    #[test]
    fn dirty_load_is_rejected_and_pending_reload_yields_to_an_edit() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        assert!(resource.begin_load().is_err());
        resource.observe_text("original");
        let pending = resource.begin_load().unwrap();
        resource.observe_text("edited while loading");
        assert_eq!(resource.state(), &FileResourceState::Dirty);
        assert_eq!(
            resource.finish_load(
                pending.generation,
                Ok(loaded("external", fingerprint(8, 2)))
            ),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(resource.baseline().unwrap().text.as_str(), "original");
    }

    #[test]
    fn an_edit_during_confirmed_reload_invalidates_it_even_at_baseline_text() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        resource.finish_stat(stat.generation, Ok(fingerprint(8, 2)));
        let FileResourceCommand::Load(reload) = resource
            .resolve_conflict(ConflictDecision::Reload, text("local"))
            .unwrap()
        else {
            panic!("reload request")
        };
        resource.observe_text("original");
        assert_eq!(
            resource.finish_load(reload.generation, Ok(loaded("external", fingerprint(8, 3)))),
            FileResourceCommand::IgnoredStale
        );
        assert_eq!(resource.state(), &FileResourceState::Dirty);
        assert_eq!(resource.baseline().unwrap().text.as_str(), "original");
    }

    #[test]
    fn retargeted_load_keeps_the_registry_identity() {
        let mut resource = resource();
        let pending = resource.begin_load().unwrap();
        let mut different = loaded("external", fingerprint(8, 1));
        different.file_id = WorkspaceFileId::new("other.txt").unwrap();
        assert_eq!(
            resource.finish_load(pending.generation, Ok(different)),
            FileResourceCommand::None
        );
        assert_eq!(
            resource.file_id(),
            &WorkspaceFileId::new("src/main.rs").unwrap()
        );
        assert!(resource.baseline().is_none());
        assert!(matches!(
            resource.state(),
            FileResourceState::Error {
                error: FileOperationError::Denied,
                ..
            }
        ));
    }

    #[test]
    fn cancelling_conflict_and_recreate_clears_pending_close() {
        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        resource.request_close();
        let FileResourceCommand::Save(save) = resource
            .resolve_close(CloseDecision::Save, text("local"))
            .unwrap()
        else {
            panic!("save request")
        };
        finish(
            &mut resource,
            save.generation,
            Err(FileOperationError::conflict(
                fingerprint(8, 1),
                fingerprint(9, 2),
            )),
            "local",
        );
        resource
            .resolve_conflict(ConflictDecision::Cancel, text("local"))
            .unwrap();
        let FileResourceCommand::Save(save) = resource
            .resolve_conflict(ConflictDecision::Overwrite, text("local"))
            .unwrap()
        else {
            panic!("overwrite request")
        };
        assert_eq!(
            finish(
                &mut resource,
                save.generation,
                Ok(fingerprint(5, 3)),
                "local"
            ),
            FileResourceCommand::None
        );

        resource.observe_text("another edit");
        resource.request_close();
        let FileResourceCommand::Save(save) = resource
            .resolve_close(CloseDecision::Save, text("another edit"))
            .unwrap()
        else {
            panic!("save request")
        };
        finish(
            &mut resource,
            save.generation,
            Err(FileOperationError::Missing),
            "another edit",
        );
        resource
            .resolve_deleted(RecreateDecision::Cancel, text("another edit"))
            .unwrap();
        let FileResourceCommand::Save(save) = resource
            .resolve_deleted(RecreateDecision::Recreate, text("another edit"))
            .unwrap()
        else {
            panic!("recreate request")
        };
        assert_eq!(
            finish(
                &mut resource,
                save.generation,
                Ok(fingerprint(12, 4)),
                "another edit"
            ),
            FileResourceCommand::None
        );
    }

    #[test]
    fn save_handoff_materializes_the_buffer_only_once() {
        use std::cell::Cell;

        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));

        let clean_calls = Cell::new(0);
        assert_eq!(
            resource.begin_save(|| {
                clean_calls.set(clean_calls.get() + 1);
                String::new()
            }),
            Ok(FileResourceCommand::None)
        );
        assert_eq!(clean_calls.get(), 0, "a clean buffer starts no write");

        resource.observe_text("changed");
        let calls = Cell::new(0);
        let command = resource
            .begin_save(|| {
                calls.set(calls.get() + 1);
                "changed".to_owned()
            })
            .unwrap();
        assert_eq!(calls.get(), 1, "a write handoff copies the buffer once");
        let FileResourceCommand::Save(request) = command else {
            panic!("a dirty buffer should produce a save request");
        };
        assert_eq!(request.text.as_str(), "changed");
        assert_eq!(resource.pending_save_text(), Some("changed"));

        let busy_calls = Cell::new(0);
        assert_eq!(
            resource.begin_save(|| {
                busy_calls.set(busy_calls.get() + 1);
                String::new()
            }),
            Err(FileResourceActionError::Busy)
        );
        assert_eq!(busy_calls.get(), 0, "a busy buffer starts no second write");

        assert_eq!(
            resource.finish_save(request.generation, Ok(fingerprint(7, 2)), false),
            FileResourceCommand::None
        );
        assert_eq!(resource.pending_save_text(), None);
        assert_eq!(resource.state(), &FileResourceState::Clean);
        // One materialized buffer, shared: the request and the replacement
        // baseline point at the same allocation, so nothing is copied twice.
        assert!(
            Arc::ptr_eq(&request.text, &resource.baseline().unwrap().text),
            "the save handoff must share one buffer allocation"
        );
    }

    #[test]
    fn save_handoff_carries_the_baseline_line_ending() {
        let mut resource = resource();
        load_with(
            &mut resource,
            "a\r\nb\r\n",
            fingerprint(9, 1),
            LineEnding::CrLf,
        );
        resource.observe_text("a\r\nb\r\nc");
        let FileResourceCommand::Save(request) = resource
            .begin_save(text("a\r\nb\r\nc"))
            .expect("a dirty CRLF buffer should produce a save request")
        else {
            panic!("a dirty CRLF buffer should produce a save request");
        };
        assert_eq!(request.line_ending, LineEnding::CrLf);
        assert_eq!(
            resource.finish_save(request.generation, Ok(fingerprint(10, 2)), false),
            FileResourceCommand::None
        );

        // The written convention becomes the next baseline, and the baseline
        // keeps the logical buffer instead of a fresh read of disk.
        let baseline = resource.baseline().unwrap();
        assert_eq!(baseline.line_ending, LineEnding::CrLf);
        assert_eq!(baseline.text.as_str(), "a\r\nb\r\nc");
        assert!(Arc::ptr_eq(&request.text, &baseline.text));

        // A later save reuses the stored convention rather than re-detecting it.
        resource.observe_text("a\r\nb\r\nc\r\nd");
        let FileResourceCommand::Save(second) =
            resource.begin_save(text("a\r\nb\r\nc\r\nd")).unwrap()
        else {
            panic!("the second save should produce a request");
        };
        assert_eq!(second.line_ending, LineEnding::CrLf);
    }

    #[test]
    fn overwrite_and_recreate_reuse_the_stored_line_ending() {
        let mut resource = resource();
        load_with(
            &mut resource,
            "original\r\n",
            fingerprint(10, 1),
            LineEnding::CrLf,
        );
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        assert_eq!(
            resource.finish_stat(stat.generation, Ok(fingerprint(11, 2))),
            FileResourceCommand::ConflictDecisionRequired
        );
        let FileResourceCommand::Save(overwrite) = resource
            .resolve_conflict(ConflictDecision::Overwrite, text("local"))
            .unwrap()
        else {
            panic!("overwrite should produce a save request");
        };
        assert_eq!(overwrite.line_ending, LineEnding::CrLf);
        let _ = resource.finish_save(
            overwrite.generation,
            Err(FileOperationError::Missing),
            false,
        );

        let FileResourceCommand::Save(recreate) = resource
            .resolve_deleted(RecreateDecision::Recreate, text("local"))
            .unwrap()
        else {
            panic!("recreate should produce a save request");
        };
        assert_eq!(recreate.line_ending, LineEnding::CrLf);
    }

    #[test]
    fn overwrite_and_recreate_handoffs_materialize_once_and_cancels_do_not() {
        use std::cell::Cell;

        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));
        resource.observe_text("local");
        let stat = resource.begin_stat().unwrap();
        assert_eq!(
            resource.finish_stat(stat.generation, Ok(fingerprint(9, 2))),
            FileResourceCommand::ConflictDecisionRequired
        );

        let cancel_calls = Cell::new(0);
        resource
            .resolve_conflict(ConflictDecision::Cancel, || {
                cancel_calls.set(cancel_calls.get() + 1);
                String::new()
            })
            .unwrap();
        assert_eq!(
            cancel_calls.get(),
            0,
            "cancelling a conflict starts no write"
        );

        let overwrite_calls = Cell::new(0);
        let command = resource
            .resolve_conflict(ConflictDecision::Overwrite, || {
                overwrite_calls.set(overwrite_calls.get() + 1);
                "local".to_owned()
            })
            .unwrap();
        assert_eq!(overwrite_calls.get(), 1);
        let FileResourceCommand::Save(save) = command else {
            panic!("overwrite should produce a save request");
        };
        assert_eq!(
            resource.finish_save(save.generation, Ok(fingerprint(5, 3)), false),
            FileResourceCommand::None
        );
        assert_eq!(resource.state(), &FileResourceState::Clean);

        resource.observe_text("after recreate");
        let stat = resource.begin_stat().unwrap();
        resource.finish_stat(stat.generation, Err(FileOperationError::Missing));
        assert_eq!(
            resource.state(),
            &FileResourceState::Deleted { dirty: true }
        );

        let recreate_cancel_calls = Cell::new(0);
        resource
            .resolve_deleted(RecreateDecision::Cancel, || {
                recreate_cancel_calls.set(recreate_cancel_calls.get() + 1);
                String::new()
            })
            .unwrap();
        assert_eq!(recreate_cancel_calls.get(), 0);

        let recreate_calls = Cell::new(0);
        let command = resource
            .resolve_deleted(RecreateDecision::Recreate, || {
                recreate_calls.set(recreate_calls.get() + 1);
                "after recreate".to_owned()
            })
            .unwrap();
        assert_eq!(recreate_calls.get(), 1);
        assert!(matches!(command, FileResourceCommand::Save(_)));
    }

    #[test]
    fn close_decisions_never_materialize_the_buffer() {
        use std::cell::Cell;

        let mut resource = resource();
        load(&mut resource, "original", fingerprint(8, 1));

        let clean_calls = Cell::new(0);
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Save, || {
                    clean_calls.set(clean_calls.get() + 1);
                    String::new()
                })
                .unwrap(),
            FileResourceCommand::CloseReady
        );
        assert_eq!(
            clean_calls.get(),
            0,
            "a clean buffer closes without a write"
        );

        resource.observe_text("changed");
        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        let cancel_calls = Cell::new(0);
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Cancel, || {
                    cancel_calls.set(cancel_calls.get() + 1);
                    String::new()
                })
                .unwrap(),
            FileResourceCommand::None
        );
        assert_eq!(cancel_calls.get(), 0);
        assert_eq!(resource.state(), &FileResourceState::Dirty);

        assert_eq!(
            resource.request_close(),
            FileResourceCommand::CloseDecisionRequired
        );
        let discard_calls = Cell::new(0);
        assert_eq!(
            resource
                .resolve_close(CloseDecision::Discard, || {
                    discard_calls.set(discard_calls.get() + 1);
                    String::new()
                })
                .unwrap(),
            FileResourceCommand::CloseReady
        );
        assert_eq!(discard_calls.get(), 0);
    }
}
