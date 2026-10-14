//! Application-owned coordination for open file editors.
//!
//! The controller owns the resource registry, the active-file identity, the
//! background dispatch for every resource, and the Save/Discard/Cancel close
//! protocol. It deliberately owns no layout: pane placement and panel removal
//! are injected [`PanelCommand`] callbacks so the later dock integration can
//! decide where a file panel lives and when it disappears.
//!
//! Background work is dispatched with a background-executor task and applied
//! back on the GPUI thread through `spawn_in`, matching the existing
//! startup/background pattern. No render path performs I/O.

#[cfg(test)]
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, Task, Window};

use crate::domain::settings::syntax::FileLanguageOverrides;
use crate::domain::workspace::{IdentityError, WorkspaceFileId, WorkspaceId};
use crate::files::{
    BatchApproval, CloseDecision, CloseRequest, ConflictDecision, FileResourceActionError,
    FileResourceState, RecreateDecision,
};
use crate::files::{FileIoExecutor, FileIoOutcome, FileIoRequest, FileOpenRequest};
use crate::files::{WorkspaceError, WorkspaceService};
use crate::persistence::{DraftStore, FileDraft};
use crate::ui::files::editor::resource::{
    CloseBegin, CloseResolve, FileEditorResource, FileEditorSignal, ResolveOutcome, SaveBegin,
};
use crate::ui::syntax::{ResourceRegistry, SyntaxAppearance};

/// How often a visible open file re-checks its on-disk fingerprint.
pub const EXTERNAL_CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// Injected pane-placement command. The dock integration supplies the body;
/// until then the controller works with no command installed.
pub type PanelCommand = Rc<dyn Fn(&WorkspaceFileId, &mut Window, &mut App)>;
pub(crate) type LanguageCommand =
    Rc<dyn Fn(&WorkspaceFileId, Option<String>, &mut Window, &mut App) -> bool>;

/// Coordinates every open file editor in one workspace.
pub struct FileEditorController {
    workspace_id: WorkspaceId,
    executor: FileIoExecutor,
    resources: BTreeMap<WorkspaceFileId, Entity<FileEditorResource>>,
    active: Option<WorkspaceFileId>,
    close_decisions: BTreeSet<WorkspaceFileId>,
    close_batch: Option<BTreeMap<WorkspaceFileId, BatchApproval>>,
    close_batch_candidates: BTreeSet<WorkspaceFileId>,
    discard_during_save: BTreeMap<WorkspaceFileId, u64>,
    batch_cancelled: bool,
    pending_opens: BTreeMap<WorkspaceFileId, u64>,
    next_open_generation: u64,
    close_cutoffs: BTreeMap<WorkspaceFileId, u64>,
    open_errors: BTreeMap<WorkspaceFileId, WorkspaceError>,
    latest_open_error: Option<WorkspaceFileId>,
    request_panel: Option<PanelCommand>,
    closed_panel: Option<PanelCommand>,
    external_check_task: Option<Task<()>>,
    closed: bool,
    draft_store: DraftStore,
    syntax_config: Option<(ResourceRegistry, SyntaxAppearance, FileLanguageOverrides)>,
    language_command: Option<LanguageCommand>,
    #[cfg(test)]
    manual_requests: Option<RefCell<Vec<FileIoRequest>>>,
    #[cfg(test)]
    external_check_loop_starts: usize,
}

impl FileEditorController {
    pub fn new(service: WorkspaceService) -> Result<Self, IdentityError> {
        let workspace_id = service.workspace_id()?;
        Ok(Self {
            workspace_id,
            executor: FileIoExecutor::new(service),
            resources: BTreeMap::new(),
            active: None,
            close_decisions: BTreeSet::new(),
            close_batch: None,
            close_batch_candidates: BTreeSet::new(),
            discard_during_save: BTreeMap::new(),
            batch_cancelled: false,
            pending_opens: BTreeMap::new(),
            next_open_generation: 0,
            close_cutoffs: BTreeMap::new(),
            open_errors: BTreeMap::new(),
            latest_open_error: None,
            request_panel: None,
            closed_panel: None,
            external_check_task: None,
            closed: false,
            draft_store: DraftStore::default_store(),
            syntax_config: None,
            language_command: None,
            #[cfg(test)]
            manual_requests: None,
            #[cfg(test)]
            external_check_loop_starts: 0,
        })
    }

    #[cfg(test)]
    pub(crate) fn new_manual(service: WorkspaceService) -> Result<Self, IdentityError> {
        let mut controller = Self::new(service)?;
        controller.manual_requests = Some(RefCell::new(Vec::new()));
        Ok(controller)
    }

    #[cfg(test)]
    pub(crate) fn take_manual_requests(&self) -> Vec<FileIoRequest> {
        std::mem::take(
            &mut *self
                .manual_requests
                .as_ref()
                .expect("manual I/O controller")
                .borrow_mut(),
        )
    }

    #[cfg(test)]
    pub(crate) fn external_check_loop_starts(&self) -> usize {
        self.external_check_loop_starts
    }

    #[cfg(test)]
    pub(crate) fn external_check_loop_running(&self) -> bool {
        self.external_check_task.is_some()
    }

