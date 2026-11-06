//! Canonical Backend policy with per-resource completion ownership.
use std::sync::{Arc, Mutex, mpsc};

use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_store::{
    files::*,
    persistence::{DraftSourceState, DraftStore, FileDraft},
};
use octarium_ui_files::client::*;

use crate::files::drafts::store::LocalDraftCapture;

pub struct LocalFileFactory {
    pub service: WorkspaceService,
    pub drafts: DraftStore,
    pub delivery: crate::files::drafts::delivery::DraftDelivery,
}
impl crate::app::startup::NativeStartupResources {
    /// Same original store and delivery origin as this workspace's policies.
    pub fn draft_source(
        &self,
        workspace: &octarium_api::WorkspaceKey,
    ) -> Result<crate::files::drafts::delivery::LocalDraftSource, String> {
        let factory = self.file_factory(workspace)?;
        Ok(crate::files::drafts::delivery::LocalDraftSource {
            store: factory.drafts,
            delivery: factory.delivery,
        })
    }
    /// Listing runs when the Files navigator invokes its existing background job.
    pub fn directory_service(
        &self,
        workspace: &octarium_api::WorkspaceKey,
    ) -> Result<octarium_ui_files::WorkspaceService, String> {
        let factory = self.file_factory(workspace)?;
        let watch_service = factory.service.clone();
        let root = watch_service.root().to_path_buf();
        Ok(
            octarium_ui_files::WorkspaceService::new(workspace.workspace.clone(), move |path| {
                factory
                    .service
                    .list_dir(path)
                    .map(|nodes| {
                        nodes
                            .into_iter()
                            .map(|node| octarium_ui_files::WorkspaceNode {
                                name: node.name,
                                relative_path: node.relative_path,
                                is_directory: node.is_directory,
                                is_symlink: node.is_symlink,
                                size: node.size,
                                modified: node.modified,
                            })
                            .collect()
                    })
                    .map_err(|error| match error {
                        WorkspaceError::Denied => octarium_ui_files::WorkspaceError::Denied,
                        WorkspaceError::Missing => octarium_ui_files::WorkspaceError::Missing,
                        WorkspaceError::Unreadable(detail) => {
                            octarium_ui_files::WorkspaceError::Unreadable(detail)
                        }
                    })
            })
            .with_root(root)
            .with_watch(move || {
                StructureWatch::new(watch_service.clone()).map(|watch| {
                    Box::new(LocalDirectoryWatch(watch)) as Box<dyn octarium_ui_files::DirectoryWatch>
                })
            }),
        )
    }
    /// Memory-only admission using the original restored descriptor and store.
    pub fn file_factory(
        &self,
        workspace: &octarium_api::WorkspaceKey,
    ) -> Result<LocalFileFactory, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        if &scope.workspace != workspace || !owner.0.workspace_tokens().contains(&scope.token) {
            return Err("workspace acquisition is no longer current".into());
        }
        owner
            .0
            .workspace_handle(workspace)
            .map_err(|error| error.to_string())?;
        let service = self
            .0
            .metadata
            .file_service
            .as_ref()
            .ok_or("Original workspace file service is unavailable")?;
        if service.root() != scope.workspace_root
            || service.workspace_id().map_err(|error| error.to_string())? != workspace.workspace
        {
            return Err("workspace file service disagrees with current scope".into());
        }
        Ok(LocalFileFactory {
            service: service.clone(),
            drafts: self.0.drafts.clone(),
            delivery: self.0.metadata.file_delivery.clone(),
        })
    }
}
struct LocalDirectoryWatch(StructureWatch);
impl octarium_ui_files::DirectoryWatch for LocalDirectoryWatch {
    fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.0.set_wake(wake);
    }
    fn set_directories(&mut self, directories: Vec<std::path::PathBuf>) {
        self.0.set_directories(directories);
    }
    fn poll(&mut self) -> Option<octarium_ui_files::DirectoryChanges> {
        self.0.take_changes().map(|changes| {
            octarium_ui_files::DirectoryChanges::new(
                changes
                    .directories()
                    .map(std::path::Path::to_path_buf)
                    .collect(),
                changes.is_full(),
                changes.failure().map(str::to_owned),
            )
        })
    }
}
struct Resolve(FileIoExecutor, FileOpenRequest);
impl ResolveFileJob for Resolve {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String> {
        match self.0.run(FileIoRequest::ResolveOpen(self.1)) {
            FileIoOutcome::OpenResolved { result, .. } => {
                result.map_err(|error| format!("{error:?}"))
            }
            _ => unreachable!(),
        }
    }
}
impl FilePolicyFactory for LocalFileFactory {
    fn image_loader(&self) -> Option<octarium_ui_files::ImageLoader> {
        let service = self.service.clone();
        Some(octarium_ui_files::ImageLoader::new(move |path| {
            let file = if path.is_absolute() {
                WorkspaceFileId::from_absolute_path(path)
            } else {
                WorkspaceFileId::from_absolute_path(service.root().join(path))
            }
            .map_err(|error| error.to_string())?;
            let file = service
                .editor_file_id(&file)
                .map_err(|error| format!("{error:?}"))?;
            service
                .load_image(
                    &service.workspace_id().map_err(|error| error.to_string())?,
                    &file,
                )
                .map(|image| image.bytes())
                .map_err(|error| error.to_string())
        }))
    }
    fn resolve(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(Resolve(
            FileIoExecutor::new(self.service.clone()),
            FileOpenRequest {
                workspace_id: workspace.clone(),
                file_id: file.clone(),
                generation: 1,
            },
        )))
    }
    fn bind(
        &self,
        workspace: &WorkspaceId,
        canonical: &WorkspaceFileId,
    ) -> Result<Box<dyn FilePolicy>, String> {
        let (send, receive) = mpsc::channel();
        Ok(Box::new(LocalFilePolicy {
            log_owner: octarium_agent_protocol::observation::ObservationProducer::default(),
            log_sequence: 0,
            log_context: Default::default(),
            admitted_io: 0,
            pending_draft_save: None,
            retirement: None,
            edit_revision: 0,
            capture_completed: Arc::new(Mutex::new((0, None))),
            delivery: self.delivery.clone(),
            incarnation: None,
            file: canonical.clone(),
            pending: None,
            model: FileResource::new(workspace.clone(), canonical.clone())
                .with_logger(self.service.logger().cloned()),
            executor: FileIoExecutor::new(self.service.clone()),
            drafts: self.drafts.clone(),
            send,
            receive,
            jobs: Vec::new(),
            wake: Arc::new(|| {}),
            draft_revision: None,
        }))
    }
}
struct Job {
    executor: FileIoExecutor,
    request: FileIoRequest,
    send: mpsc::Sender<FileIoOutcome>,
    wake: Wake,
}
impl FileJob for Job {
    fn run(self: Box<Self>) {
        let outcome = self.executor.run(self.request);
        if self.send.send(outcome).is_ok() {
            (self.wake)();
        }
    }
}
type Retirement = (mpsc::Receiver<Result<(), String>>, u64, u64, bool);
struct LocalFilePolicy {
    admitted_io: u64,
    log_owner: octarium_agent_protocol::observation::ObservationProducer,
    log_sequence: u64,
    log_context: octarium_logging::LogContext,
    pending_draft_save: Option<(u64, u64)>,
    retirement: Option<Retirement>,
    edit_revision: u64,
    capture_completed: Arc<Mutex<(u64, Option<u64>)>>,
    delivery: crate::files::drafts::delivery::DraftDelivery,
    incarnation: Option<u64>,
    file: WorkspaceFileId,
    pending: Option<Arc<String>>,
    model: FileResource,
    executor: FileIoExecutor,
    drafts: DraftStore,
    send: mpsc::Sender<FileIoOutcome>,
    receive: mpsc::Receiver<FileIoOutcome>,
    jobs: Vec<Box<dyn FileJob>>,
    wake: Wake,
    draft_revision: Option<u64>,
}
impl LocalFilePolicy {
    fn enqueue(&mut self, request: FileIoRequest) {
        self.admitted_io = self.admitted_io.saturating_add(1);
        self.jobs.push(Box::new(Job {
            executor: self
                .executor
                .clone()
                .with_log_context(self.log_context.clone()),
            request,
            send: self.send.clone(),
            wake: self.wake.clone(),
        }));
    }
    fn effects(&mut self, command: FileResourceCommand) -> Vec<EditorEffect> {
        use FileResourceCommand as C;
        vec![match command {
            C::Load(request) => {
                self.enqueue(if self.model.is_readonly() {
                    FileIoRequest::LoadImage(request)
                } else {
                    FileIoRequest::Load(request)
                });
                EditorEffect::Changed
            }
            C::Save(request) => {
                self.pending_draft_save = self
                    .draft_revision
                    .map(|_| (request.generation, self.edit_revision));
                self.pending = Some(request.text.clone());
                self.enqueue(FileIoRequest::Save(request));
                EditorEffect::Changed
            }
            C::ReplaceText(text) => EditorEffect::ReplaceText(text),
            C::ReplaceImage(image) => EditorEffect::ReplaceImage(image.bytes()),
            C::ReplaceTextAndClose(text) => {
                let mut effects = vec![EditorEffect::ReplaceText(text)];
                effects.extend(self.effects(C::CloseReady));
                return effects;
            }
            C::CloseReady if self.draft_revision.is_some() => {
                if let Some(retirement) = &mut self.retirement {
                    retirement.3 = true;
                    return vec![EditorEffect::Close(CloseState::Deferred)];
                }
                let revision = self.draft_revision.unwrap();
                let (send, receive) = mpsc::channel();
                self.jobs.push(Box::new(RetireJob {
                    store: self.drafts.clone(),
                    workspace: self.model.workspace_id().clone(),
                    file: self.file.clone(),
                    revision,
                    send,
                    wake: self.wake.clone(),
                }));
                self.retirement = Some((receive, revision, self.edit_revision, true));
                EditorEffect::Close(CloseState::Deferred)
            }
            C::CloseReady => EditorEffect::Close(CloseState::Ready),
            C::CloseDeferred => EditorEffect::Close(CloseState::Deferred),
            C::CloseDecisionRequired => EditorEffect::Close(CloseState::DecisionRequired),
            C::ConflictDecisionRequired => {
                EditorEffect::Close(CloseState::ConflictDecisionRequired)
            }
            C::RecreateConfirmationRequired => {
                EditorEffect::Close(CloseState::RecreateConfirmationRequired)
            }
            C::CloseBlocked => {
                EditorEffect::Close(CloseState::Blocked("File close is blocked".into()))
            }
            _ => EditorEffect::Changed,
        }]
    }
}
impl FilePolicy for LocalFilePolicy {
    fn acknowledge_capture(
        &mut self,
        persisted: &DraftPersisted,
        current_edit_revision: u64,
    ) -> Result<(), String> {
        if persisted.workspace != *self.model.workspace_id()
            || persisted.file != self.file
            || persisted.edit_revision != current_edit_revision
            || self.edit_revision != current_edit_revision
            || matches!(self.model.state(), FileResourceState::Saving { .. })
        {
            return Err(
                "Editor changed while drafts were saved; retry the workspace switch".into(),
            );
        }
        let mut completion = self
            .capture_completed
            .lock()
            .map_err(|_| "Capture completion poisoned")?;
        if completion.1 != Some(persisted.edit_revision) {
            return Err("Draft persistence not acknowledged".into());
        }
        completion.1 = None;
        self.draft_revision = Some(persisted.edit_revision);
        Ok(())
    }
    fn restore(
        &mut self,
        ticket: Box<dyn DraftRestoreTicket>,
        incarnation: u64,
    ) -> Result<RestoredText, String> {
        if self.model.is_dirty()
            || self.draft_revision.is_some()
            || self
                .incarnation
                .is_some_and(|current| current != incarnation)
        {
            return Err("Editor changed before draft restoration".into());
        }
        let draft = self
            .delivery
            .claim(ticket.as_ref(), self.model.workspace_id(), &self.file)?;
        let baseline = draft
            .baseline_text
            .clone()
            .zip(draft.baseline_fingerprint.clone())
            .map(|(text, fingerprint)| SavedBaseline {
                text: Arc::new(text),
                fingerprint,
                line_ending: draft.line_ending,
            });
        self.model.restore_draft(baseline, &draft.source_state);
        self.draft_revision = Some(draft.revision);
        self.edit_revision = draft.revision;
        self.incarnation = Some(incarnation);
        Ok(RestoredText {
            text: draft.text,
            edit_revision: draft.revision,
            draft_revision: draft.revision,
        })
    }
    fn read(&self) -> EditorRead {
        let status = match self.model.state() {
            FileResourceState::Loading { .. } => EditorStatus::Loading,
            FileResourceState::Clean => EditorStatus::Clean,
            FileResourceState::Dirty => EditorStatus::Dirty,
            FileResourceState::Saving { .. } => EditorStatus::Saving,
            FileResourceState::Conflict { .. } => EditorStatus::Conflict,
            FileResourceState::Deleted { dirty } => EditorStatus::Deleted { dirty: *dirty },
            FileResourceState::Error { error, dirty, .. } => EditorStatus::Failed {
                detail: error.to_string(),
                dirty: *dirty,
            },
        };
        EditorRead {
            status,
            dirty: self.model.is_dirty(),
            draft_revision: self.draft_revision,
            baseline: self.model.baseline().map(|baseline| baseline.text.clone()),
            pending_save: self.pending.clone(),
        }
    }
    fn set_wake(&mut self, wake: Wake) {
        self.wake = wake;
    }
    fn observe_dirty(&mut self, dirty: bool, revision: u64) {
        self.edit_revision = revision;
        self.model.observe_dirty(dirty);
    }
    fn command(
        &mut self,
        intent: FileIntent,
        materialize: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        use FileIntent as I;
        if intent == I::CloseCancel
            && let Some(retirement) = &mut self.retirement
        {
            retirement.3 = false;
        }
        if let Some(logger) = self.executor.service().logger() {
            let origin = match intent {
                I::Save => Some("explicit"),
                I::CloseSave => Some("close_save"),
                I::ConflictOverwrite => Some("conflict_overwrite"),
                I::Recreate => Some("recreate"),
                _ => None,
            };
            if let Some(origin) = origin {
                self.log_sequence = self.log_sequence.saturating_add(1);
                let mut context = self.log_owner.operation_context(logger, self.log_sequence);
                if let Some(parent) = logger.reference(
                    octarium_logging::IdentityKind::Workspace,
                    None,
                    self.model.workspace_id().as_str(),
                ) {
                    context =
                        context.with_reference(octarium_logging::IdentityKind::Workspace, parent);
                }
                self.log_context = context.clone();
                self.model.set_log_context(context.clone());
                logger.emit(&crate::instrumentation::SAVE_REQUESTED, &context, |f| {
                    f.label("origin", origin);
                    if let Some(reference) = logger.reference(
                        octarium_logging::IdentityKind::Operation,
                        logger
                            .reference(
                                octarium_logging::IdentityKind::Workspace,
                                None,
                                self.model.workspace_id().as_str(),
                            )
                            .as_ref(),
                        &self.file.as_path().to_string_lossy(),
                    ) {
                        f.reference("file_ref", &reference);
                    }
                });
            }
        }
        let command = match intent {
            I::Load => self.model.begin_load().map(FileResourceCommand::Load),
            I::Stat => {
                let request = self.model.begin_stat().map_err(|error| error.to_string())?;
                self.enqueue(FileIoRequest::Stat(request));
                return Ok(vec![]);
            }
            I::Save => self.model.begin_save(materialize),
            I::RequestClose => Ok(self.model.request_close()),
            I::CloseSave => self.model.resolve_close(CloseDecision::Save, materialize),
            I::CloseDiscard => self
                .model
                .resolve_close(CloseDecision::Discard, materialize),
            I::CloseCancel => self.model.resolve_close(CloseDecision::Cancel, materialize),
            I::ConflictReload => self
                .model
                .resolve_conflict(ConflictDecision::Reload, materialize),
            I::ConflictOverwrite => self
                .model
                .resolve_conflict(ConflictDecision::Overwrite, materialize),
            I::ConflictCancel => self
                .model
                .resolve_conflict(ConflictDecision::Cancel, materialize),
            I::Recreate => self
                .model
                .resolve_deleted(RecreateDecision::Recreate, materialize),
            I::RecreateCancel => self
                .model
                .resolve_deleted(RecreateDecision::Cancel, materialize),
        }
        .map_err(|error| error.to_string())?;
        Ok(self.effects(command))
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        std::mem::take(&mut self.jobs)
    }
    fn admitted_io_count(&self) -> Option<u64> {
        Some(self.admitted_io)
    }
    fn poll_one(&mut self, changed: bool) -> Option<Vec<EditorEffect>> {
        if let Some((receive, _, _, _)) = &self.retirement {
            match receive.try_recv() {
                Ok(result) => {
                    let (_, revision, edit, closing) = self.retirement.take().unwrap();
                    return Some(match result {
                        Ok(())
                            if edit == self.edit_revision
                                && self.draft_revision == Some(revision) =>
                        {
                            self.draft_revision = None;
                            if closing {
                                vec![EditorEffect::Close(CloseState::Ready)]
                            } else {
                                vec![EditorEffect::Changed]
                            }
                        }
                        Ok(()) if closing => {
                            let command = self.model.request_close();
                            self.effects(command)
                        }
                        Ok(()) => vec![EditorEffect::Changed],
                        Err(error) if closing => vec![
                            EditorEffect::Error(error),
                            EditorEffect::Close(CloseState::DecisionRequired),
                        ],
                        Err(error) => vec![EditorEffect::Error(error)],
                    });
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let closing = self.retirement.take().unwrap().3;
                    let mut effects =
                        vec![EditorEffect::Error("Draft retirement disconnected".into())];
                    if closing {
                        effects.push(EditorEffect::Close(CloseState::DecisionRequired));
                    }
                    return Some(effects);
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let outcome = self.receive.try_recv().ok()?;
        self.admitted_io = self.admitted_io.saturating_sub(1);
        if outcome.workspace_id() != self.model.workspace_id() || outcome.file_id() != &self.file {
            return Some(vec![]);
        }
        let saved = if let FileIoOutcome::Saved {
            generation, result, ..
        } = &outcome
        {
            if self
                .pending_draft_save
                .is_some_and(|(pending, _)| pending == *generation)
            {
                let (_, saved_revision) = self.pending_draft_save.take().unwrap();
                result.is_ok() && saved_revision == self.edit_revision
            } else {
                false
            }
        } else {
            false
        };
        let command = match outcome {
            FileIoOutcome::Loaded {
                generation, result, ..
            } => self.model.finish_load(generation, result),
            FileIoOutcome::ImageLoaded {
                generation, result, ..
            } => self.model.finish_image_load(generation, result),
            FileIoOutcome::Stat {
                generation, result, ..
            } => self.model.finish_stat(generation, result),
            FileIoOutcome::Saved {
                generation, result, ..
            } => self.model.finish_save(generation, result, changed),
            _ => return Some(vec![]),
        };
        if self.model.pending_save_text().is_none() {
            self.pending = None;
        }
        if saved
            && command != FileResourceCommand::IgnoredStale
            && !self.model.is_dirty()
            && self.retirement.is_none()
            && let Some(revision) = self.draft_revision
        {
            let (send, receive) = mpsc::channel();
            self.jobs.push(Box::new(RetireJob {
                store: self.drafts.clone(),
                workspace: self.model.workspace_id().clone(),
                file: self.file.clone(),
                revision,
                send,
                wake: self.wake.clone(),
            }));
            self.retirement = Some((receive, revision, self.edit_revision, false));
        }
        Some(self.effects(command))
    }
    fn capture(
        &self,
        edit_revision: u64,
        materialize: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        if matches!(self.model.state(), FileResourceState::Saving { .. }) {
            return Err(
                "A file save is still running; retry the workspace switch after it finishes".into(),
            );
        }
        if !self.model.is_dirty() && self.draft_revision.is_none() {
            return Ok(None);
        }
        let baseline = self.model.baseline();
        let draft = FileDraft {
            workspace_id: self.model.workspace_id().clone(),
            file_id: self.file.clone(),
            revision: edit_revision,
            text: materialize(),
            baseline_text: baseline.map(|b| b.text.to_string()),
            baseline_fingerprint: baseline.map(|b| b.fingerprint.clone()),
            line_ending: baseline.map_or(LineEnding::None, |b| b.line_ending),
            source_state: match self.model.state() {
                FileResourceState::Conflict { actual } => DraftSourceState::Conflict {
                    actual: actual.clone(),
                },
                FileResourceState::Deleted { .. } => DraftSourceState::Deleted,
                FileResourceState::Error { .. } => DraftSourceState::Failed,
                _ => DraftSourceState::Dirty,
            },
        };
        let mut completion = self
            .capture_completed
            .lock()
            .map_err(|_| "Capture completion poisoned")?;
        completion.0 = completion
            .0
            .checked_add(1)
            .ok_or("Capture identity exhausted")?;
        completion.1 = None;
        Ok(Some(Box::new(
            crate::files::drafts::store::VerifiedCapture {
                capture: LocalDraftCapture::new(draft, self.drafts.clone())?
                    .with_logger(self.executor.service().logger().cloned()),
                completed: self.capture_completed.clone(),
                generation: completion.0,
            },
        )))
    }
}

struct RetireJob {
    store: DraftStore,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
    revision: u64,
    send: mpsc::Sender<Result<(), String>>,
    wake: Wake,
}
impl FileJob for RetireJob {
    fn run(self: Box<Self>) {
        let result = self
            .store
            .remove_through_revision(&self.workspace, &self.file, self.revision)
            .map_err(|error| error.to_string());
        if self.send.send(result).is_ok() {
            (self.wake)();
        }
    }
}
