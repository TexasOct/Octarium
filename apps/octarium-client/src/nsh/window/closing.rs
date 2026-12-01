//! Window-retained close operations, independent of the mounted pane body.
pub(crate) mod policy;
mod targets;
pub(crate) use targets::CloseTargets;
pub(crate) mod queue;

use std::{cell::RefCell, rc::Rc};

use octarium_api::WorkspaceKey;
use octarium_sync::PoisonExt;
use octarium_ui_files::editor::{CloseStatus, Editor, EditorAction, FileClose};
use octarium_ui_surface::window::close::{
    CloseDecision, CloseHandle, CloseJob, CloseOrder, CloseProgress,
};
use octarium_ui_terminal::controller::TerminalState;
use queue::CloseCapture;

use super::{
    ViewState,
    pane::{
        placement::{ResourceIdentity, ResourcePlacementId},
        projection::Pane,
    },
};
use crate::runtime::{SessionCloseResult, TerminalBinding};

/// Unsaved-file decisions settle before any session or process stops; the
/// order is a surface contract, not a client-local ranking.
fn close_order(identity: &ResourceIdentity) -> CloseOrder {
    match identity {
        ResourceIdentity::File { .. } => CloseOrder::Decision,
        _ => CloseOrder::Process,
    }
}

pub(super) type Jobs = Rc<RefCell<Vec<Job>>>;
pub(super) struct Job {
    id: u64,
    capture: CloseCapture,
    remaining: Vec<(WorkspaceKey, ResourceIdentity)>,
    active: Option<CloseHandle>,
    active_identity: Option<ResourcePlacementId>,
    completed: Vec<ResourcePlacementId>,
    terminal: bool,
}
#[cfg(test)]
mod tests;
struct SessionJob(SessionCloseResult);
impl CloseJob for SessionJob {
    fn poll(&self) -> CloseProgress {
        match self.0.lock_or_recover().as_ref() {
            None => CloseProgress::Pending,
            Some(Ok(())) => CloseProgress::Closed,
            Some(Err((error, unknown))) => CloseProgress::Failed {
                error: error.clone(),
                unknown: *unknown,
            },
        }
    }
    fn decide(&self, _: CloseDecision) -> Result<(), String> {
        Err("A session close takes no file decision".into())
    }
}
struct FileJob {
    editor: Editor,
    receipt: FileClose,
}
impl CloseJob for FileJob {
    fn poll(&self) -> CloseProgress {
        match self.receipt.status() {
            CloseStatus::Closed => CloseProgress::Closed,
            CloseStatus::Failed(error) => CloseProgress::Failed {
                error,
                unknown: false,
            },
            CloseStatus::Cancelled => CloseProgress::Cancelled,
            CloseStatus::Pending | CloseStatus::DecisionRequired => CloseProgress::Pending,
        }
    }
    fn needs_decision(&self) -> bool {
        self.receipt.status() == CloseStatus::DecisionRequired
    }
    fn decide(&self, decision: CloseDecision) -> Result<(), String> {
        let action = match decision {
            CloseDecision::Save => EditorAction::SaveAndClose,
            CloseDecision::Discard => EditorAction::DiscardAndClose,
            CloseDecision::KeepOpen => EditorAction::CancelClose,
        };
        self.receipt.decide(&self.editor, action)
    }
}
struct TerminalJob {
    binding: Box<TerminalBinding>,
    request: u64,
    generation: u64,
}
impl CloseJob for TerminalJob {
    fn poll(&self) -> CloseProgress {
        match self.binding.controller.receipts().close.filter(|receipt| {
            receipt.request == self.request && receipt.generation == self.generation
        }) {
            None => CloseProgress::Pending,
            Some(receipt) => match receipt.result {
                Ok(()) => {
                    self.binding
                        .retired
                        .store(true, std::sync::atomic::Ordering::Release);
                    CloseProgress::Closed
                }
                Err(error) => CloseProgress::Failed {
                    error,
                    unknown: true,
                },
            },
        }
    }
    fn decide(&self, _: CloseDecision) -> Result<(), String> {
        Err("A terminal close takes no file decision".into())
    }
}
impl ViewState {
    pub(crate) fn start_close(&self, id: u64, capture: CloseCapture) {
        if self.close_jobs.borrow().iter().any(|job| job.id == id) {
            return;
        }
        let mut remaining = Vec::new();
        if let Some(workspace) = &capture.workspace {
            remaining.extend(
                capture
                    .resources
                    .iter()
                    .map(|(_, resource)| (workspace.clone(), resource.clone())),
            );
        }
        for resource in &capture.background {
            let resource = (resource.workspace.clone(), resource.identity.clone());
            if !remaining.contains(&resource) {
                remaining.push(resource);
            }
        }
        remaining.sort_by_key(|(_, r)| close_order(r));
        self.close_jobs.borrow_mut().push(Job {
            id,
            capture,
            remaining,
            active: None,
            active_identity: None,
            completed: Vec::new(),
            terminal: false,
        });
        self.poll_close_jobs();
    }
    pub(crate) fn close_needs_decision(&self, id: u64) -> bool {
        self.close_jobs
            .borrow()
            .iter()
            .any(|job| job.id == id && job.active.as_ref().is_some_and(CloseHandle::needs_decision))
    }
    pub(crate) fn decide_file_close(&self, id: u64, action: EditorAction) {
        let decision = match action {
            EditorAction::SaveAndClose => CloseDecision::Save,
            EditorAction::DiscardAndClose => CloseDecision::Discard,
            EditorAction::CancelClose => CloseDecision::KeepOpen,
            _ => return,
        };
        let mut failed = false;
        for job in self.close_jobs.borrow().iter().filter(|job| job.id == id) {
            if let Some(active) = &job.active
                && active.needs_decision()
                && let Err(error) = active.decide(decision)
            {
                failed = true;
                Pane::new(&self.for_leaf(job.capture.leaf.0)).fail_close(
                    id,
                    &job.capture,
                    error,
                    false,
                );
            }
        }
        if failed {
            self.close_jobs.borrow_mut().retain(|job| job.id != id);
            self.close_decisions
                .update(|waiting| waiting.retain(|job| *job != id));
        }
    }
    pub(super) fn poll_close_jobs(&self) {
        let Some(connection) = &self.connection else {
            return;
        };
        let mut jobs = self.close_jobs.take();
        jobs.retain_mut(|job| {
            let pane = Pane::new(&self.for_leaf(job.capture.leaf.0));
            if job.terminal {
                return self
                    .closes
                    .with_untracked(|q| q.requests.iter().any(|r| r.id == job.id));
            }
            if let Some(active) = &job.active {
                match active.poll() {
                    CloseProgress::Pending => return true,
                    CloseProgress::Cancelled => {
                        if job.completed.is_empty()
                            && pane.cancel_active_close(job.id, &job.capture)
                        {
                            return false;
                        }
                        pane.fail_close(job.id, &job.capture, "File kept open".into(), false);
                        job.terminal = true;
                        return true;
                    }
                    CloseProgress::Failed { error, unknown } => {
                        pane.fail_close(job.id, &job.capture, error, unknown);
                        // Keep the original active receipt and completed/not-yet
                        // admitted ledger. Unknown is non-dismissible; definitive
                        // failure releases custody only after explicit dismissal.
                        job.terminal = true;
                        return true;
                    }
                    CloseProgress::Closed => {
                        let resource = job.active_identity.as_ref().expect("active close identity");
                        if !pane.settle_close_resource(job.id, &job.capture, resource) {
                            return true;
                        }
                        self.settle_session_host(resource);
                        job.completed
                            .push(job.active_identity.take().expect("active close identity"));
                        job.active = None;
                    }
                }
            }
            let Some((workspace, identity)) = job.remaining.pop() else {
                let resolved = pane.resolve_close(job.id, &job.capture);
                if resolved
                    && job.completed.iter().any(|resource| {
                        matches!(resource.identity, ResourceIdentity::Terminal { .. })
                    })
                    && let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref()
                {
                    checkpoint();
                }
                return !resolved;
            };
            let resource = ResourcePlacementId {
                workspace: workspace.clone(),
                identity: identity.clone(),
            };
            let admitted: Result<Option<CloseHandle>, String> = (|| {
                match identity {
                    ResourceIdentity::Session {
                        key,
                        incarnation,
                        generation,
                        authority_request,
                        service,
                        ..
                    } => {
                        let incarnation = incarnation.ok_or("Session opening is unavailable")?;
                        Ok(Some(CloseHandle::new(SessionJob(
                            connection.close_session(
                                workspace,
                                key,
                                incarnation,
                                generation,
                                (
                                    authority_request,
                                    service.ok_or("Session service is unavailable")?,
                                ),
                            )?,
                        ))))
                    }
                    ResourceIdentity::File { file, incarnation } => {
                        let editor = connection
                            .editor(&workspace)
                            .ok_or("File owner is unavailable")?;
                        let receipt = editor.close_retained(file, incarnation)?;
                        Ok(Some(CloseHandle::new(FileJob { editor, receipt })))
                    }
                    ResourceIdentity::Terminal { binding_request } => {
                        let binding = connection
                            .retained_terminal(binding_request)
                            .ok_or("Terminal owner is unavailable")?;
                        let generation = binding.controller.generation();
                        let state = binding.controller.latest().map(|v| v.state);
                        if state == Some(TerminalState::Closed) {
                            binding
                                .retired
                                .store(true, std::sync::atomic::Ordering::Release);
                            binding.controller.dispose();
                            return Ok(None);
                        }
                        if generation == 0 && state.is_none_or(|s| s == TerminalState::Idle) {
                            // No process was ever admitted. Stop future launch before retiring.
                            binding
                                .retired
                                .store(true, std::sync::atomic::Ordering::Release);
                            binding.controller.dispose();
                            return Ok(None);
                        }
                        binding.controller.close(job.id, generation)?;
                        Ok(Some(CloseHandle::new(TerminalJob {
                            binding: Box::new(binding),
                            request: job.id,
                            generation,
                        })))
                    }
                }
            })();
            match admitted {
                Ok(Some(operation)) => {
                    job.active = Some(operation);
                    job.active_identity = Some(resource);
                    true
                }
                Ok(None) => {
                    if pane.settle_close_resource(job.id, &job.capture, &resource) {
                        job.completed.push(resource);
                    } else {
                        job.remaining.push((resource.workspace, resource.identity));
                    }
                    true
                }
                Err(error) => {
                    job.remaining.push((resource.workspace, resource.identity));
                    pane.fail_close(job.id, &job.capture, error, false);
                    job.terminal = true;
                    true
                }
            }
        });
        *self.close_jobs.borrow_mut() = jobs;
        // Publish only the decision flag, not an entire operation on every tick.
        let waiting = self
            .close_jobs
            .borrow()
            .iter()
            .filter_map(|job| self.close_needs_decision(job.id).then_some(job.id))
            .collect::<Vec<_>>();
        if self.close_decisions.get_untracked() != waiting {
            self.close_decisions.set(waiting);
        }
    }

