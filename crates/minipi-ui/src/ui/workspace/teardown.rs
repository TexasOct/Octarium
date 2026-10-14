//! Explicit registry removal retains original release requests and physical joins.
use crate::domain::workspace::WorkspaceFileId;
use crate::domain::{
    SessionId,
    workspace::{ProjectId, WorkspaceId},
};
use crate::ui::app::AppView;
use crate::ui::files::FilesSurface;
use gpui_kit::Entity;
use gpui_kit::{Context, Window};
use minipi_api::{
    BackendHandle, Command, CommandResult, Query, QueryResult, RequestHandle, RequestPoll,
    WorkspaceKey, commands::ReleasePreparation,
};
use minipi_backend::app::{OwnerShutdownPoll, WorkspaceAcquirePoll, WorkspaceAcquireToken};
use std::time::{Duration, Instant};
use std::{cell::RefCell, rc::Rc};

mod dialog;
pub(in crate::ui) use dialog::FileRemovalDialog;

struct DraftCapture {
    surface: Entity<FilesSurface>,
    revisions: Vec<(WorkspaceFileId, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) enum RemovalTarget {
    Project(ProjectId),
    Workspace(WorkspaceId),
}

#[derive(Clone, PartialEq)]
pub(in crate::ui) struct RemovalFailureKey {
    pub(in crate::ui) target: RemovalTarget,
    revision: u64,
}

struct RemovalResourceCapture {
    id: SessionId,
    resource: Entity<crate::ui::sessions::resource::SessionResource>,
    binding: Option<(u64, Option<minipi_api::identity::RuntimeLease>)>,
    expected_binding: Option<Option<(u64, Option<minipi_api::identity::RuntimeLease>)>>,
    binding_observed: bool,
}

struct RemovalUiCapture {
    workspace: WorkspaceKey,
    controller: Rc<RefCell<crate::ui::sessions::controller::SessionController>>,
    service: Option<minipi_api::ServiceId>,
    resources: Vec<RemovalResourceCapture>,
}

struct RemovalFileCapture {
    workspace: WorkspaceKey,
    surface: Entity<FilesSurface>,
    panels: Vec<(WorkspaceFileId, gpui_kit::EntityId)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) struct RemovalDecisionKey {
    pub(in crate::ui) workspace: WorkspaceKey,
    pub(in crate::ui) service: minipi_api::ServiceId,
    pub(in crate::ui) preparation: minipi_api::identity::PreparationToken,
    pub(in crate::ui) session: SessionId,
    pub(in crate::ui) lease: Option<minipi_api::identity::RuntimeLease>,
    revision: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) struct RemovalFileDecisionKey {
    pub(in crate::ui) workspace: WorkspaceKey,
    pub(in crate::ui) file: WorkspaceFileId,
    editor_revision: u64,
    operation_revision: u64,
    surface: gpui_kit::EntityId,
}

struct Scope {
    acquire: WorkspaceAcquireToken,
    handle: Option<BackendHandle>,
    preparation: Option<ReleasePreparation>,
    command: Option<RequestHandle<CommandResult>>,
    query: Option<RequestHandle<QueryResult>>,
    stage: Stage,
    retry_proof: Option<RequestHandle<QueryResult>>,
    #[cfg(test)]
    dispatch_proofs: Rc<RefCell<Vec<RemovalDispatchProof>>>,
}

#[cfg(test)]
enum RemovalDispatchRequest {
    Command(RequestHandle<CommandResult>),
    Query(RequestHandle<QueryResult>),
}

#[cfg(test)]
struct RemovalDispatchProof {
    operation: &'static str,
    preparation: Option<ReleasePreparation>,
    request: RemovalDispatchRequest,
}

#[cfg(test)]
pub(in crate::ui) struct RemovalRecoveryControl {
    pub(in crate::ui) preparation: ReleasePreparation,
    dispatches: Rc<RefCell<Vec<RemovalDispatchProof>>>,
}

#[cfg(test)]
impl RemovalRecoveryControl {
    pub(in crate::ui) fn original_cancelled(&self) -> bool {
        self.dispatches.borrow().iter().any(|dispatch| {
            dispatch.operation == "CancelWorkspaceRelease"
                && dispatch.preparation.as_ref().is_some_and(|preparation| preparation.token == self.preparation.token)
                && matches!(&dispatch.request, RemovalDispatchRequest::Command(request) if request.id().service == self.preparation.token.service && matches!(request.try_poll(), Ok(RequestPoll::Ready(Ok(CommandResult::Applied { .. })))))
        })
    }
}

#[cfg(test)]
impl RemovalDispatchProof {
    fn describe(&self) -> String {
        let request = match &self.request {
            RemovalDispatchRequest::Command(request) => {
                format!("{:?} actual_poll={:?}", request.id(), request.try_poll())
            }
            RemovalDispatchRequest::Query(request) => {
                format!("{:?} actual_poll={:?}", request.id(), request.try_poll())
            }
        };
        format!(
            "operation={} original_request={request} preparation_at_dispatch={:?}",
            self.operation, self.preparation
        )
    }
}

#[cfg(test)]
fn trace_removal_command(scope: &Scope, operation: &'static str) {
    let mut proofs = scope.dispatch_proofs.borrow_mut();
    assert!(
        proofs.len() < 16,
        "bounded original removal dispatch ledger exhausted"
    );
    proofs.push(RemovalDispatchProof {
        operation,
        preparation: scope.preparation.clone(),
        request: RemovalDispatchRequest::Command(
            scope
                .command
                .as_ref()
                .expect("actual dispatched request")
                .clone(),
        ),
    });
}

#[cfg(test)]
fn trace_removal_query(scope: &Scope, operation: &'static str) {
    let mut proofs = scope.dispatch_proofs.borrow_mut();
    assert!(
        proofs.len() < 16,
        "bounded original removal dispatch ledger exhausted"
    );
    proofs.push(RemovalDispatchProof {
        operation,
        preparation: scope.preparation.clone(),
        request: RemovalDispatchRequest::Query(
            scope
                .query
                .as_ref()
                .expect("actual dispatched query")
                .clone(),
        ),
    });
}
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Acquire,
    Prepare,
    Decide,
    Approve,
    Validate,
    Commit,
    CommitRefusalProof,
    CommitRefused,
    Progress,
    Retire,
    Complete,
    Cancel,
    Cancelled,
}

pub(in crate::ui) struct WorkspaceTeardown {
    target: RemovalTarget,
    scopes_captured: bool,
    acquisition_deadline: Instant,
    scopes: Vec<Scope>,
    decisions: Vec<RemovalDecisionKey>,
    approved_decisions: Vec<RemovalDecisionKey>,
    refusal_proven: bool,
    retry_after_cancel: bool,
    effect_uncertain: bool,
    ui_captures: Vec<RemovalUiCapture>,
    original_files: Vec<RemovalFileCapture>,
    original_definitions: Vec<crate::domain::workspace::WorkspaceDefinition>,
    original_registry: Option<(u64, minipi_api::snapshots::RegistrySnapshot)>,
    original_owner: std::sync::Arc<std::sync::Mutex<minipi_backend::app::LocalBackendOwner>>,
    original_registry_key: minipi_backend::workspaces::WorkspaceRegistryKey,
    original_project: Option<crate::domain::workspace::ProjectMetadata>,
    original_markers: Vec<crate::ui::shell::close::ProductCloseTarget>,
    pub(in crate::ui) committed: bool,
    cancelling: bool,
    deadline: Option<Instant>,
    preparation_deadline: Option<Instant>,
    pub(in crate::ui) error: Option<String>,
    registry_pending: bool,
    revision: u64,
    affected: Vec<WorkspaceId>,
    drafts: Vec<DraftCapture>,
    draft_pending: bool,
    draft_ready: bool,
    client_flush: Option<minipi_backend::persistence::ClientRemovalReceipt>,
    client_flushed: bool,
    registry_removed: Vec<WorkspaceId>,
    registry_receipt: Option<minipi_backend::workspaces::RegistryRemovalReceipt>,
    files_started: bool,
    files_ready: bool,
    files_released: bool,
    file_owners: Vec<(WorkspaceKey, Entity<FilesSurface>)>,
    #[cfg(test)]
    metadata_dispatch: Option<(
        u64,
        Vec<crate::domain::workspace::WorkspaceDefinition>,
        Vec<crate::domain::workspace::WorkspaceDefinition>,
    )>,
}

fn poll_command(request: &RequestHandle<CommandResult>) -> Result<Option<CommandResult>, String> {
    match request.try_poll() {
        Err(error) if error.code == minipi_api::ErrorCode::Busy => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(RequestPoll::Pending) => Ok(None),
        Ok(RequestPoll::Ready(result)) => result.map(Some).map_err(|error| error.to_string()),
    }
}
fn poll_query(request: &RequestHandle<QueryResult>) -> Result<Option<QueryResult>, String> {
    match request.try_poll() {
        Err(error) if error.code == minipi_api::ErrorCode::Busy => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(RequestPoll::Pending) => Ok(None),
        Ok(RequestPoll::Ready(result)) => result.map(Some).map_err(|error| error.to_string()),
    }
}

