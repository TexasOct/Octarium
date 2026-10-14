//! Retained editor state for one open workspace file.
//!
//! One [`FileEditorResource`] exists per `WorkspaceFileId` for as long as the
//! file is open. It owns the Phase A [`FileResource`] state machine, the
//! retained editor entity, its change subscription, and the tasks that carry
//! background filesystem work.
//!
//! ## Why the editor is created lazily
//!
//! The first accepted load must seed the editor through
//! [`EditorState::default_value`], which is a builder rather than a mutator.
//! The editor entity therefore cannot exist before that first load completes,
//! so the resource holds `Option<Entity<EditorState>>`. The invariant is that
//! the editor is created exactly once and never replaced: later accepted clean
//! reloads use [`EditorState::set_value`], and activating, focusing, or moving
//! the resource never rebuilds it.
//!
//! ## Why changes do not materialize text
//!
//! The editor emits [`InputEvent::Change`] with no payload. Comparing the
//! whole document as a `String` on every keystroke would copy up to a mebibyte
//! per key press, so the subscription compares the editor's rope against the
//! saved baseline in place and feeds only a dirty flag to
//! [`FileResource::observe_dirty`]. The buffer is materialized once, and only
//! when a save, overwrite, or recreate decision actually hands a write to the
//! controller. A cancellation, and a completion that only compares state,
//! never rebuilds the document.

use gpui_kit::base::input::{EditorState, InputEvent};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, Subscription, Task, Window,
};

use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
use crate::files::{
    CloseDecision, ConflictDecision, FileLoadRequest, FileResource, FileResourceActionError,
    FileResourceCommand, FileResourceOperation, FileResourceState, FileSaveRequest,
    FileStatRequest, RecreateDecision, SavedBaseline,
};
use crate::files::{EditableText, FileFingerprint, FileOperationError};
use crate::persistence::{DraftSourceState, FileDraft};
use crate::ui::syntax::{EditorSyntax, ResourceRegistry, SyntaxAppearance};

/// Typed presentation state derived from the resource state machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileEditorStatus {
    Loading,
    Clean,
    Dirty,
    Saving,
    Conflict,
    Deleted {
        dirty: bool,
    },
    /// The file cannot become an editable buffer: wrong encoding, binary data,
    /// an oversized file, or too many logical lines.
    Unsupported {
        detail: String,
    },
    /// An operation failed for a reason that is not a buffer-shape limit. The
    /// in-memory text is still present when `dirty` is true.
    Failed {
        detail: String,
        dirty: bool,
    },
}

impl FileEditorStatus {
    pub fn from_state(state: &FileResourceState) -> Self {
        match state {
            FileResourceState::Loading { .. } => Self::Loading,
            FileResourceState::Clean => Self::Clean,
            FileResourceState::Dirty => Self::Dirty,
            FileResourceState::Saving { .. } => Self::Saving,
            FileResourceState::Conflict { .. } => Self::Conflict,
            FileResourceState::Deleted { dirty } => Self::Deleted { dirty: *dirty },
            FileResourceState::Error {
                operation,
                error,
                dirty,
            } => match unsupported_detail(operation, error) {
                Some(detail) => Self::Unsupported { detail },
                None => Self::Failed {
                    detail: error.to_string(),
                    dirty: *dirty,
                },
            },
        }
    }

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

fn unsupported_detail(
    operation: &FileResourceOperation,
    error: &FileOperationError,
) -> Option<String> {
    let read_shape = matches!(
        operation,
        FileResourceOperation::Load | FileResourceOperation::Reload | FileResourceOperation::Stat
    );
    if !read_shape {
        return None;
    }
    match error {
        FileOperationError::UnsupportedEncoding
        | FileOperationError::Binary
        | FileOperationError::NotRegularFile
        | FileOperationError::Oversized { .. }
        | FileOperationError::TooManyLines { .. } => Some(error.to_string()),
        _ => None,
    }
}

/// What the controller must do after a resource applied an I/O completion.
///
/// The resource owns every state transition; these signals only describe work
/// the resource cannot do itself — dispatching the next background request or
/// releasing the resource.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileEditorSignal {
    /// The completion was stale or superseded and changed nothing.
    Ignored,
    /// State changed; observers should re-render.
    Refresh,
    /// A clean external change needs a background reload.
    DispatchLoad(FileLoadRequest),
    /// The resource finished closing and may be released.
    CloseReady,
    CloseDecisionRequired,
    ConflictDecisionRequired,
    RecreateConfirmationRequired,
    CloseBlocked,
}