    /// Evaluates window-level state and either closes immediately or opens confirmation.
    pub(crate) fn request_window_close(
        &self,
        kind: policy::WindowCloseKind,
        on_confirm: Rc<dyn Fn()>,
        on_cancel: Rc<dyn Fn()>,
    ) {
        let requirement = policy::assess_window_close(self, kind.copy());
        self.request_window_close_with(requirement, on_confirm, on_cancel);
    }

    /// Presents or bypasses window close confirmation using caller-supplied policy and copy.
    pub(crate) fn request_window_close_with(
        &self,
        requirement: policy::CloseRequirement,
        on_confirm: Rc<dyn Fn()>,
        on_cancel: Rc<dyn Fn()>,
    ) {
        match requirement {
            policy::CloseRequirement::Direct | policy::CloseRequirement::DirectWithPrompt(_) => {
                self.window_close.set(None);
                on_confirm();
            }
            policy::CloseRequirement::Confirm(prompt) => {
                if self.window_close.with_untracked(|w| w.is_some()) {
                    return;
                }
                let id = self.window_close_sequence.get().wrapping_add(1);
                self.window_close_sequence.set(id);
                self.window_close.set(Some(policy::WindowCloseRequest {
                    id,
                    prompt,
                    on_confirm,
                    on_cancel,
                }));
            }
        }
    }

    pub(crate) fn cancel_window_close(&self) {
        if let Some(request) = self.window_close.with_untracked(|w| w.clone()) {
            self.window_close.set(None);
            (request.on_cancel)();
        }
    }

    pub(crate) fn confirm_window_close(&self) {
        if let Some(request) = self.window_close.with_untracked(|w| w.clone()) {
            self.window_close.set(None);
            (request.on_confirm)();
        }
    }
}

#[cfg(test)]
mod order_tests {
    use octarium_domain::workspace::WorkspaceFileId;

    use super::*;

    /// A window close must offer unsaved-file decisions before it stops any
    /// session or terminal process.
    #[test]
    fn unsaved_files_settle_before_processes() {
        let file = ResourceIdentity::File {
            file: WorkspaceFileId::new("notes.md").unwrap(),
            incarnation: 0,
        };
        assert_eq!(close_order(&file), CloseOrder::Decision);
        assert_eq!(
            close_order(&ResourceIdentity::Terminal { binding_request: 1 }),
            CloseOrder::Process
        );
        assert!(
            close_order(&file) < close_order(&ResourceIdentity::Terminal { binding_request: 1 })
        );
    }
}