impl AppView {
    pub(in crate::ui) fn begin_workspace_removal(
        &mut self,
        target: RemovalTarget,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_closing() || self.workspace.workspace_switch_state.is_some() {
            return false;
        }
        if let Some(key) = self.removal_failure(cx)
            && key.target == target
        {
            return self.decide_removal_failure(&key, true, cx);
        }
        if let Some(state) = self.workspace.workspace_teardown.as_mut() {
            // Explicit retry of only the durable deletion tail; original
            // release requests, retired targets and total deadline survive.
            if state.target == target
                && state.error.is_some()
                && state.committed
                && state
                    .scopes
                    .iter()
                    .all(|scope| scope.stage == Stage::Complete)
                && state
                    .deadline
                    .is_some_and(|deadline| Instant::now() < deadline)
                && !state.registry_pending
            {
                state.error = None;
                if !state.client_flushed {
                    state.client_flush = None;
                }
                cx.notify();
                return true;
            }
            return false;
        }
        if match &target {
            RemovalTarget::Workspace(id) => !self.saved.metadata.workspaces.contains_key(id),
            RemovalTarget::Project(id) => !self.saved.metadata.projects.contains_key(id),
        } {
            return false;
        }
        let Some(_) = self.saved.backend_owner.as_ref() else {
            return false;
        };
        let affected = |id: &WorkspaceId| match &target {
            RemovalTarget::Workspace(workspace) => workspace == id,
            RemovalTarget::Project(project) => self
                .saved
                .metadata
                .workspaces
                .get(id)
                .is_some_and(|workspace| &workspace.project_id == project),
        };
        // Capture original UI/metadata authority now; owner contention only
        // delays collecting its exact stable slot identities.
        let acquisition_deadline = Instant::now() + Duration::from_secs(5);
        let scopes = Vec::new();
        let affected: Vec<WorkspaceId> = self
            .saved
            .metadata
            .workspaces
            .keys()
            .filter(|id| affected(id))
            .cloned()
            .collect();
        let backend = self
            .saved
            .owner_identity
            .as_ref()
            .expect("published owner identity")
            .backend_id
            .clone();
        let ui_captures = affected
            .iter()
            .filter_map(|id| {
                let workspace = WorkspaceKey {
                    backend: backend.clone(),
                    workspace: id.clone(),
                };
                let controller = self.workspace_controller(&workspace)?;
                let resources = controller
                    .borrow()
                    .open_ids()
                    .into_iter()
                    .map(|id| {
                        let resource = controller
                            .borrow()
                            .resource(&id)
                            .expect("captured resource")
                            .clone();
                        let binding = controller.borrow().opening_binding(&id, cx);
                        let binding_observed =
                            controller.borrow().opening_binding_observed(&id, cx);
                        RemovalResourceCapture {
                            id,
                            resource,
                            binding,
                            expected_binding: None,
                            binding_observed,
                        }
                    })
                    .collect();
                let service = controller
                    .borrow()
                    .typed_client_scope()
                    .map(|(_, service)| service.clone());
                Some(RemovalUiCapture {
                    workspace,
                    service,
                    controller,
                    resources,
                })
            })
            .collect();
        let original_definitions = affected
            .iter()
            .filter_map(|id| self.saved.metadata.workspaces.get(id).cloned())
            .collect();
        let original_files = affected
            .iter()
            .filter_map(|id| {
                let workspace = WorkspaceKey {
                    backend: backend.clone(),
                    workspace: id.clone(),
                };
                let surface = if self.selected_workspace_key().as_ref() == Some(&workspace) {
                    self.file_ui.files_surface.clone()
                } else {
                    self.workspace
                        .residents
                        .get(&workspace)?
                        .files
                        .files_surface
                        .clone()
                }?;
                let panels = surface
                    .read(cx)
                    .editor_revisions(cx)
                    .into_iter()
                    .filter_map(|(id, _)| {
                        surface
                            .read(cx)
                            .panel(&id)
                            .map(|panel| (id, panel.entity_id()))
                    })
                    .collect();
                Some(RemovalFileCapture {
                    workspace,
                    surface,
                    panels,
                })
            })
            .collect();
        let Some(revision) = self.workspace.workspace_switch_generation.checked_add(1) else {
            return false;
        };
        self.workspace.workspace_switch_generation = revision;
        self.workspace.selection_pending = false;
        self.saved.startup_metadata_request = None;
        self.workspace.workspace_teardown = Some(WorkspaceTeardown {
            scopes_captured: false,
            acquisition_deadline,
            target: target.clone(),
            scopes,
            decisions: Vec::new(),
            approved_decisions: Vec::new(),
            refusal_proven: false,
            retry_after_cancel: false,
            effect_uncertain: false,
            ui_captures,
            original_files,
            original_definitions,
            original_registry: None,
            original_owner: self
                .saved
                .backend_owner
                .as_ref()
                .expect("captured owner")
                .clone(),
            original_registry_key: self
                .saved
                .owner_identity
                .as_ref()
                .expect("captured identity")
                .registry
                .key()
                .clone(),
            original_project: match &target {
                RemovalTarget::Project(id) => self.saved.metadata.projects.get(id).cloned(),
                _ => None,
            },
            original_markers: self
                .shutdown
                .product_closes
                .iter()
                .filter(|marker| {
                    marker.workspace.as_ref().is_some_and(|key| {
                        key.backend == backend && affected.contains(&key.workspace)
                    })
                })
                .cloned()
                .collect(),
            committed: false,
            cancelling: false,
            deadline: None,
            preparation_deadline: None,
            error: None,
            registry_pending: false,
            revision,
            affected,
            drafts: Vec::new(),
            draft_pending: false,
            draft_ready: false,
            client_flush: None,
            client_flushed: false,
            registry_removed: Vec::new(),
            registry_receipt: None,
            files_started: false,
            files_ready: false,
            files_released: false,
            file_owners: Vec::new(),
            #[cfg(test)]
            metadata_dispatch: None,
        });
        cx.notify();
        true
    }

    pub(in crate::ui) fn removal_decision(&self) -> Option<RemovalDecisionKey> {
        let state = self.workspace.workspace_teardown.as_ref()?;
        if !state.files_ready || state.cancelling || state.effect_uncertain {
            return None;
        }
        state.decisions.first().cloned()
    }

    pub(in crate::ui) fn removal_failure(&self, cx: &gpui_kit::App) -> Option<RemovalFailureKey> {
        let state = self.workspace.workspace_teardown.as_ref()?;
        if state.error.is_none()
            || state.committed
            || state.cancelling
            || state.effect_uncertain
            || state.files_released
            || state.registry_pending
            || !state.registry_removed.is_empty()
            || state.scopes.iter().any(|scope| {
                !matches!(
                    scope.stage,
                    Stage::Acquire
                        | Stage::Prepare
                        | Stage::Decide
                        | Stage::Approve
                        | Stage::Validate
                        | Stage::Cancelled
                )
            })
        {
            return None;
        }
        self.removal_capture_current(state, cx)?;
        Some(RemovalFailureKey {
            target: state.target.clone(),
            revision: state.revision,
        })
    }