/// Result of starting a save from the retained buffer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SaveBegin {
    /// Nothing to write: the buffer is clean, or the state machine already
    /// requires a different decision.
    Idle,
    Request(FileSaveRequest),
    ConflictDecisionRequired,
    RecreateConfirmationRequired,
}

/// Result of resolving a conflict or deletion prompt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolveOutcome {
    Idle,
    Load(FileLoadRequest),
    Save(FileSaveRequest),
}

/// Result of asking whether this resource may close.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseBegin {
    /// Safe to release, or the resource was never open.
    Ready,
    /// The buffer is dirty; Save/Discard/Cancel is required.
    DecisionRequired,
}

/// Result of a Save/Discard/Cancel decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CloseResolve {
    Cancelled,
    Ready,
    /// A write is already in flight. The resource stays alive until that write
    /// resolves, then closes regardless of the write result.
    Deferred,
    /// The decision could not complete; the buffer needs another decision.
    DecisionRequired,
    /// A changed disk baseline needs Reload or Overwrite.
    ConflictDecisionRequired,
    /// A deleted source needs confirmation before it can be recreated.
    RecreateConfirmationRequired,
    /// The save decision needs a background write before it can close.
    Save(FileSaveRequest),
    Blocked(FileResourceActionError),
}

/// One retained editor owner for one open workspace file.
pub struct FileEditorResource {
    file_id: WorkspaceFileId,
    model: FileResource,
    editor: Option<Entity<EditorState>>,
    focus_handle: FocusHandle,
    visible: bool,
    active: bool,
    action_error: Option<FileResourceActionError>,
    load_task: Option<Task<()>>,
    save_task: Option<Task<()>>,
    stat_task: Option<Task<()>>,
    editor_subscription: Option<Subscription>,
    edit_revision: u64,
    draft_revision: Option<u64>,
    pending_draft_save: Option<(u64, u64)>,
    syntax: Option<EditorSyntax>,
    syntax_registry: Option<ResourceRegistry>,
    syntax_appearance: SyntaxAppearance,
    language_override: Option<String>,
    syntax_owner: Option<std::path::PathBuf>,
}

impl FileEditorResource {
    pub fn new(
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = FileResource::new(workspace_id, file_id.clone());
        Self {
            file_id,
            model,
            editor: None,
            focus_handle: cx.focus_handle(),
            visible: false,
            active: false,
            action_error: None,
            load_task: None,
            save_task: None,
            stat_task: None,
            editor_subscription: None,
            edit_revision: 0,
            draft_revision: None,
            pending_draft_save: None,
            syntax: None,
            syntax_registry: None,
            syntax_appearance: SyntaxAppearance::default(),
            language_override: None,
            syntax_owner: None,
        }
    }

    pub fn file_id(&self) -> &WorkspaceFileId {
        &self.file_id
    }

