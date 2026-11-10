//! Opaque receipts own original draft values; storage executes in background jobs.
use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_store::persistence::{DraftStore, FileDraft};
use octarium_ui_files::client::{DraftCapture, DraftPersisted, DraftRetirement, FileDraftStore};

pub struct LocalFileDraftStore(pub DraftStore);
pub struct LocalDraftCapture {
    logger: Option<octarium_logging::Logger>,
    draft: FileDraft,
    store: DraftStore,
}
pub struct VerifiedCapture {
    pub capture: LocalDraftCapture,
    pub completed: std::sync::Arc<std::sync::Mutex<(u64, Option<u64>)>>,
    pub generation: u64,
}
impl DraftCapture for VerifiedCapture {
    fn workspace(&self) -> &WorkspaceId {
        self.capture.workspace()
    }
    fn file(&self) -> &WorkspaceFileId {
        self.capture.file()
    }
    fn edit_revision(&self) -> u64 {
        self.capture.edit_revision()
    }
    fn persist(self: Box<Self>) -> Result<DraftPersisted, String> {
        let result = Box::new(self.capture).persist()?;
        let mut completed = self
            .completed
            .lock()
            .map_err(|_| "Capture completion poisoned")?;
        if completed.0 == self.generation {
            completed.1 = Some(result.edit_revision);
        }
        Ok(result)
    }
}
impl LocalDraftCapture {
    pub fn with_logger(mut self, logger: Option<octarium_logging::Logger>) -> Self {
        self.logger = logger;
        self
    }
    pub fn new(draft: FileDraft, store: DraftStore) -> Result<Self, String> {
        draft
            .validate(&draft.workspace_id)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            draft,
            store,
            logger: None,
        })
    }
}
impl DraftCapture for LocalDraftCapture {
    fn workspace(&self) -> &WorkspaceId {
        &self.draft.workspace_id
    }
    fn file(&self) -> &WorkspaceFileId {
        &self.draft.file_id
    }
    fn edit_revision(&self) -> u64 {
        self.draft.revision
    }
    fn persist(self: Box<Self>) -> Result<DraftPersisted, String> {
        let result = self.store.save(&self.draft);
        if let Some(logger) = &self.logger {
            let workspace = logger.reference(
                octarium_logging::IdentityKind::Workspace,
                None,
                self.draft.workspace_id.as_str(),
            );
            let file = logger.reference(
                octarium_logging::IdentityKind::Operation,
                workspace.as_ref(),
                &self.draft.file_id.as_path().to_string_lossy(),
            );
            let mut context = octarium_logging::LogContext::new();
            if let Some(workspace) = workspace {
                context =
                    context.with_reference(octarium_logging::IdentityKind::Workspace, workspace);
            }
            if let Some(operation) = logger.reference(
                octarium_logging::IdentityKind::Operation,
                file.as_ref(),
                &self.draft.revision.to_string(),
            ) {
                context =
                    context.with_reference(octarium_logging::IdentityKind::Operation, operation);
            }
            logger.emit(
                if result.is_ok() {
                    &crate::instrumentation::DRAFT_PERSISTED
                } else {
                    &crate::instrumentation::DRAFT_FAILED
                },
                &context,
                |f| {
                    f.unsigned("count", 1);
                    f.unsigned("revision", self.draft.revision);
                    if let Some(file) = &file {
                        f.reference("file_ref", file);
                    }
                    if result.is_err() {
                        f.label("reason", "unknown");
                    }
                },
            );
        }
        result.map_err(|error| error.to_string())?;
        Ok(DraftPersisted {
            workspace: self.draft.workspace_id,
            file: self.draft.file_id,
            edit_revision: self.draft.revision,
        })
    }
}
struct LocalRetirement {
    store: DraftStore,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
    revision: u64,
}
impl DraftRetirement for LocalRetirement {
    fn run(self: Box<Self>) -> Result<(), String> {
        self.store
            .remove_through_revision(&self.workspace, &self.file, self.revision)
            .map_err(|error| error.to_string())
    }
}
impl FileDraftStore for LocalFileDraftStore {
    fn retire(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
        through_revision: u64,
    ) -> Result<Box<dyn DraftRetirement>, String> {
        Ok(Box::new(LocalRetirement {
            store: self.0.clone(),
            workspace: workspace.clone(),
            file: file.clone(),
            revision: through_revision,
        }))
    }
}