    /// This is a post-retirement fence, not the pre-effect open-lease guard.
    /// Only the original terminal scopes and identities may be forgotten.
    fn settle_captured_registry_removal(
        &mut self,
        state: &WorkspaceTeardown,
        receipt: &minipi_backend::workspaces::RegistryRemovalReceipt,
        cx: &gpui_kit::App,
    ) -> Result<(), String> {
        let owner = self
            .saved
            .backend_owner
            .as_ref()
            .ok_or("Original owner absent")?;
        if !std::sync::Arc::ptr_eq(owner, &state.original_owner)
            || state
                .scopes
                .iter()
                .any(|scope| scope.stage != Stage::Complete)
            || !state.files_released
            || !state.client_flushed
            || state
                .deadline
                .is_none_or(|deadline| Instant::now() >= deadline)
            || receipt.backend_id != state.original_registry_key.backend_id
            || receipt.generation != state.original_registry_key.generation
            || state
                .original_registry
                .as_ref()
                .is_none_or(|(revision, _)| *revision != receipt.original_revision)
        {
            return Err("Original removal terminal authority changed or expired".into());
        }
        let removed: std::collections::HashSet<_> =
            receipt.removed.iter().map(|row| row.id.clone()).collect();
        if removed.len() != receipt.removed.len()
            || removed != state.affected.iter().cloned().collect()
            || receipt.removed.iter().any(|row| {
                state
                    .original_registry
                    .as_ref()
                    .is_none_or(|(_, snapshot)| !snapshot.workspaces.contains(row))
            })
            || receipt.project.as_ref().map(|row| &row.id)
                != match &state.target {
                    RemovalTarget::Project(id) => Some(id),
                    _ => None,
                }
        {
            return Err("Final removal receipt differs from the original scope".into());
        }
        let registry = self
            .saved
            .owner_identity
            .as_ref()
            .ok_or("Original registry owner absent")?
            .registry
            .clone();
        // Holding only the original adapter's short publication guard prevents
        // same-owner recreation between the receipt check and local disposal.
        registry
            .with_removal_receipt(receipt, || {
                if state
                    .original_definitions
                    .iter()
                    .any(|row| self.saved.metadata.workspaces.get(&row.id) != Some(row))
                    || state
                        .original_project
                        .as_ref()
                        .is_some_and(|row| self.saved.metadata.projects.get(&row.id) != Some(row))
                {
                    return Err("Original GUI definitions were replaced".into());
                }
                for id in &state.affected {
                    let key = WorkspaceKey {
                        backend: receipt.backend_id.clone(),
                        workspace: id.clone(),
                    };
                    if self
                        .workspace
                        .acquire_tokens
                        .get(&key)
                        .is_some_and(|current| {
                            !state.scopes.iter().any(|scope| &scope.acquire == current)
                        })
                    {
                        return Err("Original application acquire slot was replaced".into());
                    }
                    let current = self.workspace_controller(&key);
                    if let Some(capture) = state
                        .ui_captures
                        .iter()
                        .find(|capture| capture.workspace == key)
                    {
                        let current = current.ok_or("Original controller disappeared")?;
                        let controller = current
                            .try_borrow()
                            .map_err(|_| "Original controller is borrowed")?;
                        if !Rc::ptr_eq(&current, &capture.controller)
                            || controller
                                .typed_client_scope()
                                .map(|(_, service)| service.clone())
                                != capture.service
                        {
                            return Err("Original controller service was replaced".into());
                        }
                        for original in &capture.resources {
                            if let Some(resource) = controller.resource(&original.id) {
                                if resource != &original.resource {
                                    return Err("Original resource was replaced".into());
                                }
                                let expected = original
                                    .expected_binding
                                    .clone()
                                    .unwrap_or_else(|| original.binding.clone());
                                if let Some(binding) = controller.opening_binding(&original.id, cx)
                                    && expected.as_ref().is_none_or(|(epoch, lease)| {
                                        binding.0 != *epoch
                                            || (binding.1.is_some() && &binding.1 != lease)
                                    })
                                {
                                    return Err("Original resource opening was replaced".into());
                                }
                            }
                            // Absence/closed lease is allowed only after the exact
                            // preparation's correlated terminal and physical owner
                            // retirement above; it cannot authorize another entity.
                        }
                    } else if current.is_some() {
                        return Err("A new controller occupies the removed scope".into());
                    }
                }
                for capture in &state.original_files {
                    let current =
                        if self.selected_workspace_key().as_ref() == Some(&capture.workspace) {
                            self.file_ui.files_surface.as_ref()
                        } else {
                            self.workspace
                                .residents
                                .get(&capture.workspace)
                                .and_then(|resident| resident.files.files_surface.as_ref())
                        };
                    if current != Some(&capture.surface) {
                        return Err("Original file surface was replaced".into());
                    }
                }
                for draft in &state.drafts {
                    if !draft.surface.read(cx).captured_release_complete(cx) {
                        return Err("Original file release postcondition changed".into());
                    }
                }
                let mut candidate = self.saved.metadata.clone();
                for original in &state.original_definitions {
                    candidate
                        .remove_workspace(&original.id)
                        .map_err(|error| error.to_string())?;
                }
                if let Some(project) = &state.original_project {
                    candidate
                        .remove_project(&project.id)
                        .map_err(|error| error.to_string())?;
                }
                if self
                    .saved
                    .metadata
                    .active_workspace
                    .as_ref()
                    .is_some_and(|id| removed.contains(id))
                {
                    self.retain_selected_workspace();
                }
                self.saved.metadata = candidate;
                for capture in &state.ui_captures {
                    // All matching controller/resource/file/token bindings were
                    // checked above in this same GUI turn, before any disposal.
                    self.workspace.residents.remove(&capture.workspace);
                }
                for capture in &state.original_files {
                    self.workspace.residents.remove(&capture.workspace);
                }
                for scope in &state.scopes {
                    if self.workspace.acquire_tokens.get(scope.acquire.workspace())
                        == Some(&scope.acquire)
                    {
                        self.workspace
                            .acquire_tokens
                            .remove(scope.acquire.workspace());
                    }
                }
                let mut retired = Vec::new();
                self.shutdown.product_closes.retain(|current| {
                    let original = state.original_markers.iter().any(|original| {
                        current.workspace == original.workspace
                            && current.id == original.id
                            && Rc::ptr_eq(&current.controller, &original.controller)
                            && current.resource == original.resource
                            && current.binding == original.binding
                            && current.intent == original.intent
                    });
                    let completed = current.controller.try_borrow().is_ok_and(|controller| {
                        controller.resource(&current.id).is_none()
                            && current
                                .intent
                                .as_ref()
                                .is_none_or(|intent| controller.backend_close_completed(intent))
                    });
                    if original && completed {
                        retired.push(current.id.clone());
                    }
                    !original || !completed
                });
                for id in retired {
                    if !self
                        .shutdown
                        .product_closes
                        .iter()
                        .any(|target| target.id == id)
                    {
                        self.shutdown.closing_sessions.remove(&id);
                    }
                }
                // The exact client removal already persisted navigation/reference
                // changes. A deferred whole metadata write could erase new prefs.
                Ok(())
            })
            .map_err(|error| error.to_string())?
    }

    fn removal_capture_current(&self, state: &WorkspaceTeardown, cx: &gpui_kit::App) -> Option<()> {
        let registry = &self.saved.owner_identity.as_ref()?.registry;
        let (current_revision, snapshot) = match registry.try_snapshot_with_revision().ok()? {
            minipi_backend::workspaces::RegistryAccess::Ready(snapshot) => snapshot,
            minipi_backend::workspaces::RegistryAccess::WouldBlock => return None,
        };
        let target_present = match &state.target {
            RemovalTarget::Project(id) => {
                self.saved.metadata.projects.contains_key(id)
                    && snapshot.projects.iter().any(|project| &project.id == id)
            }
            RemovalTarget::Workspace(id) => {
                self.saved.metadata.workspaces.contains_key(id)
                    && snapshot
                        .workspaces
                        .iter()
                        .any(|workspace| &workspace.id == id)
            }
        };
        if !target_present {
            return None;
        }
        if state
            .original_definitions
            .iter()
            .any(|original| self.saved.metadata.workspaces.get(&original.id) != Some(original))
        {
            return None;
        }
        let (original_revision, original_registry) = state.original_registry.as_ref()?;
        if current_revision != *original_revision {
            return None;
        }
        if original_registry
            .workspaces
            .iter()
            .filter(|definition| state.affected.contains(&definition.id))
            .any(|original| {
                !snapshot
                    .workspaces
                    .iter()
                    .any(|definition| definition == original)
            })
        {
            return None;
        }
        if original_registry
            .projects
            .iter()
            .filter(|project| {
                state
                    .original_definitions
                    .iter()
                    .any(|definition| definition.project_id == project.id)
            })
            .any(|original| !snapshot.projects.iter().any(|project| project == original))
        {
            return None;
        }
        for original in &state.original_files {
            let current = if self.selected_workspace_key().as_ref() == Some(&original.workspace) {
                self.file_ui.files_surface.as_ref()
            } else {
                self.workspace
                    .residents
                    .get(&original.workspace)?
                    .files
                    .files_surface
                    .as_ref()
            }?;
            if current != &original.surface
                || original.panels.iter().any(|(id, entity)| {
                    current
                        .read(cx)
                        .panel(id)
                        .is_none_or(|panel| panel.entity_id() != *entity)
                })
            {
                return None;
            }
        }
        // Only settled, pre-effect producer phases qualify. Admission/unknown
        // commitment is never converted into a resource-preserving refusal.
        for scope in &state.scopes {
            if scope
                .command
                .as_ref()
                .is_some_and(|request| !matches!(request.try_poll(), Ok(RequestPoll::Ready(_))))
                || scope
                    .query
                    .as_ref()
                    .is_some_and(|request| !matches!(request.try_poll(), Ok(RequestPoll::Ready(_))))
            {
                return None;
            }
        }
        for capture in &state.ui_captures {
            let current = self.workspace_controller(&capture.workspace)?;
            if !Rc::ptr_eq(&current, &capture.controller) {
                return None;
            }
            for original in &capture.resources {
                let resource = current.borrow().resource(&original.id)?.clone();
                let binding = current.borrow().opening_binding(&original.id, cx);
                if resource != original.resource
                    || binding
                        != original
                            .expected_binding
                            .clone()
                            .unwrap_or_else(|| original.binding.clone())
                {
                    return None;
                }
            }
        }
        Some(())
    }