    pub(crate) fn configure_syntax(
        &mut self,
        owner: std::path::PathBuf,
        registry: ResourceRegistry,
        appearance: SyntaxAppearance,
        language_override: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.syntax_owner = Some(owner.clone());
        self.syntax_registry = Some(registry.clone());
        self.syntax_appearance = appearance.clone();
        self.language_override = language_override;
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let language = self.language_override.clone().unwrap_or_else(|| {
            registry.detect(
                self.file_id.as_path(),
                &editor
                    .read(cx)
                    .text()
                    .chars()
                    .take(4096)
                    .take_while(|c| *c != '\n')
                    .collect::<String>(),
            )
        });
        if self.syntax.is_none() {
            let binding = EditorSyntax::new(registry, owner, language.clone(), appearance.clone());
            editor.update(cx, |editor, cx| {
                editor.set_highlighter(language, cx);
                editor.set_highlighter_factory(binding.factory(), cx);
            });
            self.syntax = Some(binding);
        }
        let binding = self.syntax.as_ref().unwrap();
        editor.update(cx, |editor, cx| {
            binding.set_language(
                self.language_override.clone().unwrap_or_else(|| {
                    self.syntax_registry.as_ref().unwrap().detect(
                        self.file_id.as_path(),
                        &editor
                            .text()
                            .chars()
                            .take(4096)
                            .take_while(|c| *c != '\n')
                            .collect::<String>(),
                    )
                }),
                editor,
                cx,
            );
            binding.refresh(appearance, editor, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn syntax_registry(&self) -> Option<&ResourceRegistry> {
        self.syntax_registry.as_ref()
    }
    pub(crate) fn language_override(&self) -> Option<&str> {
        self.language_override.as_deref()
    }
    pub(crate) fn syntax_diagnostic(&self) -> Option<String> {
        self.syntax.as_ref().and_then(EditorSyntax::diagnostic)
    }

    #[cfg(test)]
    pub(crate) fn syntax_scoped_source(&self) -> Option<(String, Vec<String>)> {
        self.syntax.as_ref().and_then(EditorSyntax::scoped_source)
    }

    #[cfg(test)]
    pub(crate) fn syntax_running(&self) -> bool {
        self.syntax.as_ref().is_some_and(EditorSyntax::running)
    }

    #[cfg(test)]
    pub(crate) fn hold_syntax_reply(&self, source: &str) -> crate::ui::syntax::ReplyGate {
        self.syntax
            .as_ref()
            .expect("bound syntax")
            .hold_reply(source)
    }

    #[cfg(test)]
    pub(crate) fn syntax_alive(&self) -> bool {
        self.syntax.as_ref().is_some_and(EditorSyntax::alive)
    }

    #[cfg(test)]
    pub(crate) fn syntax_styles(
        &self,
        cx: &App,
    ) -> Vec<(std::ops::Range<usize>, gpui_kit::HighlightStyle)> {
        struct Resolver;
        impl gpui_kit::base::input::HighlightStyleResolver for Resolver {
            fn style(&self, _: &str) -> Option<gpui_kit::HighlightStyle> {
                None
            }
        }
        let editor = self.editor.as_ref().expect("loaded editor").read(cx);
        let highlighter =
            (self.syntax.as_ref().expect("bound syntax").factory())(&editor.language_name())
                .expect("highlighter");
        highlighter.styles(&(0..editor.text().len()), &Resolver)
    }

    pub fn state(&self) -> &FileResourceState {
        self.model.state()
    }

    pub fn status(&self) -> FileEditorStatus {
        FileEditorStatus::from_state(self.model.state())
    }

    pub fn is_dirty(&self) -> bool {
        self.model.is_dirty()
    }

    pub fn edit_revision(&self) -> u64 {
        self.edit_revision
    }

    pub fn draft_revision(&self) -> Option<u64> {
        self.draft_revision
    }

    pub fn snapshot_draft(&self, cx: &App) -> Result<Option<FileDraft>, String> {
        if !self.model.is_dirty() && self.draft_revision.is_none() {
            return Ok(None);
        }
        let editor = self
            .editor
            .as_ref()
            .ok_or_else(|| format!("{} has no retained editor", self.file_id))?;
        let baseline = self.model.baseline();
        let draft = FileDraft {
            workspace_id: self.model.workspace_id().clone(),
            file_id: self.file_id.clone(),
            revision: self.edit_revision,
            text: editor.read(cx).text().to_string(),
            baseline_text: baseline.map(|baseline| baseline.text.to_string()),
            baseline_fingerprint: baseline.map(|baseline| baseline.fingerprint.clone()),
            line_ending: baseline.map_or(crate::files::LineEnding::None, |baseline| {
                baseline.line_ending
            }),
            source_state: match self.model.state() {
                FileResourceState::Conflict { actual } => DraftSourceState::Conflict {
                    actual: actual.clone(),
                },
                FileResourceState::Deleted { .. } => DraftSourceState::Deleted,
                FileResourceState::Error { .. } => DraftSourceState::Failed,
                _ => DraftSourceState::Dirty,
            },
        };
        draft
            .validate(&draft.workspace_id)
            .map_err(|error| error.to_string())?;
        Ok(Some(draft))
    }

    pub fn restore_draft(&mut self, draft: FileDraft, window: &mut Window, cx: &mut Context<Self>) {
        let baseline = draft
            .baseline_text
            .clone()
            .zip(draft.baseline_fingerprint.clone())
            .map(|(text, fingerprint)| SavedBaseline {
                text: std::sync::Arc::new(text),
                fingerprint,
                line_ending: draft.line_ending,
            });
        self.load_task = None;
        self.install_text(draft.text, window, cx);
        self.model.restore_draft(baseline, &draft.source_state);
        self.edit_revision = draft.revision;
        self.draft_revision = Some(draft.revision);
        cx.notify();
    }

    pub fn draft_save_completed(
        &mut self,
        generation: u64,
        success: bool,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let (pending_generation, saved_revision) = self.pending_draft_save?;
        if generation != pending_generation {
            return None;
        }
        self.pending_draft_save = None;
        if success && self.edit_revision == saved_revision && !self.model.is_dirty() {
            let revision = self.draft_revision.take();
            cx.notify();
            revision
        } else {
            None
        }
    }

    fn track_draft_save(&mut self, generation: u64) {
        if self.draft_revision.is_some() {
            self.pending_draft_save = Some((generation, self.edit_revision));
        }
    }

    #[cfg(test)]
    pub fn baseline(&self) -> Option<&SavedBaseline> {
        self.model.baseline()
    }

    /// The retained editor, absent until the first accepted load completes.
    pub fn editor(&self) -> Option<&Entity<EditorState>> {
        self.editor.as_ref()
    }

    pub fn action_error(&self) -> Option<&FileResourceActionError> {
        self.action_error.as_ref()
    }

    pub fn set_action_error(&mut self, error: FileResourceActionError, cx: &mut Context<Self>) {
        self.action_error = Some(error);
        cx.notify();
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Activity is presentation state only. It never rebuilds the editor, so
    /// selection, scroll, search, and undo history survive tab switches.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active != active {
            self.active = active;
            cx.notify();
        }
    }

    pub fn set_load_task(&mut self, task: Task<()>) {
        self.load_task = Some(task);
    }

    pub fn set_save_task(&mut self, task: Task<()>) {
        self.save_task = Some(task);
    }

    pub fn set_stat_task(&mut self, task: Task<()>) {
        self.stat_task = Some(task);
    }

    /// Drops every in-flight task handle, cancelling the work it carries.
    pub fn cancel_tasks(&mut self) {
        if let Some(binding) = &self.syntax {
            binding.close();
        }
        self.load_task = None;
        self.save_task = None;
        self.stat_task = None;
    }

    /// Focuses the retained editor, or the resource's own handle while the
    /// first load is still in flight.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.editor.as_ref() {
            Some(editor) => editor.update(cx, |state, cx| state.focus(window, cx)),
            None => self.focus_handle.focus(window, cx),
        }
    }

    /// Starts the first or a subsequent accepted clean load.
    pub fn begin_load(&mut self) -> Result<FileLoadRequest, FileResourceActionError> {
        self.action_error = None;
        self.model.begin_load()
    }

    pub fn begin_stat(&mut self) -> Result<FileStatRequest, FileResourceActionError> {
        self.model.begin_stat()
    }

    pub fn begin_save(&mut self, cx: &App) -> Result<SaveBegin, FileResourceActionError> {
        self.action_error = None;
        if self.editor.is_none() {
            return Err(FileResourceActionError::NotLoaded);
        }
        let editor = self.editor.clone();
        match self
            .model
            .begin_save(move || materialize_text(&editor, cx))?
        {
            FileResourceCommand::None => Ok(SaveBegin::Idle),
            FileResourceCommand::Save(request) => {
                self.track_draft_save(request.generation);
                Ok(SaveBegin::Request(request))
            }
            FileResourceCommand::ConflictDecisionRequired => {
                Ok(SaveBegin::ConflictDecisionRequired)
            }
            FileResourceCommand::RecreateConfirmationRequired => {
                Ok(SaveBegin::RecreateConfirmationRequired)
            }
            _ => Ok(SaveBegin::Idle),
        }
    }

    pub fn resolve_conflict(
        &mut self,
        decision: ConflictDecision,
        cx: &App,
    ) -> Result<ResolveOutcome, FileResourceActionError> {
        self.action_error = None;
        let editor = self.editor.clone();
        match self
            .model
            .resolve_conflict(decision, move || materialize_text(&editor, cx))?
        {
            FileResourceCommand::Load(request) => Ok(ResolveOutcome::Load(request)),
            FileResourceCommand::Save(request) => {
                self.track_draft_save(request.generation);
                Ok(ResolveOutcome::Save(request))
            }
            _ => Ok(ResolveOutcome::Idle),
        }
    }

    pub fn resolve_deleted(
        &mut self,
        decision: RecreateDecision,
        cx: &App,
    ) -> Result<ResolveOutcome, FileResourceActionError> {
        self.action_error = None;
        let editor = self.editor.clone();
        match self
            .model
            .resolve_deleted(decision, move || materialize_text(&editor, cx))?
        {
            FileResourceCommand::Load(request) => Ok(ResolveOutcome::Load(request)),
            FileResourceCommand::Save(request) => {
                self.track_draft_save(request.generation);
                Ok(ResolveOutcome::Save(request))
            }
            _ => Ok(ResolveOutcome::Idle),
        }
    }

    pub fn request_close(&mut self) -> CloseBegin {
        match self.model.request_close() {
            FileResourceCommand::CloseDecisionRequired => CloseBegin::DecisionRequired,
            _ => CloseBegin::Ready,
        }
    }

    pub fn resolve_close(&mut self, decision: CloseDecision, cx: &App) -> CloseResolve {
        let editor = self.editor.clone();
        match self
            .model
            .resolve_close(decision, move || materialize_text(&editor, cx))
        {
            Ok(FileResourceCommand::None) => CloseResolve::Cancelled,
            Ok(FileResourceCommand::CloseReady) => CloseResolve::Ready,
            Ok(FileResourceCommand::CloseDeferred) => CloseResolve::Deferred,
            Ok(FileResourceCommand::CloseDecisionRequired) => CloseResolve::DecisionRequired,
            Ok(FileResourceCommand::ConflictDecisionRequired) => {
                CloseResolve::ConflictDecisionRequired
            }
            Ok(FileResourceCommand::RecreateConfirmationRequired) => {
                CloseResolve::RecreateConfirmationRequired
            }
            Ok(FileResourceCommand::Save(request)) => {
                self.track_draft_save(request.generation);
                CloseResolve::Save(request)
            }
            Ok(_) => CloseResolve::DecisionRequired,
            Err(error) => CloseResolve::Blocked(error),
        }
    }

    pub fn apply_load(
        &mut self,
        generation: u64,
        result: Result<EditableText, FileOperationError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FileEditorSignal {
        let command = self.model.finish_load(generation, result);
        match command {
            FileResourceCommand::IgnoredStale => FileEditorSignal::Ignored,
            FileResourceCommand::ReplaceText(text) => {
                self.install_text(text, window, cx);
                FileEditorSignal::Refresh
            }
            FileResourceCommand::ReplaceTextAndClose(text) => {
                self.install_text(text, window, cx);
                FileEditorSignal::CloseReady
            }
            other => {
                cx.notify();
                match other {
                    FileResourceCommand::CloseBlocked => FileEditorSignal::CloseBlocked,
                    FileResourceCommand::RecreateConfirmationRequired => {
                        FileEditorSignal::RecreateConfirmationRequired
                    }
                    FileResourceCommand::CloseDecisionRequired => {
                        FileEditorSignal::CloseDecisionRequired
                    }
                    FileResourceCommand::ConflictDecisionRequired => {
                        FileEditorSignal::ConflictDecisionRequired
                    }
                    _ => FileEditorSignal::Refresh,
                }
            }
        }
    }

    pub fn apply_stat(
        &mut self,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
        cx: &mut Context<Self>,
    ) -> FileEditorSignal {
        let command = self.model.finish_stat(generation, result);
        match command {
            FileResourceCommand::IgnoredStale => FileEditorSignal::Ignored,
            FileResourceCommand::Load(request) => FileEditorSignal::DispatchLoad(request),
            other => {
                cx.notify();
                match other {
                    FileResourceCommand::ConflictDecisionRequired => {
                        FileEditorSignal::ConflictDecisionRequired
                    }
                    _ => FileEditorSignal::Refresh,
                }
            }
        }
    }

    pub fn apply_save(
        &mut self,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
        cx: &mut Context<Self>,
    ) -> FileEditorSignal {
        let changed_during_save = self.editor_changed_since_pending_save(cx);
        let command = self
            .model
            .finish_save(generation, result, changed_during_save);
        match command {
            FileResourceCommand::IgnoredStale => FileEditorSignal::Ignored,
            other => {
                cx.notify();
                match other {
                    FileResourceCommand::CloseReady => FileEditorSignal::CloseReady,
                    FileResourceCommand::CloseDecisionRequired => {
                        FileEditorSignal::CloseDecisionRequired
                    }
                    FileResourceCommand::ConflictDecisionRequired => {
                        FileEditorSignal::ConflictDecisionRequired
                    }
                    FileResourceCommand::RecreateConfirmationRequired => {
                        FileEditorSignal::RecreateConfirmationRequired
                    }
                    FileResourceCommand::CloseBlocked => FileEditorSignal::CloseBlocked,
                    _ => FileEditorSignal::Refresh,
                }
            }
        }
    }

    /// Compares the retained rope against the in-flight save text.
    ///
    /// Reading the rope copies nothing, so a save completion never builds a
    /// second full-document `String`.
    fn editor_changed_since_pending_save(&self, cx: &App) -> bool {
        let Some(editor) = self.editor.as_ref() else {
            return true;
        };
        match self.model.pending_save_text() {
            Some(pending) => *editor.read(cx).text() != pending,
            None => true,
        }
    }

    fn install_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        match self.editor.clone() {
            Some(editor) => {
                editor.update(cx, |state, cx| state.set_value(text, window, cx));
            }
            None => {
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .searchable(true)
                        .default_value(text)
                });
                let subscription = cx.subscribe_in(
                    &editor,
                    window,
                    |this, editor, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change) {
                            this.edit_revision = this.edit_revision.saturating_add(1);
                            this.sync_dirty(cx);
                            if this.language_override.is_none()
                                && let Some(registry) = this.syntax_registry.clone()
                            {
                                let first_line = editor
                                    .read(cx)
                                    .text()
                                    .chars()
                                    .take(4096)
                                    .take_while(|c| *c != '\n')
                                    .collect::<String>();
                                if registry.detect(this.file_id.as_path(), &first_line)
                                    != editor.read(cx).language_name().as_ref()
                                {
                                    this.configure_syntax(
                                        this.syntax_owner.clone().expect("configured owner"),
                                        registry,
                                        this.syntax_appearance.clone(),
                                        None,
                                        window,
                                        cx,
                                    );
                                }
                            }
                        }
                    },
                );
                if self.active && self.visible {
                    editor.update(cx, |state, cx| state.focus(window, cx));
                }
                self.editor = Some(editor);
                self.editor_subscription = Some(subscription);
                if let Some(registry) = self.syntax_registry.clone() {
                    self.configure_syntax(
                        self.syntax_owner.clone().expect("configured owner"),
                        registry,
                        self.syntax_appearance.clone(),
                        self.language_override.clone(),
                        window,
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    fn sync_dirty(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let dirty = {
            let text = editor.read(cx).text();
            match self.model.baseline() {
                Some(baseline) => *text != baseline.text.as_str(),
                None => true,
            }
        };
        let was_dirty = self.model.is_dirty();
        self.model.observe_dirty(dirty);
        if was_dirty != self.model.is_dirty() {
            cx.notify();
        }
    }
}

impl Focusable for FileEditorResource {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Copies a retained buffer into an owned `String`.
///
/// Called once per save, overwrite, or recreate handoff, and never for a
/// decision that starts no write.
fn materialize_text(editor: &Option<Entity<EditorState>>, cx: &App) -> String {
    editor
        .as_ref()
        .map(|editor| editor.read(cx).text().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod status_tests {
    use super::FileEditorStatus;
    use crate::files::{FileFingerprint, FileOperationError};
    use crate::files::{FileResourceOperation, FileResourceState};

    fn fingerprint(size: u64) -> FileFingerprint {
        FileFingerprint {
            size,
            modified_nanos: Some(1),
            identity: None,
            content_digest: [0; 32],
        }
    }

    #[test]
    fn buffer_shape_limits_read_as_unsupported() {
        for error in [
            FileOperationError::Binary,
            FileOperationError::UnsupportedEncoding,
            FileOperationError::Oversized { size: 9, limit: 8 },
            FileOperationError::TooManyLines {
                lines: 60_000,
                limit: 50_000,
            },
        ] {
            let state = FileResourceState::Error {
                operation: FileResourceOperation::Load,
                error,
                dirty: false,
            };
            assert!(matches!(
                FileEditorStatus::from_state(&state),
                FileEditorStatus::Unsupported { .. }
            ));
        }
    }

    #[test]
    fn write_failures_keep_the_dirty_marker() {
        let state = FileResourceState::Error {
            operation: FileResourceOperation::Save,
            error: FileOperationError::WriteFailed("disk full".into()),
            dirty: true,
        };
        let status = FileEditorStatus::from_state(&state);
        assert!(matches!(
            status,
            FileEditorStatus::Failed { dirty: true, .. }
        ));
        assert!(status.is_dirty());
        assert!(status.is_editable());
        assert!(!status.needs_decision());
    }

    #[test]
    fn conflict_and_deletion_require_a_decision() {
        let conflict = FileResourceState::Conflict {
            actual: fingerprint(3),
        };
        assert!(FileEditorStatus::from_state(&conflict).needs_decision());
        let deleted = FileResourceState::Deleted { dirty: true };
        let status = FileEditorStatus::from_state(&deleted);
        assert!(status.needs_decision());
        assert!(status.is_dirty());
    }
}

#[cfg(test)]
mod editor_tests {
    use super::{FileEditorResource, FileEditorSignal, FileEditorStatus};
    use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
    use crate::files::{EditableText, FileFingerprint, LineEnding};
    use gpui_kit::component::input::Editor;
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, EntityInputHandler as _, IntoElement, ParentElement as _,
        Render, TestAppContext, Window, div,
    };

    struct Harness {
        resource: Entity<FileEditorResource>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().when_some(self.resource.read(cx).editor().cloned(), |root, editor| {
                root.child(Editor::new(&editor).aria_label("src/main.rs"))
            })
        }
    }

    #[gpui_kit::test]
    fn typing_after_async_first_load_needs_no_second_click(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());
        let load = resource.update_in(cx, |resource, window, cx| {
            resource.set_visible(true, cx);
            resource.set_active(true, cx);
            resource.focus(window, cx);
            resource.begin_load().unwrap()
        });
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                load.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.input(" typed", cx);
        });
        let text = resource.read_with(cx, |resource, cx| {
            resource.editor().unwrap().read(cx).text().to_string()
        });
        assert!(
            text.contains(" typed"),
            "input must reach the loaded editor: {text:?}"
        );
        assert_eq!(text.len(), "first typed".len());
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Dirty
        );
    }

    fn workspace_id() -> WorkspaceId {
        WorkspaceId::new()
    }

    fn file_id() -> WorkspaceFileId {
        WorkspaceFileId::new("src/main.rs").unwrap()
    }

    fn fingerprint(size: u64, modified_nanos: u128) -> FileFingerprint {
        FileFingerprint {
            size,
            modified_nanos: Some(modified_nanos),
            identity: None,
            content_digest: [0; 32],
        }
    }

    fn editable(text: &str, fingerprint: FileFingerprint) -> EditableText {
        EditableText {
            file_id: file_id(),
            text: text.to_owned(),
            fingerprint,
            line_ending: LineEnding::Lf,
            logical_lines: 1,
        }
    }

    #[gpui_kit::test]
    fn first_load_builds_the_editor_once_and_clean_reload_reuses_it(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());

        let first = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        assert!(
            resource.read_with(cx, |resource, _| resource.editor().is_none()),
            "the editor must not exist before the first accepted load"
        );
        let signal = resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                first.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });
        assert_eq!(signal, FileEditorSignal::Refresh);
        let first_editor = resource.read_with(cx, |resource, _| {
            resource.editor().map(|editor| editor.entity_id())
        });
        assert!(first_editor.is_some());
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Clean
        );

        // A stale generation changes nothing.
        let stale = resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                first.generation.wrapping_sub(1),
                Ok(editable("stale", fingerprint(5, 9))),
                window,
                cx,
            )
        });
        assert_eq!(stale, FileEditorSignal::Ignored);
        let unchanged = resource.read_with(cx, |resource, cx| {
            resource.editor().unwrap().read(cx).text().to_string()
        });
        assert_eq!(unchanged, "first");

        // An accepted clean reload reuses the same retained editor entity.
        let second = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        let signal = resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                second.generation,
                Ok(editable("second", fingerprint(6, 2))),
                window,
                cx,
            )
        });
        assert_eq!(signal, FileEditorSignal::Refresh);
        let second_editor = resource.read_with(cx, |resource, _| {
            resource.editor().map(|editor| editor.entity_id())
        });
        assert_eq!(
            first_editor, second_editor,
            "a clean reload must not recreate the editor entity"
        );
        let text = resource.read_with(cx, |resource, cx| {
            resource.editor().unwrap().read(cx).text().to_string()
        });
        assert_eq!(text, "second");
    }

    #[gpui_kit::test]
    fn edits_track_the_saved_baseline_without_materializing_the_buffer(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());
        let load = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                load.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });
        let editor = resource
            .read_with(cx, |resource, _| resource.editor().cloned())
            .expect("the first load installs the editor");

        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..5, cx);
            state.replace_text_in_range(None, "changed", window, cx);
        });
        let dirty = resource.read_with(cx, |resource, _| resource.is_dirty());
        assert!(dirty, "a user edit must mark the buffer dirty");
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Dirty
        );

        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..7, cx);
            state.replace_text_in_range(None, "first", window, cx);
        });
        assert!(
            !resource.read_with(cx, |resource, _| resource.is_dirty()),
            "returning the buffer to the saved baseline clears the dirty mark"
        );
    }

    #[gpui_kit::test]
    fn clean_external_change_reloads_and_dirty_change_becomes_a_conflict(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());
        let load = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                load.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });

        // Clean buffer: a changed fingerprint reloads through a new load.
        let stat = resource
            .update_in(cx, |resource, _, _| resource.begin_stat())
            .unwrap();
        let signal = resource.update_in(cx, |resource, _, cx| {
            resource.apply_stat(stat.generation, Ok(fingerprint(6, 2)), cx)
        });
        let reload = match signal {
            FileEditorSignal::DispatchLoad(request) => request,
            other => panic!("expected a reload request, got {other:?}"),
        };
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                reload.generation,
                Ok(editable("external", fingerprint(6, 2))),
                window,
                cx,
            )
        });
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Clean
        );

        // Dirty buffer: the same external change becomes an explicit conflict
        // and the retained text survives.
        let editor = resource
            .read_with(cx, |resource, _| resource.editor().cloned())
            .unwrap();
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..8, cx);
            state.replace_text_in_range(None, "local", window, cx);
        });
        let stat = resource
            .update_in(cx, |resource, _, _| resource.begin_stat())
            .unwrap();
        let signal = resource.update_in(cx, |resource, _, cx| {
            resource.apply_stat(stat.generation, Ok(fingerprint(9, 3)), cx)
        });
        assert_eq!(signal, FileEditorSignal::ConflictDecisionRequired);
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Conflict
        );
        let text = resource.read_with(cx, |resource, cx| {
            resource.editor().unwrap().read(cx).text().to_string()
        });
        assert_eq!(text, "local", "a conflict must not discard the buffer");
    }

    #[gpui_kit::test]
    fn draft_snapshot_preserves_conflict_and_deleted_text(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());
        let load = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                load.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });
        let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
        editor.update_in(cx, |editor, window, cx| {
            editor.set_selected_range(0..5, cx);
            editor.replace_text_in_range(None, "local", window, cx);
        });
        let stat = resource
            .update_in(cx, |resource, _, _| resource.begin_stat())
            .unwrap();
        resource.update_in(cx, |resource, _, cx| {
            resource.apply_stat(stat.generation, Ok(fingerprint(6, 2)), cx)
        });
        let conflict = resource.read_with(cx, |resource, cx| {
            resource.snapshot_draft(cx).unwrap().unwrap()
        });
        assert_eq!(conflict.text, "local");
        assert!(matches!(
            conflict.source_state,
            crate::persistence::DraftSourceState::Conflict { .. }
        ));
        resource.update_in(cx, |resource, window, cx| {
            resource.restore_draft(conflict, window, cx)
        });
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Conflict
        );
        let stat = resource
            .update_in(cx, |resource, _, _| resource.begin_stat())
            .unwrap();
        resource.update_in(cx, |resource, _, cx| {
            resource.apply_stat(
                stat.generation,
                Err(crate::files::FileOperationError::Missing),
                cx,
            )
        });
        let deleted = resource.read_with(cx, |resource, cx| {
            resource.snapshot_draft(cx).unwrap().unwrap()
        });
        assert_eq!(deleted.text, "local");
        assert!(matches!(
            deleted.source_state,
            crate::persistence::DraftSourceState::Deleted
        ));
    }

    #[gpui_kit::test]
    fn close_decisions_defer_during_a_save_and_preserve_text(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            resource: cx.new(|cx| FileEditorResource::new(workspace_id(), file_id(), cx)),
        });
        let resource = root.read_with(cx, |harness, _| harness.resource.clone());
        let load = resource
            .update_in(cx, |resource, _, _| resource.begin_load())
            .unwrap();
        resource.update_in(cx, |resource, window, cx| {
            resource.apply_load(
                load.generation,
                Ok(editable("first", fingerprint(5, 1))),
                window,
                cx,
            )
        });
        let editor = resource
            .read_with(cx, |resource, _| resource.editor().cloned())
            .unwrap();
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..5, cx);
            state.replace_text_in_range(None, "changed", window, cx);
        });

        let begin = resource.update_in(cx, |resource, _, _| resource.request_close());
        assert_eq!(begin, super::CloseBegin::DecisionRequired);

        let cancelled = resource.update_in(cx, |resource, _, cx| {
            resource.resolve_close(super::CloseDecision::Cancel, cx)
        });
        assert_eq!(cancelled, super::CloseResolve::Cancelled);
        assert!(resource.read_with(cx, |resource, _| resource.is_dirty()));

        let save = resource.update_in(cx, |resource, _, cx| {
            resource.resolve_close(super::CloseDecision::Save, cx)
        });
        let request = match save {
            super::CloseResolve::Save(request) => request,
            other => panic!("expected a save request, got {other:?}"),
        };

        let deferred = resource.update_in(cx, |resource, _, cx| {
            resource.resolve_close(super::CloseDecision::Discard, cx)
        });
        assert_eq!(deferred, super::CloseResolve::Deferred);

        let stale = resource.update_in(cx, |resource, _, cx| {
            resource.apply_save(
                request.generation.wrapping_sub(1),
                Ok(fingerprint(7, 2)),
                cx,
            )
        });
        assert_eq!(stale, FileEditorSignal::Ignored);
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Saving
        );

        let ready = resource.update_in(cx, |resource, _, cx| {
            resource.apply_save(request.generation, Ok(fingerprint(7, 2)), cx)
        });
        assert_eq!(ready, FileEditorSignal::CloseReady);
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.status()),
            FileEditorStatus::Clean
        );
    }
}