    #[cfg(test)]
    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.workspace_id
    }

    #[cfg(test)]
    pub fn service(&self) -> &WorkspaceService {
        self.executor.service()
    }

    /// Installs the pane-placement and panel-release commands.
    pub fn set_panel_commands(&mut self, request_panel: PanelCommand, closed_panel: PanelCommand) {
        self.request_panel = Some(request_panel);
        self.closed_panel = Some(closed_panel);
    }

    pub fn resource(&self, file_id: &WorkspaceFileId) -> Option<&Entity<FileEditorResource>> {
        self.resources.get(file_id)
    }

    pub(crate) fn configure_syntax(
        &mut self,
        registry: ResourceRegistry,
        appearance: SyntaxAppearance,
        overrides: FileLanguageOverrides,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.syntax_config = Some((registry.clone(), appearance.clone(), overrides.clone()));
        for (id, resource) in &self.resources {
            resource.update(cx, |resource, cx| {
                resource.configure_syntax(
                    self.executor.service().root().join(id.as_path()),
                    registry.clone(),
                    appearance.clone(),
                    overrides.get(id).map(str::to_owned),
                    window,
                    cx,
                )
            });
        }
    }

    pub(crate) fn set_language_command(&mut self, command: LanguageCommand) {
        self.language_command = Some(command);
    }

    pub(crate) fn select_language(
        &mut self,
        file: &WorkspaceFileId,
        language: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || self.syntax_config.is_none() {
            return;
        }
        if let Some(command) = &self.language_command
            && !command(file, language.clone(), window, cx)
        {
            return;
        }
        let Some((registry, appearance, overrides)) = &mut self.syntax_config else {
            return;
        };
        if overrides.set(file.clone(), language.clone()).is_err() {
            return;
        }
        if let Some(resource) = self.resources.get(file) {
            resource.update(cx, |resource, cx| {
                resource.configure_syntax(
                    self.executor.service().root().join(file.as_path()),
                    registry.clone(),
                    appearance.clone(),
                    language.clone(),
                    window,
                    cx,
                )
            });
        }
    }

    fn configure_resource_syntax(
        &self,
        resource: &Entity<FileEditorResource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((registry, appearance, overrides)) = &self.syntax_config {
            resource.update(cx, |resource, cx| {
                let language = overrides.get(resource.file_id()).map(str::to_owned);
                resource.configure_syntax(
                    self.executor
                        .service()
                        .root()
                        .join(resource.file_id().as_path()),
                    registry.clone(),
                    appearance.clone(),
                    language,
                    window,
                    cx,
                );
            });
        }
    }

    pub fn set_draft_store(&mut self, store: DraftStore) {
        self.draft_store = store;
    }

    pub fn editor_revisions(&self, cx: &App) -> Vec<(WorkspaceFileId, u64)> {
        self.resources
            .iter()
            .map(|(id, resource)| (id.clone(), resource.read(cx).edit_revision()))
            .collect()
    }

    pub fn snapshot_drafts(&self, cx: &App) -> Result<Vec<FileDraft>, String> {
        if self
            .resources
            .values()
            .any(|resource| matches!(resource.read(cx).state(), FileResourceState::Saving { .. }))
        {
            return Err(
                "A file save is still running; retry the workspace switch after it finishes".into(),
            );
        }
        self.resources
            .values()
            .filter_map(|resource| resource.read(cx).snapshot_draft(cx).transpose())
            .collect()
    }

    pub fn validate_draft_capture(
        &self,
        captured: &[(WorkspaceFileId, u64)],
        cx: &App,
    ) -> Result<(), String> {
        if self.resources.len() != captured.len()
            || self.resources.values().any(|resource| {
                matches!(resource.read(cx).state(), FileResourceState::Saving { .. })
            })
            || captured.iter().any(|(file, revision)| {
                self.resources.get(file).is_none_or(|resource| {
                    let resource = resource.read(cx);
                    resource.edit_revision() != *revision
                        || matches!(resource.state(), FileResourceState::Saving { .. })
                })
            })
        {
            return Err(
                "Editor changed while drafts were saved; retry the workspace switch".into(),
            );
        }
        Ok(())
    }

    pub fn restore_drafts(
        &mut self,
        drafts: Vec<FileDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for draft in drafts {
            if draft.workspace_id != self.workspace_id {
                continue;
            }
            let id = draft.file_id.clone();
            if let Some(resource) = self.resources.get(&id) {
                // A user may have edited a tab while draft loading was in flight.
                // Never replace that live buffer with an older persisted snapshot.
                let replace = {
                    let resource = resource.read(cx);
                    !resource.is_dirty() && resource.draft_revision().is_none()
                };
                if replace {
                    resource.update(cx, |resource, cx| resource.restore_draft(draft, window, cx));
                }
                continue;
            }
            let workspace = self.workspace_id.clone();
            let resource = cx.new(|cx| FileEditorResource::new(workspace, id.clone(), cx));
            self.configure_resource_syntax(&resource, window, cx);
            resource.update(cx, |resource, cx| resource.restore_draft(draft, window, cx));
            self.resources.insert(id.clone(), resource);
            if let Some(command) = self.request_panel.clone() {
                command(&id, window, cx);
            }
        }
        cx.notify();
    }

    /// Switch-only release after durable capture and revision preflight.
    pub fn release_captured_drafts(
        &mut self,
        captured: &[(WorkspaceFileId, u64)],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.validate_draft_capture(captured, cx)?;
        self.closed = true;
        self.external_check_task.take();
        self.pending_opens.clear();
        for resource in self.resources.values() {
            resource.update(cx, |resource, _| resource.cancel_tasks());
        }
        self.resources.clear();
        self.active = None;
        cx.notify();
        Ok(())
    }

    pub fn is_open(&self, file_id: &WorkspaceFileId) -> bool {
        self.resources.contains_key(file_id)
    }

    #[cfg(test)]
    pub fn open_file_count(&self) -> usize {
        self.resources.len()
    }

    pub fn active_file(&self) -> Option<&WorkspaceFileId> {
        self.active.as_ref()
    }

    #[cfg(test)]
    pub fn open_error(&self, candidate: &WorkspaceFileId) -> Option<&WorkspaceError> {
        self.open_errors.get(candidate)
    }

    /// The most recent failed open, until another open is requested.
    pub(crate) fn latest_open_error(&self) -> Option<(&WorkspaceFileId, &WorkspaceError)> {
        let candidate = self.latest_open_error.as_ref()?;
        Some((candidate, self.open_errors.get(candidate)?))
    }

    /// Opens a file, or focuses the resource that already holds it.
    ///
    /// Returns the request token. A navigator click can pass its relative file
    /// identity here; canonicalization and any error complete asynchronously.
    pub fn open_or_focus(
        &mut self,
        relative: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        if self.closed || self.close_batch.is_some() {
            return 0;
        }
        self.next_open_generation = self
            .next_open_generation
            .checked_add(1)
            .expect("open generation exhausted");
        let generation = self.next_open_generation;
        self.pending_opens.insert(relative.clone(), generation);
        self.open_errors.remove(relative);
        self.latest_open_error = None;
        cx.notify();
        let request = FileOpenRequest {
            workspace_id: self.workspace_id.clone(),
            file_id: relative.clone(),
            generation,
        };
        self.spawn_io(FileIoRequest::ResolveOpen(request), window, cx)
            .detach();
        generation
    }

    /// Only call with a canonical identity returned by a matching resolve.
    fn open_canonical(
        &mut self,
        file_id: WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FileEditorResource> {
        if let Some(resource) = self.resources.get(&file_id).cloned() {
            self.set_active_file(Some(file_id.clone()), cx);
            resource.update(cx, |resource, cx| {
                resource.set_visible(true, cx);
                resource.set_active(true, cx);
            });
            resource.update(cx, |resource, cx| resource.focus(window, cx));
            if let Some(command) = self.request_panel.clone() {
                command(&file_id, window, cx);
            }
            return resource;
        }

        let workspace_id = self.workspace_id.clone();
        let resource = cx.new(|cx| FileEditorResource::new(workspace_id, file_id.clone(), cx));
        self.configure_resource_syntax(&resource, window, cx);
        resource.update(cx, |resource, cx| {
            resource.set_visible(true, cx);
            resource.set_active(true, cx);
        });
        self.resources.insert(file_id.clone(), resource.clone());
        self.set_active_file(Some(file_id.clone()), cx);
        self.start_load(&file_id, window, cx);
        if let Some(command) = self.request_panel.clone() {
            command(&file_id, window, cx);
        }
        resource
    }

    pub fn set_active_file(&mut self, file_id: Option<WorkspaceFileId>, cx: &mut Context<Self>) {
        if self.active == file_id {
            return;
        }
        if let Some(previous) = self.active.clone()
            && let Some(resource) = self.resources.get(&previous).cloned()
        {
            resource.update(cx, |resource, cx| resource.set_active(false, cx));
        }
        self.active = file_id.clone();
        if let Some(next) = file_id
            && let Some(resource) = self.resources.get(&next).cloned()
        {
            resource.update(cx, |resource, cx| resource.set_active(true, cx));
        }
    }

    /// Sets visibility without changing activity, for a panel that is mounted
    /// but not the displayed tab.
    pub fn set_file_visible(
        &mut self,
        file_id: &WorkspaceFileId,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return;
        };
        resource.update(cx, |resource, cx| resource.set_visible(visible, cx));
    }

    /// Routes the application save action to the active file resource only.
    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_id) = self.active.clone() else {
            return;
        };
        self.save_file(&file_id, window, cx);
    }

    pub fn save_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return;
        };
        match resource.update(cx, |resource, cx| resource.begin_save(cx)) {
            Ok(SaveBegin::Request(request)) => {
                let task = self.spawn_io(FileIoRequest::Save(request), window, cx);
                resource.update(cx, |resource, _| resource.set_save_task(task));
            }
            Ok(SaveBegin::ConflictDecisionRequired | SaveBegin::RecreateConfirmationRequired) => {}
            Ok(SaveBegin::Idle) => {}
            Err(error) => {
                resource.update(cx, |resource, cx| resource.set_action_error(error, cx));
            }
        }
    }

    /// Reloads a conflicted buffer from disk after explicit confirmation.
    pub fn reload_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        self.resolve_conflict(file_id, ConflictDecision::Reload, window, cx)
    }

    /// Overwrites the on-disk file after explicit confirmation.
    pub fn overwrite_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        self.resolve_conflict(file_id, ConflictDecision::Overwrite, window, cx)
    }

    pub fn cancel_conflict(
        &mut self,
        file_id: &WorkspaceFileId,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return Ok(());
        };
        match resource.update(cx, |resource, cx| {
            resource.resolve_conflict(ConflictDecision::Cancel, cx)
        }) {
            Ok(_) => {
                self.clear_close_decision(file_id, cx);
                if self.close_batch.is_some() {
                    self.cancel_close_batch(cx);
                }
                Ok(())
            }
            Err(error) => {
                resource.update(cx, |resource, cx| {
                    resource.set_action_error(error.clone(), cx)
                });
                Err(error)
            }
        }
    }

    /// Recreates a confirmed deleted file from the retained buffer.
    pub fn recreate_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        self.resolve_deleted(file_id, RecreateDecision::Recreate, window, cx)
    }

    pub fn cancel_recreate(
        &mut self,
        file_id: &WorkspaceFileId,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return Ok(());
        };
        match resource.update(cx, |resource, cx| {
            resource.resolve_deleted(RecreateDecision::Cancel, cx)
        }) {
            Ok(_) => {
                self.clear_close_decision(file_id, cx);
                if self.close_batch.is_some() {
                    self.cancel_close_batch(cx);
                }
                Ok(())
            }
            Err(error) => {
                resource.update(cx, |resource, cx| {
                    resource.set_action_error(error.clone(), cx)
                });
                Err(error)
            }
        }
    }

    fn resolve_conflict(
        &mut self,
        file_id: &WorkspaceFileId,
        decision: ConflictDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return Ok(());
        };
        match resource.update(cx, |resource, cx| resource.resolve_conflict(decision, cx)) {
            Ok(ResolveOutcome::Load(request)) => {
                let task = self.spawn_io(FileIoRequest::Load(request), window, cx);
                resource.update(cx, |resource, _| resource.set_load_task(task));
                Ok(())
            }
            Ok(ResolveOutcome::Save(request)) => {
                let task = self.spawn_io(FileIoRequest::Save(request), window, cx);
                resource.update(cx, |resource, _| resource.set_save_task(task));
                Ok(())
            }
            Ok(ResolveOutcome::Idle) => {
                self.clear_close_decision(file_id, cx);
                Ok(())
            }
            Err(error) => {
                resource.update(cx, |resource, cx| {
                    resource.set_action_error(error.clone(), cx)
                });
                Err(error)
            }
        }
    }

    fn resolve_deleted(
        &mut self,
        file_id: &WorkspaceFileId,
        decision: RecreateDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FileResourceActionError> {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return Ok(());
        };
        match resource.update(cx, |resource, cx| resource.resolve_deleted(decision, cx)) {
            Ok(ResolveOutcome::Save(request)) => {
                let task = self.spawn_io(FileIoRequest::Save(request), window, cx);
                resource.update(cx, |resource, _| resource.set_save_task(task));
                Ok(())
            }
            // A recreate prompt can only resolve to a write or stay as it is.
            Ok(_) => {
                self.clear_close_decision(file_id, cx);
                Ok(())
            }
            Err(error) => {
                resource.update(cx, |resource, cx| {
                    resource.set_action_error(error.clone(), cx)
                });
                Err(error)
            }
        }
    }

    /// Drops a tracked close for a file whose prompt ended without a write.
    ///
    /// Cancelling a conflict or recreate prompt clears the resource's own
    /// pending close, and this keeps the controller's tracking in step so the
    /// file stops counting as a pending close.
    fn clear_close_decision(&mut self, file_id: &WorkspaceFileId, cx: &mut Context<Self>) {
        if self.close_decisions.remove(file_id) {
            cx.notify();
        }
    }

    /// Checks one file for an external change. Must be called with the
    /// resource visible or active.
    pub fn check_external_change(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return;
        };
        let request = match resource.update(cx, |resource, _| resource.begin_stat()) {
            Ok(request) => request,
            // A write is in flight; a stat cannot change a pending save.
            Err(_) => return,
        };
        let task = self.spawn_io(FileIoRequest::Stat(request), window, cx);
        resource.update(cx, |resource, _| resource.set_stat_task(task));
    }

    /// Checks every visible open file. The bounded interval task calls this,
    /// so a hidden or closed file never triggers stat work.
    pub fn check_visible_external_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible: Vec<WorkspaceFileId> = self
            .resources
            .iter()
            .filter(|(_, resource)| resource.read(cx).is_visible())
            .map(|(file_id, _)| file_id.clone())
            .collect();
        for file_id in visible {
            self.check_external_change(&file_id, window, cx);
        }
    }

    /// Window focus hook: re-check the active and visible files.
    pub fn handle_window_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut targets: BTreeSet<WorkspaceFileId> = self
            .resources
            .iter()
            .filter(|(_, resource)| resource.read(cx).is_visible())
            .map(|(file_id, _)| file_id.clone())
            .collect();
        if let Some(active) = self.active.clone() {
            targets.insert(active);
        }
        for file_id in targets {
            self.check_external_change(&file_id, window, cx);
        }
    }

    /// Starts the bounded external-change interval.
    ///
    /// One timer task per controller; the tick is cheap and dispatch is gated
    /// on visibility, so an idle workspace performs no filesystem work. The
    /// task exits when the controller is released.
    pub fn start_external_check_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.external_check_task.is_some() {
            return;
        }
        #[cfg(test)]
        {
            self.external_check_loop_starts += 1;
        }
        let task = cx.spawn_in(window, async move |controller, cx| {
            loop {
                cx.background_executor()
                    .timer(EXTERNAL_CHECK_INTERVAL)
                    .await;
                if controller.upgrade().is_none() {
                    break;
                }
                let _ = controller.update_in(cx, |controller, window, cx| {
                    controller.check_visible_external_changes(window, cx);
                });
            }
        });
        self.external_check_task = Some(task);
    }

    /// Requests a close for one file.
    ///
    /// `Ready` means the resource was already released through the injected
    /// panel command. `Deferred` means a write is in flight; the resource then
    /// closes from the matching completion, whatever that completion reports.
    pub fn request_close(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return CloseRequest::Ready;
        };
        if self.close_batch_candidates.contains(file_id)
            && !resource.read(cx).is_dirty()
            && !resource.read(cx).status().needs_decision()
            && !matches!(resource.read(cx).state(), FileResourceState::Saving { .. })
        {
            let revision = resource.read(cx).edit_revision();
            self.close_batch
                .as_mut()
                .unwrap()
                .insert(file_id.clone(), BatchApproval::AutoClean(revision));
            return CloseRequest::Ready;
        }
        let result = match resource.update(cx, |resource, _| resource.request_close()) {
            CloseBegin::Ready => {
                self.finish_close(file_id, window, cx);
                CloseRequest::Ready
            }
            CloseBegin::DecisionRequired => {
                self.close_decisions.insert(file_id.clone());
                CloseRequest::DecisionRequired
            }
        };
        cx.notify();
        result
    }

    /// Resolves a Save/Discard/Cancel prompt for one file.
    ///
    /// Cancel leaves both the resource and any in-flight write intact.
    pub fn resolve_close(
        &mut self,
        file_id: &WorkspaceFileId,
        decision: CloseDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return CloseRequest::Ready;
        };
        let original_revision = resource.read(cx).edit_revision();
        let result = match resource.update(cx, |resource, cx| resource.resolve_close(decision, cx))
        {
            CloseResolve::Cancelled => {
                self.close_decisions.remove(file_id);
                self.discard_during_save.remove(file_id);
                self.cancel_close_batch(cx);
                CloseRequest::Cancelled
            }
            CloseResolve::Ready => {
                self.close_decisions.remove(file_id);
                if let Some(batch) = &mut self.close_batch {
                    batch.insert(
                        file_id.clone(),
                        match decision {
                            CloseDecision::Discard => BatchApproval::Discard(original_revision),
                            CloseDecision::Save => BatchApproval::Saved(original_revision),
                            CloseDecision::Cancel => unreachable!(),
                        },
                    );
                    CloseRequest::Ready
                } else {
                    self.finish_close(file_id, window, cx);
                    CloseRequest::Ready
                }
            }
            CloseResolve::Deferred => {
                self.close_decisions.insert(file_id.clone());
                if self.close_batch_candidates.contains(file_id)
                    && decision == CloseDecision::Discard
                {
                    self.discard_during_save
                        .insert(file_id.clone(), original_revision);
                }
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
                CloseRequest::Deferred
            }
            CloseResolve::DecisionRequired => {
                self.close_decisions.insert(file_id.clone());
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
                CloseRequest::DecisionRequired
            }
            CloseResolve::ConflictDecisionRequired => {
                self.close_decisions.insert(file_id.clone());
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
                CloseRequest::ConflictDecisionRequired
            }
            CloseResolve::RecreateConfirmationRequired => {
                self.close_decisions.insert(file_id.clone());
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
                CloseRequest::RecreateConfirmationRequired
            }
            CloseResolve::Save(request) => {
                self.close_decisions.insert(file_id.clone());
                self.discard_during_save.remove(file_id);
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
                let task = self.spawn_io(FileIoRequest::Save(request), window, cx);
                resource.update(cx, |resource, _| resource.set_save_task(task));
                CloseRequest::Deferred
            }
            CloseResolve::Blocked(error) => CloseRequest::Blocked(error.to_string()),
        };
        cx.notify();
        result
    }

    pub fn begin_close_batch(&mut self, cx: &mut Context<Self>) {
        self.close_batch = Some(BTreeMap::new());
        self.close_batch_candidates = self.resources.keys().cloned().collect();
        self.discard_during_save.clear();
        self.batch_cancelled = false;
        self.close_decisions.clear();
        self.pending_opens.clear();
        self.next_open_generation = self.next_open_generation.saturating_add(1);
        cx.notify();
    }

    pub fn next_batch_close(&self, cx: &App) -> Option<WorkspaceFileId> {
        self.close_batch.as_ref()?;
        self.resources.iter().find_map(|(id, resource)| {
            if !self.close_batch_candidates.contains(id) {
                return None;
            }
            let _ = resource;
            (!self.batch_close_approved(id, cx)).then(|| id.clone())
        })
    }

    pub fn batch_close_approved(&self, id: &WorkspaceFileId, cx: &App) -> bool {
        let Some(approval) = self.close_batch.as_ref().and_then(|batch| batch.get(id)) else {
            return false;
        };
        self.resources.get(id).is_some_and(|resource| {
            let resource = resource.read(cx);
            approval.valid(resource.edit_revision(), resource.state())
                && !self.close_decisions.contains(id)
        })
    }

    pub fn cancel_close_batch(&mut self, cx: &mut Context<Self>) {
        if self.close_batch.is_none() {
            return;
        }
        let candidates = self.close_batch_candidates.clone();
        self.close_batch = None;
        self.close_batch_candidates.clear();
        self.discard_during_save.clear();
        self.batch_cancelled = true;
        for id in candidates {
            self.close_decisions.remove(&id);
            if let Some(resource) = self.resources.get(&id) {
                resource.update(cx, |resource, cx| {
                    resource.resolve_close(CloseDecision::Cancel, cx);
                });
            }
        }
        cx.notify();
    }

    pub fn close_batch_cancelled(&self) -> bool {
        self.batch_cancelled
    }

    pub fn validate_close_batch(&self, cx: &App) -> Result<(), Vec<WorkspaceFileId>> {
        let Some(_) = &self.close_batch else {
            return Err(self.resources.keys().cloned().collect());
        };
        if self
            .resources
            .keys()
            .any(|id| !self.close_batch_candidates.contains(id))
        {
            return Err(self.resources.keys().cloned().collect());
        }
        let invalid = self
            .resources
            .iter()
            .filter_map(|(id, resource)| {
                if !self.close_batch_candidates.contains(id) {
                    return None;
                }
                let _ = resource;
                (!self.batch_close_approved(id, cx)).then(|| id.clone())
            })
            .collect::<Vec<_>>();
        if invalid.is_empty() {
            Ok(())
        } else {
            Err(invalid)
        }
    }

    #[cfg(test)]
    pub fn commit_close_batch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Vec<WorkspaceFileId>> {
        self.validate_close_batch(cx)?;
        let ids = self.resources.keys().cloned().collect::<Vec<_>>();
        self.close_batch = None;
        self.close_batch_candidates.clear();
        self.discard_during_save.clear();
        for id in ids {
            self.finish_close(&id, window, cx);
        }
        Ok(())
    }

    /// Open files still waiting for a close decision or an in-flight write.
    ///
    /// Workspace and application close aggregate this list before dropping
    /// the dock area.
    pub fn pending_close_files(&self, cx: &App) -> Vec<WorkspaceFileId> {
        let mut pending: BTreeSet<WorkspaceFileId> = self.close_decisions.clone();
        for (file_id, resource) in &self.resources {
            if matches!(resource.read(cx).state(), FileResourceState::Saving { .. }) {
                pending.insert(file_id.clone());
            }
        }
        pending.into_iter().collect()
    }

    pub fn has_pending_close_decision(&self, file_id: &WorkspaceFileId) -> bool {
        self.close_decisions.contains(file_id)
    }

    /// Open files that hold unsaved or unresolved state.
    pub fn files_needing_decision(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.resources
            .iter()
            .filter(|(_, resource)| {
                let resource = resource.read(cx);
                resource.is_dirty() || resource.status().needs_decision()
            })
            .map(|(file_id, _)| file_id.clone())
            .collect()
    }

    /// Only the workspace owner may shut down, after it has coordinated all
    /// unsaved buffers and outstanding writes with the user.
    pub(crate) fn shutdown(&mut self, cx: &mut Context<Self>) -> Result<(), Vec<WorkspaceFileId>> {
        let mut unresolved = self.files_needing_decision(cx);
        for file_id in self.pending_close_files(cx) {
            if !unresolved.contains(&file_id) {
                unresolved.push(file_id);
            }
        }
        if !unresolved.is_empty() {
            unresolved.sort();
            return Err(unresolved);
        }
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        self.external_check_task.take();
        self.pending_opens.clear();
        self.latest_open_error = None;
        self.open_errors.clear();
        self.request_panel.take();
        self.closed_panel.take();
        for resource in self.resources.values() {
            resource.update(cx, |resource, _| resource.cancel_tasks());
        }
        self.resources.clear();
        self.active = None;
        cx.notify();
        Ok(())
    }

    fn start_load(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.resources.get(file_id).cloned() else {
            return;
        };
        match resource.update(cx, |resource, _| resource.begin_load()) {
            Ok(request) => {
                let task = self.spawn_io(FileIoRequest::Load(request), window, cx);
                resource.update(cx, |resource, _| resource.set_load_task(task));
            }
            Err(error) => {
                resource.update(cx, |resource, cx| resource.set_action_error(error, cx));
            }
        }
    }

    fn handle_signal(
        &mut self,
        file_id: &WorkspaceFileId,
        signal: FileEditorSignal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match signal {
            FileEditorSignal::DispatchLoad(request) => {
                let task = self.spawn_io(FileIoRequest::Load(request), window, cx);
                if let Some(resource) = self.resources.get(file_id).cloned() {
                    resource.update(cx, |resource, _| resource.set_load_task(task));
                }
            }
            FileEditorSignal::CloseReady => {
                if self.close_batch_candidates.contains(file_id) {
                    self.close_decisions.remove(file_id);
                    if let (Some(resource), Some(batch)) =
                        (self.resources.get(file_id), &mut self.close_batch)
                    {
                        let revision = resource.read(cx).edit_revision();
                        let approval = self
                            .discard_during_save
                            .remove(file_id)
                            .map(BatchApproval::Discard)
                            .unwrap_or(BatchApproval::Saved(revision));
                        batch.insert(file_id.clone(), approval);
                    }
                } else if self.close_decisions.contains(file_id) {
                    self.finish_close(file_id, window, cx);
                }
            }
            FileEditorSignal::CloseDecisionRequired => {
                self.close_decisions.insert(file_id.clone());
                if let Some(batch) = &mut self.close_batch {
                    batch.remove(file_id);
                }
            }
            FileEditorSignal::ConflictDecisionRequired
            | FileEditorSignal::RecreateConfirmationRequired
            | FileEditorSignal::CloseBlocked => {
                if self.close_batch_candidates.contains(file_id) {
                    self.close_decisions.insert(file_id.clone());
                    if let Some(batch) = &mut self.close_batch {
                        batch.remove(file_id);
                    }
                }
            }
            FileEditorSignal::Ignored | FileEditorSignal::Refresh => {}
        }
    }

    fn finish_close(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_batch_candidates.contains(file_id) {
            if let Some(resource) = self.resources.get(file_id) {
                let revision = resource.read(cx).edit_revision();
                if let Some(batch) = &mut self.close_batch {
                    batch.insert(file_id.clone(), BatchApproval::Discard(revision));
                }
            }
            self.close_decisions.remove(file_id);
            cx.notify();
            return;
        }
        let Some(resource) = self.resources.remove(file_id) else {
            return;
        };
        // An unresolved candidate may be an alias for this canonical file.
        // Cutting off the global issued generation rejects every request that
        // was already in flight when the canonical resource closed.
        self.close_cutoffs
            .insert(file_id.clone(), self.next_open_generation);
        resource.update(cx, |resource, _| resource.cancel_tasks());
        if self.active.as_ref() == Some(file_id) {
            self.active = None;
        }
        self.close_decisions.remove(file_id);
        if let Some(batch) = &mut self.close_batch {
            batch.remove(file_id);
        }
        self.close_batch_candidates.remove(file_id);
        if let Some(command) = self.closed_panel.clone() {
            let file_id = file_id.clone();
            let controller = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                if controller
                    .upgrade()
                    .is_some_and(|controller| controller.read(cx).is_open(&file_id))
                {
                    return;
                }
                command(&file_id, window, cx);
            });
        }
        cx.notify();
    }

    pub(crate) fn apply_outcome(
        &mut self,
        outcome: FileIoOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || outcome.workspace_id() != &self.workspace_id {
            return;
        }
        let file_id = outcome.file_id().clone();
        if let FileIoOutcome::OpenResolved {
            generation, result, ..
        } = outcome
        {
            if self.pending_opens.get(&file_id) != Some(&generation) {
                return;
            }
            self.pending_opens.remove(&file_id);
            match result {
                Ok(canonical) => {
                    if self
                        .close_cutoffs
                        .get(&canonical)
                        .is_some_and(|cutoff| generation <= *cutoff)
                    {
                        return;
                    }
                    self.open_errors.remove(&file_id);
                    if generation == self.next_open_generation {
                        self.latest_open_error = None;
                    }
                    self.open_canonical(canonical, window, cx);
                }
                Err(error) => {
                    if generation == self.next_open_generation {
                        self.latest_open_error = Some(file_id.clone());
                    }
                    self.open_errors.insert(file_id, error);
                    cx.notify();
                }
            }
            return;
        }
        let Some(resource) = self.resources.get(&file_id).cloned() else {
            return;
        };
        let saved = match &outcome {
            FileIoOutcome::Saved {
                generation, result, ..
            } => Some((*generation, result.is_ok())),
            _ => None,
        };
        let signal = match outcome {
            FileIoOutcome::Loaded {
                generation, result, ..
            } => resource.update(cx, |resource, cx| {
                resource.apply_load(generation, result, window, cx)
            }),
            FileIoOutcome::Stat {
                generation, result, ..
            } => resource.update(cx, |resource, cx| {
                resource.apply_stat(generation, result, cx)
            }),
            FileIoOutcome::Saved {
                generation, result, ..
            } => resource.update(cx, |resource, cx| {
                resource.apply_save(generation, result, cx)
            }),
            FileIoOutcome::OpenResolved { .. } => unreachable!(),
        };
        if signal != FileEditorSignal::Ignored
            && let Some((generation, success)) = saved
            && let Some(revision) = resource.update(cx, |resource, cx| {
                resource.draft_save_completed(generation, success, cx)
            })
        {
            let store = self.draft_store.clone();
            let workspace = self.workspace_id.clone();
            let file = file_id.clone();
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) = store.remove_through_revision(&workspace, &file, revision) {
                        eprintln!("Could not remove saved editor draft for {file}: {error}");
                    }
                })
                .detach();
        }
        self.handle_signal(&file_id, signal, window, cx);
    }

    fn spawn_io(
        &self,
        request: FileIoRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        #[cfg(test)]
        if let Some(requests) = &self.manual_requests {
            requests.borrow_mut().push(request);
            return cx.spawn_in(window, async move |_, _| {});
        }
        let executor = self.executor.clone();
        let workspace_id = self.workspace_id.clone();
        let background = cx
            .background_executor()
            .spawn(async move { executor.run(request) });
        cx.spawn_in(window, async move |controller, cx| {
            let outcome = background.await;
            if outcome.workspace_id() != &workspace_id {
                return;
            }
            let _ = controller.update_in(cx, |controller, window, cx| {
                controller.apply_outcome(outcome, window, cx);
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{CloseRequest, FileEditorController};
    use crate::domain::workspace::WorkspaceFileId;
    use crate::files::CloseDecision;
    use crate::files::{FileIoOutcome, FileIoRequest};
    use crate::files::{FileOperationError, WorkspaceError, WorkspaceService};
    use crate::ui::files::editor::{FileEditorStatus, SaveActiveFile};
    use gpui_kit::{
        AppContext as _, Context, Entity, EntityInputHandler as _, FocusHandle,
        InteractiveElement as _, IntoElement, Render, TestAppContext, VisualTestContext, Window,
        div,
    };

    struct Harness {
        controller: Entity<FileEditorController>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    /// A harness that carries the panel-level save handler on its rendered
    /// element, so GPUI installs it during paint.
    struct ActionHarness {
        controller: Entity<FileEditorController>,
        focus_handle: FocusHandle,
    }

    impl Render for ActionHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let controller = self.controller.clone();
            div().track_focus(&self.focus_handle).on_action(
                move |_: &SaveActiveFile, window, cx| {
                    controller.update(cx, |controller, cx| controller.save_active(window, cx));
                },
            )
        }
    }

    fn setup() -> (tempfile::TempDir, WorkspaceService, WorkspaceFileId) {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("main.rs"), "alpha\n").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let file_id = WorkspaceFileId::new("main.rs").unwrap();
        (directory, service, file_id)
    }

    fn open_manually(
        controller: &Entity<FileEditorController>,
        file_id: &WorkspaceFileId,
        cx: &mut VisualTestContext,
    ) {
        let generation = controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(file_id, window, cx)
        });
        let (executor, requests) = controller.read_with(cx, |controller, _| {
            (
                controller.executor.clone(),
                controller.take_manual_requests(),
            )
        });
        let [FileIoRequest::ResolveOpen(request)] = requests.as_slice() else {
            panic!("expected exactly one open request");
        };
        assert_eq!(request.generation, generation);
        let outcome = executor.run(requests.into_iter().next().unwrap());
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(outcome, window, cx);
        });
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let [FileIoRequest::Load(request)] = requests.as_slice() else {
            panic!("expected exactly one load request");
        };
        assert_eq!(request.file_id, *file_id);
        let outcome = executor.run(requests.into_iter().next().unwrap());
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(outcome, window, cx);
        });
    }

    #[gpui_kit::test]
    fn open_or_focus_keeps_one_resource_and_installs_loaded_text(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());

        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.open_file_count()),
            1
        );
        let loaded = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .read(cx)
                .text()
                .to_string()
        });
        assert_eq!(loaded, "alpha\n");
        let first_resource = controller.read_with(cx, |controller, _| {
            controller.resource(&file_id).unwrap().entity_id()
        });

        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.open_file_count()),
            1
        );
        let second_resource = controller.read_with(cx, |controller, _| {
            controller.resource(&file_id).unwrap().entity_id()
        });
        assert_eq!(
            first_resource, second_resource,
            "reopening must not duplicate the retained resource"
        );
    }

    #[gpui_kit::test]
    fn the_save_action_writes_only_the_active_buffer(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "# ", window, cx);
        });
        assert!(controller.read_with(cx, |controller, cx| {
            controller.resource(&file_id).unwrap().read(cx).is_dirty()
        }));

        controller.update_in(cx, |controller, window, cx| {
            controller.save_active(window, cx)
        });
        cx.run_until_parked();

        assert_eq!(
            std::fs::read_to_string(directory.path().join("main.rs")).unwrap(),
            "# alpha\n"
        );
        assert_eq!(
            controller.read_with(cx, |controller, cx| {
                controller.resource(&file_id).unwrap().read(cx).status()
            }),
            FileEditorStatus::Clean
        );
        assert!(
            controller.read_with(cx, |controller, app| {
                controller.pending_close_files(app).is_empty()
            }),
            "a clean save leaves nothing pending"
        );
    }

    #[gpui_kit::test]
    fn discard_releases_the_resource_through_the_injected_panel_command(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());

        let closed = Rc::new(RefCell::new(Vec::new()));
        let recorded = closed.clone();
        controller.update_in(cx, |controller, window, cx| {
            controller.set_panel_commands(
                Rc::new(|_, _, _| {}),
                Rc::new(move |file_id, _, _| recorded.borrow_mut().push(file_id.clone())),
            );
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "x", window, cx);
        });

        let requested = controller.update_in(cx, |controller, window, cx| {
            controller.request_close(&file_id, window, cx)
        });
        assert_eq!(requested, CloseRequest::DecisionRequired);

        let cancelled = controller.update_in(cx, |controller, window, cx| {
            controller.resolve_close(&file_id, CloseDecision::Cancel, window, cx)
        });
        assert_eq!(cancelled, CloseRequest::Cancelled);
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        assert!(controller.read_with(cx, |controller, cx| {
            controller.resource(&file_id).unwrap().read(cx).is_dirty()
        }));

        let resolved = controller.update_in(cx, |controller, window, cx| {
            controller.resolve_close(&file_id, CloseDecision::Discard, window, cx)
        });
        assert_eq!(resolved, CloseRequest::Ready);
        assert!(!controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        assert!(controller.read_with(cx, |controller, _| controller.active_file().is_none()));
        assert_eq!(closed.borrow().as_slice(), std::slice::from_ref(&file_id));
    }

    #[gpui_kit::test]
    fn stale_deferred_close_cannot_remove_reopened_file(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            controller: cx.new(|_| FileEditorController::new_manual(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        open_manually(&controller, &file_id, cx);
        let closed = Rc::new(RefCell::new(Vec::new()));
        let recorded = closed.clone();
        controller.update_in(cx, |controller, window, cx| {
            controller.set_panel_commands(
                Rc::new(|_, _, _| {}),
                Rc::new(move |file_id, _, _| recorded.borrow_mut().push(file_id.clone())),
            );
            assert_eq!(
                controller.request_close(&file_id, window, cx),
                CloseRequest::Ready
            );
            assert_eq!(
                controller.request_close(&file_id, window, cx),
                CloseRequest::Ready
            );
            controller.open_canonical(file_id.clone(), window, cx);
            assert!(controller.is_open(&file_id));
        });
        cx.run_until_parked();
        assert!(closed.borrow().is_empty());
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn open_or_focus_resolves_a_symlink_alias_to_one_resource(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("real.rs"), "alpha\n").unwrap();
        std::os::unix::fs::symlink("real.rs", directory.path().join("alias.rs")).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());

        let alias = WorkspaceFileId::new("alias.rs").unwrap();
        let canonical = WorkspaceFileId::new("real.rs").unwrap();

        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&alias, window, cx);
        });
        cx.run_until_parked();

        assert!(
            controller.read_with(cx, |controller, _| controller.is_open(&canonical)),
            "the alias must register the canonical identity"
        );
        assert!(
            !controller.read_with(cx, |controller, _| controller.is_open(&alias)),
            "the alias must not register a second identity"
        );
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.open_file_count()),
            1
        );

        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&canonical, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.open_file_count()),
            1
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn alias_resolutions_converge_in_either_completion_order(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("real.rs"), "text").unwrap();
        std::os::unix::fs::symlink("real.rs", directory.path().join("alias.rs")).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            controller: cx.new(|_| FileEditorController::new_manual(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        let alias = WorkspaceFileId::new("alias.rs").unwrap();
        let canonical = WorkspaceFileId::new("real.rs").unwrap();
        for (index, alias_first) in [true, false].into_iter().enumerate() {
            let (alias_generation, real_generation, workspace) =
                controller.update_in(cx, |controller, window, cx| {
                    let alias_generation = controller.open_or_focus(&alias, window, cx);
                    let real_generation = controller.open_or_focus(&canonical, window, cx);
                    (
                        alias_generation,
                        real_generation,
                        controller.workspace_id().clone(),
                    )
                });
            let requests =
                controller.read_with(cx, |controller, _| controller.take_manual_requests());
            let [
                FileIoRequest::ResolveOpen(alias_request),
                FileIoRequest::ResolveOpen(real_request),
            ] = requests.as_slice()
            else {
                panic!("expected exactly two open requests");
            };
            assert_eq!(
                (&alias_request.file_id, alias_request.generation),
                (&alias, alias_generation)
            );
            assert_eq!(
                (&real_request.file_id, real_request.generation),
                (&canonical, real_generation)
            );
            let outcomes = [
                FileIoOutcome::OpenResolved {
                    workspace_id: workspace.clone(),
                    file_id: alias.clone(),
                    generation: alias_generation,
                    result: Ok(canonical.clone()),
                },
                FileIoOutcome::OpenResolved {
                    workspace_id: workspace,
                    file_id: canonical.clone(),
                    generation: real_generation,
                    result: Ok(canonical.clone()),
                },
            ];
            controller.update_in(cx, |controller, window, cx| {
                let [first, second] = outcomes;
                if alias_first {
                    controller.apply_outcome(first, window, cx);
                    controller.apply_outcome(second, window, cx);
                } else {
                    controller.apply_outcome(second, window, cx);
                    controller.apply_outcome(first, window, cx);
                }
                assert_eq!(controller.open_file_count(), 1);
                assert!(controller.is_open(&canonical));
                assert!(!controller.is_open(&alias));
            });
            let requests =
                controller.read_with(cx, |controller, _| controller.take_manual_requests());
            if index == 0 {
                assert_eq!(requests.len(), 1);
                assert!(matches!(&requests[0], FileIoRequest::Load(_)));
            } else {
                assert!(requests.is_empty());
            }
        }

        let missing = WorkspaceFileId::new("absent.rs").unwrap();
        controller.update_in(cx, |controller, window, cx| {
            let stale = controller.open_or_focus(&missing, window, cx);
            let generation = controller.open_or_focus(&missing, window, cx);
            let requests = controller.take_manual_requests();
            let [
                FileIoRequest::ResolveOpen(stale_request),
                FileIoRequest::ResolveOpen(current_request),
            ] = requests.as_slice()
            else {
                panic!("expected two requests for the missing file");
            };
            assert_eq!(
                (&stale_request.file_id, stale_request.generation),
                (&missing, stale)
            );
            assert_eq!(
                (&current_request.file_id, current_request.generation),
                (&missing, generation)
            );
            let workspace_id = controller.workspace_id().clone();
            controller.apply_outcome(
                FileIoOutcome::OpenResolved {
                    workspace_id: workspace_id.clone(),
                    file_id: missing.clone(),
                    generation: stale,
                    result: Ok(canonical.clone()),
                },
                window,
                cx,
            );
            assert_eq!(controller.open_file_count(), 1);
            controller.apply_outcome(
                FileIoOutcome::OpenResolved {
                    workspace_id,
                    file_id: missing.clone(),
                    generation,
                    result: Err(WorkspaceError::Missing),
                },
                window,
                cx,
            );
            assert_eq!(
                controller.open_error(&missing),
                Some(&WorkspaceError::Missing)
            );
            assert_eq!(controller.open_file_count(), 1);
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn close_rejects_issued_canonical_and_alias_resolutions_in_either_order(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        for alias_first in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            std::fs::write(directory.path().join("real.rs"), "text").unwrap();
            std::os::unix::fs::symlink("real.rs", directory.path().join("alias.rs")).unwrap();
            let service = WorkspaceService::new(directory.path()).unwrap();
            let (root, cx) = cx.add_window_view(|_, cx| Harness {
                controller: cx.new(|_| FileEditorController::new_manual(service).unwrap()),
            });
            let controller = root.read_with(cx, |harness, _| harness.controller.clone());
            let alias = WorkspaceFileId::new("alias.rs").unwrap();
            let canonical = WorkspaceFileId::new("real.rs").unwrap();
            open_manually(&controller, &canonical, cx);

            let (alias_generation, canonical_generation, workspace_id) =
                controller.update_in(cx, |controller, window, cx| {
                    let alias_generation = controller.open_or_focus(&alias, window, cx);
                    let canonical_generation = controller.open_or_focus(&canonical, window, cx);
                    (
                        alias_generation,
                        canonical_generation,
                        controller.workspace_id().clone(),
                    )
                });
            let requests =
                controller.read_with(cx, |controller, _| controller.take_manual_requests());
            assert_eq!(requests.len(), 2);
            assert_eq!(
                controller.update_in(cx, |controller, window, cx| controller
                    .request_close(&canonical, window, cx)),
                CloseRequest::Ready
            );

            let alias_outcome = FileIoOutcome::OpenResolved {
                workspace_id: workspace_id.clone(),
                file_id: alias.clone(),
                generation: alias_generation,
                result: Ok(canonical.clone()),
            };
            let canonical_outcome = FileIoOutcome::OpenResolved {
                workspace_id,
                file_id: canonical.clone(),
                generation: canonical_generation,
                result: Ok(canonical.clone()),
            };
            controller.update_in(cx, |controller, window, cx| {
                if alias_first {
                    controller.apply_outcome(alias_outcome, window, cx);
                    controller.apply_outcome(canonical_outcome, window, cx);
                } else {
                    controller.apply_outcome(canonical_outcome, window, cx);
                    controller.apply_outcome(alias_outcome, window, cx);
                }
                assert!(!controller.is_open(&canonical));
                assert!(controller.pending_opens.is_empty());
            });
            assert!(controller.read_with(cx, |controller, _| {
                controller.take_manual_requests().is_empty()
            }));

            let generation = controller.update_in(cx, |controller, window, cx| {
                controller.open_or_focus(&alias, window, cx)
            });
            let requests =
                controller.read_with(cx, |controller, _| controller.take_manual_requests());
            let [FileIoRequest::ResolveOpen(request)] = requests.as_slice() else {
                panic!("expected a new explicit open request")
            };
            assert_eq!(request.generation, generation);
            controller.update_in(cx, |controller, window, cx| {
                controller.apply_outcome(
                    FileIoOutcome::OpenResolved {
                        workspace_id: controller.workspace_id().clone(),
                        file_id: alias.clone(),
                        generation,
                        result: Ok(canonical.clone()),
                    },
                    window,
                    cx,
                );
                assert!(controller.is_open(&canonical));
                assert_eq!(controller.open_file_count(), 1);
            });
        }
    }

    #[gpui_kit::test]
    fn failed_close_save_remains_pending_until_cancel_or_retry(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            controller: cx.new(|_| FileEditorController::new_manual(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        open_manually(&controller, &file_id, cx);
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "changed ", window, cx);
        });
        controller.update_in(cx, |controller, window, cx| {
            assert_eq!(
                controller.request_close(&file_id, window, cx),
                CloseRequest::DecisionRequired
            );
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Save, window, cx),
                CloseRequest::Deferred
            );
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            let generation = match controller.resource(&file_id).unwrap().read(cx).state() {
                crate::files::FileResourceState::Saving { generation } => *generation,
                _ => panic!("expected a pending save"),
            };
            let requests = controller.take_manual_requests();
            let [FileIoRequest::Save(request)] = requests.as_slice() else {
                panic!("expected exactly one save request");
            };
            assert_eq!(request.generation, generation);
            let workspace_id = controller.workspace_id().clone();
            controller.apply_outcome(
                FileIoOutcome::Saved {
                    workspace_id: workspace_id.clone(),
                    file_id: file_id.clone(),
                    generation: generation.wrapping_sub(1),
                    result: Err(FileOperationError::Missing),
                },
                window,
                cx,
            );
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            controller.apply_outcome(
                FileIoOutcome::Saved {
                    workspace_id,
                    file_id: file_id.clone(),
                    generation,
                    result: Err(FileOperationError::WriteFailed("disk full".into())),
                },
                window,
                cx,
            );
            assert!(controller.is_open(&file_id));
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Cancel, window, cx),
                CloseRequest::Cancelled
            );
            assert!(controller.pending_close_files(cx).is_empty());
            assert_eq!(
                controller.request_close(&file_id, window, cx),
                CloseRequest::DecisionRequired
            );
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Save, window, cx),
                CloseRequest::Deferred
            );
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            let generation = match controller.resource(&file_id).unwrap().read(cx).state() {
                crate::files::FileResourceState::Saving { generation } => *generation,
                _ => panic!("expected retry"),
            };
            let requests = controller.take_manual_requests();
            let [FileIoRequest::Save(request)] = requests.as_slice() else {
                panic!("expected exactly one retry request");
            };
            assert_eq!(request.generation, generation);
            let fingerprint = controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .baseline()
                .unwrap()
                .fingerprint
                .clone();
            controller.apply_outcome(
                FileIoOutcome::Saved {
                    workspace_id: controller.workspace_id().clone(),
                    file_id: file_id.clone(),
                    generation,
                    result: Ok(fingerprint),
                },
                window,
                cx,
            );
            assert!(!controller.is_open(&file_id));
        });
    }

    #[gpui_kit::test]
    fn conflict_and_missing_close_saves_keep_the_decision_visible(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            controller: cx.new(|_| FileEditorController::new_manual(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        open_manually(&controller, &file_id, cx);
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "changed ", window, cx);
        });
        controller.update_in(cx, |controller, window, cx| {
            assert_eq!(
                controller.request_close(&file_id, window, cx),
                CloseRequest::DecisionRequired
            );
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Save, window, cx),
                CloseRequest::Deferred
            );
            let generation = match controller.resource(&file_id).unwrap().read(cx).state() {
                crate::files::FileResourceState::Saving { generation } => *generation,
                _ => panic!("expected save"),
            };
            let requests = controller.take_manual_requests();
            let [FileIoRequest::Save(request)] = requests.as_slice() else {
                panic!("expected exactly one save request");
            };
            assert_eq!(request.generation, generation);
            let expected = controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .baseline()
                .unwrap()
                .fingerprint
                .clone();
            let mut actual = expected.clone();
            actual.content_digest[0] ^= 1;
            controller.apply_outcome(
                FileIoOutcome::Saved {
                    workspace_id: controller.workspace_id().clone(),
                    file_id: file_id.clone(),
                    generation,
                    result: Err(FileOperationError::conflict(expected, actual)),
                },
                window,
                cx,
            );
            assert!(controller.is_open(&file_id));
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Save, window, cx),
                CloseRequest::ConflictDecisionRequired
            );
            assert!(controller.take_manual_requests().is_empty());

            controller.overwrite_file(&file_id, window, cx).unwrap();
            let generation = match controller.resource(&file_id).unwrap().read(cx).state() {
                crate::files::FileResourceState::Saving { generation } => *generation,
                _ => panic!("expected overwrite"),
            };
            let requests = controller.take_manual_requests();
            let [FileIoRequest::Save(request)] = requests.as_slice() else {
                panic!("expected exactly one overwrite request");
            };
            assert_eq!(request.generation, generation);
            controller.apply_outcome(
                FileIoOutcome::Saved {
                    workspace_id: controller.workspace_id().clone(),
                    file_id: file_id.clone(),
                    generation,
                    result: Err(FileOperationError::Missing),
                },
                window,
                cx,
            );
            assert!(controller.is_open(&file_id));
            assert_eq!(controller.pending_close_files(cx), vec![file_id.clone()]);
            assert_eq!(
                controller.resolve_close(&file_id, CloseDecision::Save, window, cx),
                CloseRequest::RecreateConfirmationRequired
            );
            assert!(controller.take_manual_requests().is_empty());
            controller.cancel_recreate(&file_id, cx).unwrap();
            assert!(controller.pending_close_files(cx).is_empty());
        });
    }

    #[gpui_kit::test]
    fn cancelling_a_conflict_prompt_clears_the_pending_close(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "x", window, cx);
        });

        std::fs::write(directory.path().join("main.rs"), "external\n").unwrap();
        controller.update_in(cx, |controller, window, cx| {
            controller.check_external_change(&file_id, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            controller.read_with(cx, |controller, cx| {
                controller.resource(&file_id).unwrap().read(cx).status()
            }),
            FileEditorStatus::Conflict
        );

        let requested = controller.update_in(cx, |controller, window, cx| {
            controller.request_close(&file_id, window, cx)
        });
        assert_eq!(requested, CloseRequest::DecisionRequired);
        let resolved = controller.update_in(cx, |controller, window, cx| {
            controller.resolve_close(&file_id, CloseDecision::Save, window, cx)
        });
        assert_eq!(resolved, CloseRequest::ConflictDecisionRequired);
        assert!(
            !controller.read_with(cx, |controller, app| {
                controller.pending_close_files(app).is_empty()
            }),
            "the file counts as a pending close while the prompt is open"
        );

        controller.update_in(cx, |controller, _window, cx| {
            controller.cancel_conflict(&file_id, cx).unwrap();
        });
        assert!(
            controller.read_with(cx, |controller, app| {
                controller.pending_close_files(app).is_empty()
            }),
            "cancelling the conflict prompt must clear the pending close"
        );
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
    }

    #[gpui_kit::test]
    fn cancelling_a_recreate_prompt_clears_the_pending_close(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| Harness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "x", window, cx);
        });

        std::fs::remove_file(directory.path().join("main.rs")).unwrap();
        controller.update_in(cx, |controller, window, cx| {
            controller.check_external_change(&file_id, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            controller.read_with(cx, |controller, cx| {
                controller.resource(&file_id).unwrap().read(cx).status()
            }),
            FileEditorStatus::Deleted { dirty: true }
        );

        let requested = controller.update_in(cx, |controller, window, cx| {
            controller.request_close(&file_id, window, cx)
        });
        assert_eq!(requested, CloseRequest::DecisionRequired);
        let resolved = controller.update_in(cx, |controller, window, cx| {
            controller.resolve_close(&file_id, CloseDecision::Save, window, cx)
        });
        assert_eq!(resolved, CloseRequest::RecreateConfirmationRequired);
        assert!(
            !controller.read_with(cx, |controller, app| {
                controller.pending_close_files(app).is_empty()
            }),
            "the file counts as a pending close while the prompt is open"
        );

        controller.update_in(cx, |controller, _window, cx| {
            controller.cancel_recreate(&file_id, cx).unwrap();
        });
        assert!(
            controller.read_with(cx, |controller, app| {
                controller.pending_close_files(app).is_empty()
            }),
            "cancelling the recreate prompt must clear the pending close"
        );
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
    }

    #[gpui_kit::test]
    fn rendered_save_action_dispatch_writes_the_active_buffer(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (directory, service, file_id) = setup();
        let (root, cx) = cx.add_window_view(|_window, cx| ActionHarness {
            controller: cx.new(|_cx| FileEditorController::new(service).unwrap()),
            focus_handle: cx.focus_handle(),
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();

        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |state, window, cx| {
            state.set_selected_range(0..0, cx);
            state.replace_text_in_range(None, "# ", window, cx);
        });
        assert!(controller.read_with(cx, |controller, cx| {
            controller.resource(&file_id).unwrap().read(cx).is_dirty()
        }));

        let focus_handle = root.read_with(cx, |harness, _| harness.focus_handle.clone());
        root.update_in(cx, |_harness, _window, cx| cx.notify());
        cx.update(|window, cx| {
            // Action listeners registered while rendering live in next_frame.
            // Draw once to promote them, focus that rendered dispatch path,
            // then draw again so action dispatch uses the focused path.
            _ = window.draw(cx);
            focus_handle.focus(window, cx);
            _ = window.draw(cx);
        });

        cx.dispatch_action(SaveActiveFile);
        // Drain the shared test dispatcher after action dispatch so both the
        // background write and foreground completion callback have settled.
        TestAppContext::run_until_parked(&cx.cx);

        assert_eq!(
            std::fs::read_to_string(directory.path().join("main.rs")).unwrap(),
            "# alpha\n"
        );
        assert_eq!(
            controller.read_with(cx, |controller, cx| {
                controller.resource(&file_id).unwrap().read(cx).status()
            }),
            FileEditorStatus::Clean
        );
    }
}