    pub(in crate::ui) fn removal_failure_reason(&self, key: &RemovalFailureKey) -> Option<String> {
        let state = self.workspace.workspace_teardown.as_ref()?;
        (state.revision == key.revision && state.target == key.target).then(|| {
            if state
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                "Removal deadline expired; the original resources remain owned".to_owned()
            } else {
                state.error.clone().unwrap_or_default()
            }
        })
    }

    #[cfg(test)]
    pub(in crate::ui) fn pre_draft_refusal_control(
        &self,
        cx: &gpui_kit::App,
    ) -> Option<RemovalRecoveryControl> {
        self.removal_failure(cx)?;
        let state = self.workspace.workspace_teardown.as_ref()?;
        if state.scopes.len() != 1
            || state.draft_pending
            || state.draft_ready
            || state.metadata_dispatch.is_some()
            || state.files_released
            || state.client_flush.is_some()
            || state.client_flushed
            || state.registry_pending
            || !state.registry_removed.is_empty()
        {
            return None;
        }
        let scope = &state.scopes[0];
        if scope.stage != Stage::Validate {
            return None;
        }
        let query = scope.query.as_ref()?;
        if !scope.dispatch_proofs.borrow().iter().any(|dispatch| dispatch.operation == "ValidateWorkspaceRelease/pre-draft" && matches!(&dispatch.request, RemovalDispatchRequest::Query(original) if original.id() == query.id())) { return None; }
        let Ok(RequestPoll::Ready(Err(error))) = query.try_poll() else {
            return None;
        };
        if error.code != minipi_api::ErrorCode::Busy
            || error.detail != "runtime ownership is contended"
        {
            return None;
        }
        let preparation = scope.preparation.clone()?;
        assert_eq!(query.id().service, preparation.token.service);
        assert_eq!(preparation.leases.len(), 1);
        assert_eq!(
            error.resource.as_deref(),
            Some(&minipi_api::identity::ResourceKey::Session(
                preparation.leases[0].session.clone()
            ))
        );
        Some(RemovalRecoveryControl {
            preparation,
            dispatches: scope.dispatch_proofs.clone(),
        })
    }

    #[cfg(test)]
    pub(in crate::ui) fn removal_driver_state_for_test(
        &self,
        cx: &gpui_kit::App,
    ) -> Option<String> {
        let state = self.workspace.workspace_teardown.as_ref()?;
        let (registry, registry_comparisons) =
            match self.saved.owner_identity.as_ref()?.registry.try_snapshot() {
                Ok(minipi_backend::workspaces::RegistryAccess::Ready(snapshot)) => {
                    let comparisons = state
                        .original_definitions
                        .iter()
                        .map(|original| {
                            (
                                original.id.clone(),
                                snapshot
                                    .workspaces
                                    .iter()
                                    .find(|current| current.id == original.id)
                                    .map(|current| {
                                        (
                                            current.id == original.id,
                                            current.project_id == original.project_id,
                                            current.name == original.name,
                                            current.session_ids == original.session_ids,
                                        )
                                    }),
                            )
                        })
                        .collect::<Vec<_>>();
                    (
                        format!("ready:{:?}", snapshot.workspaces),
                        Some(comparisons),
                    )
                }
                Ok(minipi_backend::workspaces::RegistryAccess::WouldBlock) => {
                    ("would-block".into(), None)
                }
                Err(error) => (format!("error:{error}"), None),
            };
        let authority = format!(
            "registry={registry} original_definitions={:?} current_metadata={:?} original_files={:?} ui={:?}",
            state.original_definitions,
            self.saved.metadata.workspaces,
            state
                .original_files
                .iter()
                .map(|original| (
                    &original.workspace,
                    original.surface.entity_id(),
                    &original.panels
                ))
                .collect::<Vec<_>>(),
            state
                .ui_captures
                .iter()
                .map(|original| (
                    &original.workspace,
                    Rc::as_ptr(&original.controller) as usize,
                    self.workspace_controller(&original.workspace)
                        .map(|current| Rc::as_ptr(&current) as usize),
                    original
                        .resources
                        .iter()
                        .map(|resource| (
                            &resource.id,
                            resource.resource.entity_id(),
                            &resource.binding,
                            self.workspace_controller(&original.workspace)
                                .map(|current| (
                                    current
                                        .borrow()
                                        .resource(&resource.id)
                                        .map(|resource| resource.entity_id()),
                                    current.borrow().opening_binding(&resource.id, cx)
                                ))
                        ))
                        .collect::<Vec<_>>()
                ))
                .collect::<Vec<_>>()
        );
        let definition_comparisons = state
            .original_definitions
            .iter()
            .map(|original| {
                let current = self.saved.metadata.workspaces.get(&original.id);
                (
                    original.id.clone(),
                    current.map(|current| {
                        (
                            current.id == original.id,
                            current.project_id == original.project_id,
                            current.name == original.name,
                            current.session_ids == original.session_ids,
                        )
                    }),
                )
            })
            .collect::<Vec<_>>();
        let retained_dispatches = state
            .scopes
            .iter()
            .map(|scope| {
                scope
                    .dispatch_proofs
                    .borrow()
                    .iter()
                    .map(RemovalDispatchProof::describe)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let file_comparisons = state
            .original_files
            .iter()
            .map(|original| {
                let current = if self.selected_workspace_key().as_ref() == Some(&original.workspace)
                {
                    self.file_ui.files_surface.as_ref()
                } else {
                    self.workspace
                        .residents
                        .get(&original.workspace)
                        .and_then(|resident| resident.files.files_surface.as_ref())
                };
                (
                    original.workspace.clone(),
                    original.surface.entity_id(),
                    current.map(|surface| surface.entity_id()),
                    original
                        .panels
                        .iter()
                        .map(|(id, entity)| {
                            (
                                id,
                                entity,
                                current.and_then(|surface| {
                                    surface.read(cx).panel(id).map(|panel| panel.entity_id())
                                }),
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        let provenance = format!(
            "metadata_definition_field_equalities(id,project,name,session_ids)={definition_comparisons:?} registry_definition_field_equalities={registry_comparisons:?} file_comparisons={file_comparisons:?} accepted_metadata_schedule(revision,before,after; NOT durable_ack)={:?} retained_original_dispatches={retained_dispatches:?}",
            state.metadata_dispatch
        );
        let effects = format!(
            "draft_pending={} draft_ready={} files_started={} files_ready={} files_released={} client_flush_revision={:?} client_flushed={} registry_pending={} registry_removed={:?} refusal_proven={} failure_eligible={}",
            state.draft_pending,
            state.draft_ready,
            state.files_started,
            state.files_ready,
            state.files_released,
            state
                .client_flush
                .as_ref()
                .map(|receipt| receipt.revision()),
            state.client_flushed,
            state.registry_pending,
            state.registry_removed,
            state.refusal_proven,
            self.removal_failure(cx).is_some()
        );
        Some(format!(
            "{authority} {effects} {provenance} target={:?} error={:?} committed={} uncertain={} cancelling={} deadline={:?} scopes={:?}",
            state.target,
            state.error,
            state.committed,
            state.effect_uncertain,
            state.cancelling,
            state.deadline,
            state
                .scopes
                .iter()
                .map(|scope| (
                    scope.acquire.workspace(),
                    scope.stage as u8,
                    scope
                        .command
                        .as_ref()
                        .map(|request| (request.id(), request.try_poll())),
                    scope
                        .query
                        .as_ref()
                        .map(|request| (request.id(), request.try_poll())),
                    &scope.preparation
                ))
                .collect::<Vec<_>>()
        ))
    }

    #[cfg(test)]
    pub(in crate::ui) fn removal_preparations(&self) -> Vec<ReleasePreparation> {
        self.workspace
            .workspace_teardown
            .as_ref()
            .map(|state| {
                state
                    .scopes
                    .iter()
                    .filter_map(|scope| scope.preparation.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(in crate::ui) fn removal_capture_matches_for_test(&self, cx: &gpui_kit::App) -> bool {
        self.workspace
            .workspace_teardown
            .as_ref()
            .is_some_and(|state| self.removal_capture_current(state, cx).is_some())
    }

    #[cfg(test)]
    pub(in crate::ui) fn removal_original_epoch_for_test(&self, id: &SessionId) -> Option<u64> {
        self.workspace
            .workspace_teardown
            .as_ref()?
            .ui_captures
            .iter()
            .flat_map(|capture| &capture.resources)
            .find(|capture| &capture.id == id)?
            .binding
            .as_ref()
            .map(|binding| binding.0)
    }

    #[cfg(test)]
    pub(in crate::ui) fn removal_deadline(&self) -> Option<Instant> {
        self.workspace
            .workspace_teardown
            .as_ref()
            .and_then(|state| state.deadline)
    }

    pub(in crate::ui) fn decide_removal_failure(
        &mut self,
        key: &RemovalFailureKey,
        retry: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.removal_failure(cx).as_ref() != Some(key) {
            return false;
        }
        let state = self
            .workspace
            .workspace_teardown
            .as_mut()
            .expect("captured refusal");
        if retry
            && state
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return false;
        }
        state.retry_after_cancel = retry;
        state.cancelling = true;
        state.error = None;
        cx.notify();
        true
    }

    pub(in crate::ui) fn removal_file_decision(
        &self,
        cx: &gpui_kit::App,
    ) -> Option<RemovalFileDecisionKey> {
        let state = self.workspace.workspace_teardown.as_ref()?;
        if state.committed || state.cancelling {
            return None;
        }
        state.file_owners.iter().find_map(|(workspace, surface)| {
            let mounted = if self.selected_workspace_key().as_ref() == Some(workspace) {
                self.file_ui.files_surface.as_ref()
            } else {
                self.workspace
                    .residents
                    .get(workspace)
                    .and_then(|resident| resident.files.files_surface.as_ref())
            };
            if mounted.is_none_or(|mounted| mounted.entity_id() != surface.entity_id()) {
                return None;
            }
            let file = surface.read(cx).next_batch_close(cx)?;
            if surface.read(cx).close_write_pending(&file, cx) {
                return None;
            }
            let editor_revision = surface
                .read(cx)
                .editor_revisions(cx)
                .into_iter()
                .find(|(id, _)| *id == file)?
                .1;
            Some(RemovalFileDecisionKey {
                workspace: workspace.clone(),
                file,
                editor_revision,
                operation_revision: state.revision,
                surface: surface.entity_id(),
            })
        })
    }

    pub(in crate::ui) fn decide_workspace_removal_file(
        &mut self,
        key: &RemovalFileDecisionKey,
        decision: crate::files::CloseDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.removal_file_decision(cx).as_ref() != Some(key) {
            return false;
        }
        let state = self
            .workspace
            .workspace_teardown
            .as_mut()
            .expect("matching removal");
        let surface = state
            .file_owners
            .iter()
            .find(|(workspace, _)| *workspace == key.workspace)
            .expect("matching file owner")
            .1
            .clone();
        let result = surface.update(cx, |surface, cx| {
            surface.resolve_close(&key.file, decision, window, cx)
        });
        if result == crate::ui::files::CloseRequest::Cancelled {
            state.cancelling = true;
        }
        let accepted = matches!(
            result,
            crate::ui::files::CloseRequest::Ready
                | crate::ui::files::CloseRequest::Deferred
                | crate::ui::files::CloseRequest::Cancelled
        );
        if !accepted {
            self.shell
                .push_banner(format!("File close was refused: {result:?}"));
        }
        cx.notify();
        accepted
    }

    pub(in crate::ui) fn decide_workspace_removal(
        &mut self,
        key: &RemovalDecisionKey,
        confirm: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if confirm
            && self
                .workspace
                .workspace_teardown
                .as_ref()
                .is_none_or(|state| self.removal_capture_current(state, cx).is_none())
        {
            return false;
        }
        let Some(state) = self.workspace.workspace_teardown.as_mut() else {
            return false;
        };
        if state.committed
            || state.effect_uncertain
            || state.decisions.first() != Some(key)
            || state.revision != key.revision
        {
            return false;
        }
        if confirm {
            state.approved_decisions.push(state.decisions.remove(0));
            if state.refusal_proven {
                state.error = None;
                state.refusal_proven = false;
            }
        } else {
            state.cancelling = true;
        }
        cx.notify();
        true
    }

    pub(in crate::ui) fn cancel_retained_workspace_removal(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.workspace.workspace_teardown.as_mut()
            && !state.committed
            && !state.effect_uncertain
        {
            state.cancelling = true;
            state.error = None;
            cx.notify();
        }
    }

    pub(in crate::ui) fn advance_workspace_removal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut state) = self.workspace.workspace_teardown.take() else {
            return false;
        };
        let proving_refusal = state
            .scopes
            .iter()
            .any(|scope| scope.stage == Stage::CommitRefusalProof);
        if state.registry_pending
            || (state.error.is_some() && !state.cancelling && !proving_refusal)
        {
            self.workspace.workspace_teardown = Some(state);
            return false;
        }
        let owner = self
            .saved
            .backend_owner
            .clone()
            .expect("removal owner retained");
        if !std::sync::Arc::ptr_eq(&owner, &state.original_owner) {
            state
                .error
                .get_or_insert("Original removal owner was replaced".into());
            self.workspace.workspace_teardown = Some(state);
            return false;
        }
        let result = (|| -> Result<bool, String> {
            let mut owner = match owner.try_lock() {
                Ok(owner) => owner,
                Err(std::sync::TryLockError::WouldBlock) => {
                    if !state.scopes_captured && Instant::now() >= state.acquisition_deadline {
                        return Err("Workspace removal acquisition deadline exceeded".into());
                    }
                    return Ok(false);
                }
                Err(std::sync::TryLockError::Poisoned(_)) => {
                    return Err("Backend owner lock failed".into());
                }
            };
            if !state.scopes_captured {
                if Instant::now() >= state.acquisition_deadline {
                    return Err("Workspace removal acquisition deadline exceeded".into());
                }
                let registry = &self
                    .saved
                    .owner_identity
                    .as_ref()
                    .expect("original owner identity")
                    .registry;
                let minipi_backend::workspaces::RegistryAccess::Ready(baseline) = registry
                    .try_snapshot_with_revision()
                    .map_err(|error| error.to_string())?
                else {
                    return Ok(false);
                };
                for original in &state.original_definitions {
                    let actual = baseline
                        .1
                        .workspaces
                        .iter()
                        .find(|definition| definition.id == original.id)
                        .ok_or_else(|| "Original registry workspace disappeared".to_string())?;
                    if actual.project_id != original.project_id || actual.name != original.name {
                        return Err("Original registry/GUI structural identity differs".into());
                    }
                    if !baseline
                        .1
                        .projects
                        .iter()
                        .any(|project| project.id == actual.project_id)
                    {
                        return Err("Original registry owning project is absent".into());
                    }
                }
                state.original_registry = Some(baseline);
                state.scopes = owner
                    .workspace_tokens()
                    .into_iter()
                    .filter(|token| state.affected.contains(&token.workspace().workspace))
                    .map(|acquire| Scope {
                        acquire,
                        handle: None,
                        preparation: None,
                        command: None,
                        query: None,
                        stage: Stage::Acquire,
                        retry_proof: None,
                        #[cfg(test)]
                        dispatch_proofs: Rc::new(RefCell::new(Vec::new())),
                    })
                    .collect();
                state.scopes_captured = true;
                if state.scopes.iter().any(|scope| {
                    scope.acquire.workspace().backend
                        != self
                            .saved
                            .owner_identity
                            .as_ref()
                            .expect("original identity")
                            .backend_id
                }) {
                    return Err("Original workspace backend identity differs".into());
                }
            }
            for scope in &mut state.scopes {
                if scope.stage == Stage::Acquire {
                    match owner
                        .poll_workspace(&scope.acquire)
                        .map_err(|error| error.to_string())?
                    {
                        WorkspaceAcquirePoll::Pending => continue,
                        WorkspaceAcquirePoll::Failed(_) if state.cancelling => {
                            scope.stage = Stage::Cancelled;
                            continue;
                        }
                        WorkspaceAcquirePoll::Failed(error) => return Err(error.to_string()),
                        WorkspaceAcquirePoll::Ready { handle, .. } => {
                            let admission_deadline =
                                *state.preparation_deadline.get_or_insert_with(|| {
                                    let new_budget = Instant::now()
                                        + minipi_api::requests::PREPARATION_ADMISSION_BUDGET;
                                    state
                                        .deadline
                                        .map_or(new_budget, |existing| existing.min(new_budget))
                                });
                            scope.command = Some(
                                handle
                                    .command(Command::PrepareWorkspaceReleaseBy {
                                        workspace: scope.acquire.workspace().clone(),
                                        admission_deadline,
                                    })
                                    .map_err(|error| error.to_string())?,
                            );
                            scope.handle = Some(handle);
                            #[cfg(test)]
                            trace_removal_command(scope, "PrepareWorkspaceReleaseBy");
                            scope.stage = Stage::Prepare;
                        }
                    }
                }
                if state.cancelling
                    && scope.stage == Stage::Prepare
                    && let (Some(handle), Some(request)) = (&scope.handle, &scope.command)
                {
                    // Preserve late original completion/token if execution
                    // already won; only Queued cancellation has no effects.
                    let _ = handle.cancel(request.id());
                }
                if scope.stage == Stage::Prepare
                    && let Some(result) =
                        match poll_command(scope.command.as_ref().expect("original prepare")) {
                            Ok(result) => result,
                            Err(_) if state.cancelling => {
                                scope.stage = Stage::Cancelled;
                                None
                            }
                            Err(error) => return Err(error),
                        }
                {
                    let CommandResult::Prepared(preparation) = result else {
                        return Err("Unexpected release preparation result".into());
                    };
                    if preparation.token.service
                        != scope.handle.as_ref().expect("scoped handle").identity()
                    {
                        return Err("Release preparation service changed".into());
                    }
                    // Own the actual token before checking UI authority. A
                    // stale UI capture must still be able to cancel this
                    // preparation's logical guards through its original service.
                    scope.preparation = Some(preparation.clone());
                    scope.stage = Stage::Decide;
                    let (revision, original) = state
                        .original_registry
                        .as_ref()
                        .ok_or_else(|| "Original registry authority absent".to_string())?;
                    let registry_key = self
                        .saved
                        .owner_identity
                        .as_ref()
                        .expect("original owner identity")
                        .registry
                        .key();
                    if preparation.registry.backend_id != registry_key.backend_id
                        || preparation.registry.generation != registry_key.generation
                        || preparation.registry.revision != *revision
                        || preparation.registry.projects.len() != original.projects.len()
                        || preparation.registry.workspaces.len() != original.workspaces.len()
                        || original.projects.iter().any(|project| {
                            preparation.registry.projects.get(&project.id) != Some(project)
                        })
                        || original.workspaces.iter().any(|definition| {
                            preparation.registry.workspaces.get(&definition.id) != Some(definition)
                        })
                    {
                        return Err(
                            "Preparation registry witness differs from original intent".into()
                        );
                    }
                    let mut members = std::collections::HashSet::new();
                    let mut leased_members = std::collections::HashSet::new();
                    if preparation.token.sequence == 0
                        || preparation.token.revision != preparation.token.sequence
                        || preparation.leases.iter().any(|lease| {
                            lease.service != preparation.token.service
                                || lease.session.workspace != *scope.acquire.workspace()
                                || !leased_members.insert(lease.session.clone())
                        })
                    {
                        return Err("Preparation token or leased membership differs".into());
                    }
                    for opening in &preparation.openings {
                        if opening.session.workspace != *scope.acquire.workspace()
                            || !members.insert(opening.session.clone())
                            || opening.lease.as_ref().is_some_and(|lease| {
                                lease.session != opening.session
                                    || lease.service != preparation.token.service
                                    || !preparation.leases.contains(lease)
                            })
                        {
                            return Err("Preparation opening membership or lease differs".into());
                        }
                    }
                    if preparation.leases.iter().any(|lease| {
                        !preparation
                            .openings
                            .iter()
                            .any(|opening| opening.lease.as_ref() == Some(lease))
                    }) {
                        return Err("Preparation omitted an original leased member".into());
                    }
                    if let Some(capture) = state
                        .ui_captures
                        .iter_mut()
                        .find(|capture| &capture.workspace == scope.acquire.workspace())
                    {
                        if preparation.openings.len() != capture.resources.len() {
                            return Err("Preparation retained membership changed".into());
                        }
                        let mut expected = Vec::new();
                        for original in &capture.resources {
                            let opening = preparation
                                .openings
                                .iter()
                                .find(|opening| opening.session.session == original.id)
                                .ok_or_else(|| {
                                    "Preparation omitted original UI member".to_string()
                                })?;
                            let before = opening.before.map(|epoch| (epoch, opening.lease.clone()));
                            if !original.binding_observed || before != original.binding {
                                return Err(
                                    "Preparation before witness differs from original UI opening"
                                        .into(),
                                );
                            }
                            expected
                                .push(opening.after.map(|epoch| (epoch, opening.lease.clone())));
                        }
                        for (original, after) in capture.resources.iter_mut().zip(expected) {
                            original.expected_binding = Some(after);
                        }
                    }
                    if let Some(controller) = self.workspace_controller(scope.acquire.workspace()) {
                        for id in controller.borrow().open_ids() {
                            if controller
                                .borrow()
                                .resource(&id)
                                .is_some_and(|resource| resource.read(cx).has_active_work())
                            {
                                state.decisions.push(RemovalDecisionKey {
                                    workspace: scope.acquire.workspace().clone(),
                                    service: preparation.token.service.clone(),
                                    preparation: preparation.token.clone(),
                                    lease: preparation
                                        .leases
                                        .iter()
                                        .find(|lease| lease.session.session == id)
                                        .cloned(),
                                    session: id,
                                    revision: state.revision,
                                });
                            }
                        }
                    }
                    scope.preparation = Some(preparation);
                    scope.stage = Stage::Decide;
                    scope.command = None;
                }
            }
            if state
                .scopes
                .iter()
                .any(|scope| matches!(scope.stage, Stage::Acquire | Stage::Prepare))
            {
                return Ok(false);
            }
            if state
                .file_owners
                .iter()
                .any(|(_, surface)| surface.read(cx).close_batch_cancelled(cx))
            {
                state.cancelling = true;
            }
            if state.cancelling {
                for (_, surface) in &state.file_owners {
                    surface.update(cx, |surface, cx| surface.cancel_close_batch(window, cx));
                }
                for scope in &mut state.scopes {
                    if scope.stage == Stage::Cancelled {
                        continue;
                    }
                    // Keep each original pre-effect request until its actual
                    // completion settles; cancellation must not replace it.
                    if scope.stage != Stage::Cancel {
                        if scope.command.as_ref().is_some_and(|request| {
                            !matches!(request.try_poll(), Ok(RequestPoll::Ready(_)))
                        }) || scope.query.as_ref().is_some_and(|request| {
                            !matches!(request.try_poll(), Ok(RequestPoll::Ready(_)))
                        }) {
                            continue;
                        }
                        if state.retry_after_cancel {
                            if scope.retry_proof.is_none() {
                                scope.retry_proof = Some(
                                    scope
                                        .handle
                                        .as_ref()
                                        .expect("original handle")
                                        .query(Query::ValidateWorkspaceRelease {
                                            token: scope
                                                .preparation
                                                .as_ref()
                                                .expect("original preparation")
                                                .token
                                                .clone(),
                                        })
                                        .map_err(|error| error.to_string())?,
                                );
                            }
                            match poll_query(scope.retry_proof.as_ref().expect("fresh retry proof"))
                            {
                                Ok(None) => continue,
                                Ok(Some(QueryResult::ReleaseValidated(proof)))
                                    if scope.preparation.as_ref().is_some_and(|original| {
                                        original.token == proof.token
                                            && original.leases == proof.leases
                                            && original.openings == proof.openings
                                            && original.registry == proof.registry
                                    }) => {}
                                _ => {
                                    state.retry_after_cancel = false;
                                    state.error = Some("Original removal capture validation did not establish readiness; no fresh removal was started".into());
                                }
                            }
                        }
                    }
                    let token = scope
                        .preparation
                        .as_ref()
                        .expect("prepared cancellation")
                        .token
                        .clone();
                    if scope.stage != Stage::Cancel {
                        scope.command = Some(
                            scope
                                .handle
                                .as_ref()
                                .expect("captured handle")
                                .command(Command::CancelWorkspaceRelease { token })
                                .map_err(|error| error.to_string())?,
                        );
                        scope.stage = Stage::Cancel;
                        #[cfg(test)]
                        trace_removal_command(scope, "CancelWorkspaceRelease");
                    }
                    let result =
                        match poll_command(scope.command.as_ref().expect("original cancel")) {
                            Ok(result) => result,
                            Err(error) => {
                                state.effect_uncertain = true;
                                state.cancelling = false;
                                return Err(error);
                            }
                        };
                    if let Some(result) = result {
                        if !matches!(result, CommandResult::Applied { .. }) {
                            return Err("Unexpected cancellation result".into());
                        }
                        scope.stage = Stage::Cancelled;
                    }
                }
                return Ok(state
                    .scopes
                    .iter()
                    .all(|scope| scope.stage == Stage::Cancelled));
            }
            if !state.files_started {
                if let Some(key) = self.selected_workspace_key()
                    && state.affected.contains(&key.workspace)
                    && let Some(surface) = self.file_ui.files_surface.clone()
                {
                    state.file_owners.push((key, surface));
                }
                for (key, resident) in &self.workspace.residents {
                    if state.affected.contains(&key.workspace)
                        && let Some(surface) = resident.files.files_surface.clone()
                    {
                        state.file_owners.push((key.clone(), surface));
                    }
                }
                for (_, surface) in &state.file_owners {
                    surface.update(cx, |surface, cx| surface.begin_close_batch(cx));
                }
                state.files_started = true;
            }
            for (_, surface) in &state.file_owners {
                while let Some(file) = surface.read(cx).next_batch_close(cx) {
                    if surface.read(cx).has_pending_close_decision(&file, cx) {
                        return Ok(false);
                    }
                    if surface.update(cx, |surface, cx| surface.request_close(&file, window, cx))
                        != crate::ui::files::CloseRequest::Ready
                    {
                        return Ok(false);
                    }
                }
            }
            state.files_ready = true;
            if !state.decisions.is_empty() {
                return Ok(false);
            }
            for scope in &mut state.scopes {
                let handle = scope.handle.as_ref().expect("scoped handle");
                let preparation = scope.preparation.as_ref().expect("prepared capture");
                if scope.stage == Stage::Decide {
                    scope.command = Some(
                        handle
                            .command(Command::ApproveWorkspaceRelease {
                                token: preparation.token.clone(),
                                leases: preparation.leases.clone(),
                            })
                            .map_err(|error| error.to_string())?,
                    );
                    scope.stage = Stage::Approve;
                    #[cfg(test)]
                    trace_removal_command(scope, "ApproveWorkspaceRelease");
                }
                if scope.stage == Stage::Approve
                    && let Some(result) =
                        poll_command(scope.command.as_ref().expect("original approve"))?
                {
                    if !matches!(result, CommandResult::Applied { .. }) {
                        return Err("Unexpected approval result".into());
                    }
                    scope.query = Some(
                        handle
                            .query(Query::ValidateWorkspaceRelease {
                                token: preparation.token.clone(),
                            })
                            .map_err(|error| error.to_string())?,
                    );
                    scope.stage = Stage::Validate;
                    #[cfg(test)]
                    trace_removal_query(scope, "ValidateWorkspaceRelease/pre-draft");
                }
                if scope.stage == Stage::Validate
                    && let Some(query) = scope.query.as_ref()
                    && let Some(result) = poll_query(query)?
                {
                    let QueryResult::ReleaseValidated(validated) = result else {
                        return Err("Unexpected validation result".into());
                    };
                    if validated.token != preparation.token
                        || validated.leases != preparation.leases
                        || validated.openings != preparation.openings
                        || validated.registry != preparation.registry
                    {
                        return Err("Release capture changed".into());
                    }
                    scope.query = None;
                }
            }
            if state
                .scopes
                .iter()
                .any(|scope| scope.stage != Stage::Validate || scope.query.is_some())
                && !state.committed
            {
                return Ok(false);
            }
            if !state.committed {
                if state.draft_pending {
                    return Ok(false);
                }
                if !state.draft_ready {
                    state
                        .deadline
                        .get_or_insert_with(|| Instant::now() + Duration::from_secs(7));
                    let surfaces = self
                        .file_ui
                        .files_surface
                        .iter()
                        .filter(|_| {
                            self.saved
                                .metadata
                                .active_workspace
                                .as_ref()
                                .is_some_and(|id| state.affected.contains(id))
                        })
                        .cloned()
                        .chain(
                            self.workspace
                                .residents
                                .iter()
                                .filter(|(key, _)| state.affected.contains(&key.workspace))
                                .filter_map(|(_, resident)| resident.files.files_surface.clone()),
                        )
                        .collect::<Vec<_>>();
                    let mut drafts = Vec::new();
                    for surface in surfaces {
                        drafts.extend(surface.read(cx).snapshot_drafts(cx)?);
                        state.drafts.push(DraftCapture {
                            surface: surface.clone(),
                            revisions: surface.read(cx).editor_revisions(cx),
                        });
                    }
                    let store = self.saved.draft_store.clone();
                    let revision = state.revision;
                    let weak = cx.weak_entity();
                    cx.spawn_in(window, async move |_, cx| {
                        let result = cx
                            .background_executor()
                            .spawn(async move {
                                for draft in &drafts {
                                    store.save(draft).map_err(|error| error.to_string())?;
                                }
                                Ok::<_, String>(())
                            })
                            .await;
                        let _ = weak.update_in(cx, |view, _, cx| {
                            if let Some(state) =
                                view.workspace.workspace_teardown.as_mut().filter(|state| {
                                    state.revision == revision
                                        && !state.cancelling
                                        && !state.committed
                                })
                            {
                                state.draft_pending = false;
                                match result {
                                    Ok(()) => {
                                        state.draft_ready = true;
                                        for scope in &mut state.scopes {
                                            match scope
                                                .handle
                                                .as_ref()
                                                .expect("captured handle")
                                                .query(Query::ValidateWorkspaceRelease {
                                                    token: scope
                                                        .preparation
                                                        .as_ref()
                                                        .expect("capture")
                                                        .token
                                                        .clone(),
                                                }) {
                                                Ok(query) => {
                                                    scope.query = Some(query);
                                                    #[cfg(test)]
                                                    trace_removal_query(
                                                        scope,
                                                        "ValidateWorkspaceRelease/post-draft",
                                                    );
                                                }
                                                Err(error) => {
                                                    state.error = Some(error.to_string());
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    Err(error) => state.error = Some(error),
                                }
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                    state.draft_pending = true;
                    return Ok(false);
                }
                if Instant::now() >= state.deadline.expect("draft finalization deadline") {
                    return Err(
                        "Workspace draft finalization deadline exceeded; resources retained".into(),
                    );
                }
                for capture in &state.drafts {
                    capture
                        .surface
                        .read(cx)
                        .validate_draft_capture(&capture.revisions, cx)?;
                }
                for (_, surface) in &state.file_owners {
                    surface
                        .read(cx)
                        .validate_close_batch(cx)
                        .map_err(|files| format!("File close approvals changed: {files:?}"))?;
                }
                let mut candidate = self.saved.metadata.clone();
                self.capture_all_workspace_snapshots(&mut candidate, cx)?;
                #[cfg(test)]
                let metadata_before_dispatch =
                    self.saved.metadata.workspaces.values().cloned().collect();
                self.schedule_retained_workspace_snapshots(&candidate)?;
                self.saved
                    .persistence
                    .as_mut()
                    .ok_or_else(|| "GUI persistence unavailable".to_owned())?
                    .schedule(candidate.clone())?;
                self.saved.metadata = candidate;
                #[cfg(test)]
                {
                    state.metadata_dispatch = Some((
                        state.revision,
                        metadata_before_dispatch,
                        self.saved.metadata.workspaces.values().cloned().collect(),
                    ));
                }
                state.committed = true;
                for scope in &mut state.scopes {
                    scope.command = Some(
                        scope
                            .handle
                            .as_ref()
                            .expect("scoped handle")
                            .command(Command::CommitWorkspaceRelease {
                                token: scope.preparation.as_ref().expect("capture").token.clone(),
                            })
                            .map_err(|error| error.to_string())?,
                    );
                    scope.stage = Stage::Commit;
                    #[cfg(test)]
                    trace_removal_command(scope, "CommitWorkspaceRelease");
                }
            }
            let deadline = state.deadline.expect("one finalization deadline");
            for scope in &mut state.scopes {
                if scope.stage == Stage::Commit {
                    let result =
                        match poll_command(scope.command.as_ref().expect("original commit")) {
                            Ok(result) => result,
                            Err(error) => {
                                // A terminal refusal alone proves nothing about
                                // effects. Own exactly one fresh same-source proof;
                                // never re-submit the original failed commitment.
                                state.error.get_or_insert(error);
                                scope.query = Some(
                                    scope
                                        .handle
                                        .as_ref()
                                        .expect("handle")
                                        .query(Query::ValidateWorkspaceRelease {
                                            token: scope
                                                .preparation
                                                .as_ref()
                                                .expect("capture")
                                                .token
                                                .clone(),
                                        })
                                        .map_err(|error| error.to_string())?,
                                );
                                #[cfg(test)]
                                trace_removal_query(
                                    scope,
                                    "ValidateWorkspaceRelease/CommitRefusalProof",
                                );
                                scope.stage = Stage::CommitRefusalProof;
                                None
                            }
                        };
                    if let Some(result) = result {
                        if !matches!(result, CommandResult::Applied { .. }) {
                            return Err("Unexpected commitment result".into());
                        }
                        scope.query = Some(
                            scope
                                .handle
                                .as_ref()
                                .expect("handle")
                                .query(Query::WorkspaceReleaseProgress {
                                    token: scope
                                        .preparation
                                        .as_ref()
                                        .expect("capture")
                                        .token
                                        .clone(),
                                })
                                .map_err(|error| error.to_string())?,
                        );
                        scope.stage = Stage::Progress;
                    }
                }
                if scope.stage == Stage::CommitRefusalProof
                    && let Some(result) =
                        poll_query(scope.query.as_ref().expect("original refusal proof"))?
                {
                    let QueryResult::ReleaseValidated(validated) = result else {
                        return Err("Unexpected commitment refusal proof".into());
                    };
                    let preparation = scope.preparation.as_ref().expect("capture");
                    if validated.token != preparation.token
                        || validated.leases != preparation.leases
                        || validated.openings != preparation.openings
                    {
                        return Err("Commitment refusal proof changed its exact capture".into());
                    }
                    if validated.registry != preparation.registry {
                        return Err("Commitment refusal registry authority changed".into());
                    }
                    scope.query = None;
                    scope.stage = Stage::CommitRefused;
                }
                if scope.stage == Stage::Progress
                    && let Some(result) =
                        poll_query(scope.query.as_ref().expect("actual progress"))?
                {
                    let QueryResult::ReleaseProgress(progress) = result else {
                        return Err("Unexpected release progress".into());
                    };
                    if !progress.failures.is_empty() {
                        return Err(format!(
                            "Exact release not established for {}: {progress:?}",
                            scope.acquire.workspace().workspace
                        ));
                    }
                    if !progress.pending.is_empty() {
                        scope.query = Some(
                            scope
                                .handle
                                .as_ref()
                                .expect("handle")
                                .query(Query::WorkspaceReleaseProgress {
                                    token: scope
                                        .preparation
                                        .as_ref()
                                        .expect("capture")
                                        .token
                                        .clone(),
                                })
                                .map_err(|error| error.to_string())?,
                        );
                        continue;
                    }
                    let leases = &scope.preparation.as_ref().expect("capture").leases;
                    if progress.released.len() != leases.len()
                        || leases
                            .iter()
                            .any(|lease| !progress.released.contains(lease))
                    {
                        return Err("Released leases disagree with prepared capture".into());
                    }
                    owner
                        .begin_workspace_retirement(&scope.acquire, deadline)
                        .map_err(|error| error.to_string())?;
                    scope.stage = Stage::Retire;
                }
                if scope.stage == Stage::Retire {
                    match owner
                        .poll_workspace_retirement(&scope.acquire)
                        .map_err(|error| error.to_string())?
                    {
                        OwnerShutdownPoll::Pending => {}
                        OwnerShutdownPoll::Failed(error) => return Err(error.to_string()),
                        OwnerShutdownPoll::Complete => scope.stage = Stage::Complete,
                    }
                }
            }
            if !state.scopes.is_empty()
                && state
                    .scopes
                    .iter()
                    .all(|scope| scope.stage == Stage::CommitRefused)
            {
                let revision = self
                    .workspace
                    .workspace_switch_generation
                    .checked_add(1)
                    .ok_or_else(|| "Removal refusal decision identity exhausted".to_owned())?;
                self.workspace.workspace_switch_generation = revision;
                state.revision = revision;
                state.committed = false;
                state.refusal_proven = true;
                state.decisions = std::mem::take(&mut state.approved_decisions);
                for decision in &mut state.decisions {
                    decision.revision = revision;
                }
                for scope in &mut state.scopes {
                    scope.stage = Stage::Decide;
                }
                // Preserve the original refusal and deadline. Only a fresh
                // scoped pointer decision or explicit removal gesture resumes.
                return Ok(false);
            }
            if state
                .scopes
                .iter()
                .any(|scope| scope.stage != Stage::Complete)
            {
                if Instant::now() >= deadline {
                    return Err(
                        "Workspace removal finalization deadline exceeded; owners retained".into(),
                    );
                }
                return Ok(false);
            }
            if !state.files_released {
                for capture in &state.drafts {
                    capture.surface.update(cx, |surface, cx| {
                        surface.release_captured_drafts(&capture.revisions, window, cx)
                    })?;
                }
                state.files_released = true;
            }
            if Instant::now() >= deadline {
                return Err(
                    "Workspace removal deadline exceeded; backend definitions retained".into(),
                );
            }
            if !state.client_flushed {
                if state.client_flush.is_none() {
                    let backend_id = owner.backend_id().clone();
                    let writer = self.saved.client_preferences.as_mut().ok_or_else(|| {
                        "Activated client writer unavailable; backend definitions retained"
                            .to_owned()
                    })?;
                    let (registry_revision, original) = state
                        .original_registry
                        .as_ref()
                        .ok_or_else(|| "Original registry authority absent".to_string())?;
                    let key = &state.original_registry_key;
                    let authority = minipi_api::commands::CapturedRegistryAuthority {
                        backend_id: key.backend_id.clone(),
                        generation: key.generation.clone(),
                        revision: *registry_revision,
                        projects: original
                            .projects
                            .iter()
                            .map(|row| (row.id.clone(), row.clone()))
                            .collect(),
                        workspaces: original
                            .workspaces
                            .iter()
                            .map(|row| (row.id.clone(), row.clone()))
                            .collect(),
                    };
                    state.client_flush = Some(writer.schedule_captured_workspace_removal(
                        minipi_backend::persistence::CapturedClientWorkspaceRemoval::new(
                            minipi_backend::persistence::ClientWorkspaceRemoval {
                                backend_id,
                                workspaces: state.affected.clone(),
                                projects: match &state.target {
                                    RemovalTarget::Project(id) => vec![id.clone()],
                                    _ => Vec::new(),
                                },
                            },
                            authority,
                            deadline,
                        ),
                    )?);
                }
                match state
                    .client_flush
                    .as_mut()
                    .expect("original flush receipt")
                    .try_poll()
                {
                    None => return Ok(false),
                    Some(Err(error)) => {
                        state.effect_uncertain |= state
                            .client_flush
                            .as_ref()
                            .expect("original removal receipt")
                            .effect_uncertain();
                        return Err(error);
                    }
                    Some(Ok(_)) => state.client_flushed = true,
                }
            }
            let registry = owner.registry();
            let revision = state.revision;
            let (original_revision, original) = state
                .original_registry
                .as_ref()
                .ok_or_else(|| "Original registry authority absent".to_string())?;
            let key = &state.original_registry_key;
            let removal = minipi_backend::workspaces::CapturedRegistryRemoval {
                authority: minipi_api::commands::CapturedRegistryAuthority {
                    backend_id: key.backend_id.clone(),
                    generation: key.generation.clone(),
                    revision: *original_revision,
                    projects: original
                        .projects
                        .iter()
                        .map(|row| (row.id.clone(), row.clone()))
                        .collect(),
                    workspaces: original
                        .workspaces
                        .iter()
                        .map(|row| (row.id.clone(), row.clone()))
                        .collect(),
                },
                workspaces: state.affected.clone(),
                project: match &state.target {
                    RemovalTarget::Project(id) => Some(id.clone()),
                    _ => None,
                },
                deadline,
            };
            let weak = cx.weak_entity();
            cx.spawn_in(window, async move |_, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { registry.remove_captured(removal) })
                    .await;
                let _ = weak.update_in(cx, |view, _, cx| {
                    if !view
                        .workspace
                        .workspace_teardown
                        .as_ref()
                        .is_some_and(|state| state.revision == revision)
                    {
                        return;
                    }
                    let mut state = view
                        .workspace
                        .workspace_teardown
                        .take()
                        .expect("original removal");
                    state.registry_pending = false;
                    let result = match result {
                        Ok(receipt) => {
                            state.registry_removed =
                                receipt.removed.iter().map(|row| row.id.clone()).collect();
                            state.registry_receipt = Some(receipt.clone());
                            view.settle_captured_registry_removal(&state, &receipt, cx)
                        }
                        Err(failure) => {
                            state.effect_uncertain |= failure.effect_uncertain;
                            Err(failure.error.to_string())
                        }
                    };
                    match result {
                        Ok(()) => {
                            view.workspace.catalog_pending = false;
                        }
                        Err(error) => {
                            let message = format!(
                                "Workspace removal {}: {error}",
                                if state.effect_uncertain {
                                    "outcome is uncertain"
                                } else {
                                    "is partial"
                                }
                            );
                            state.error.get_or_insert(error);
                            view.workspace.workspace_teardown = Some(state);
                            view.shell.push_banner(message);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            state.registry_pending = true;
            Ok(false)
        })();
        match result {
            Ok(true) => {
                if state.retry_after_cancel {
                    if state
                        .deadline
                        .is_some_and(|deadline| Instant::now() >= deadline)
                    {
                        self.shell.push_banner(
                            "Removal retry deadline expired; original preparations were cancelled"
                                .into(),
                        );
                    } else {
                        let deadline = state.deadline;
                        let preparation_deadline = state.preparation_deadline;
                        let acquisition_deadline = state.acquisition_deadline;
                        if self.begin_workspace_removal(state.target.clone(), cx)
                            && let Some(fresh) = self.workspace.workspace_teardown.as_mut()
                        {
                            fresh.deadline = deadline;
                            fresh.preparation_deadline = preparation_deadline;
                            fresh.acquisition_deadline = acquisition_deadline;
                        }
                    }
                } else if let Some(error) = state.error {
                    self.shell.push_banner(error);
                }
                cx.notify();
                true
            }
            Ok(false) => {
                self.workspace.workspace_teardown = Some(state);
                true
            }
            Err(error) => {
                self.shell.push_banner(format!(
                    "Workspace removal {}: {error}",
                    if state.effect_uncertain {
                        "outcome is uncertain"
                    } else if state.committed {
                        "is partial"
                    } else {
                        "was refused"
                    }
                ));
                state.error = Some(error);
                self.workspace.workspace_teardown = Some(state);
                cx.notify();
                true
            }
        }
    }
}
