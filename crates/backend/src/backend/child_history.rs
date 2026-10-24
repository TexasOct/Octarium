//! Complete read-only child evidence on the existing backend worker pool.
use super::*;
use minipi_api::identity::RuntimeLease;
use minipi_domain::session::{history::HistoryBatch, subagents::SubagentInspectionRequest};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) struct ChildHistoryState {
    tx: mpsc::Sender<Loaded>,
    rx: mpsc::Receiver<Loaded>,
    active: Vec<Pending>,
    serial: u64,
}
struct Pending {
    owner: SessionId,
    serial: u64,
    source: String,
    lease: RuntimeLease,
    request: SubagentInspectionRequest,
    path: PathBuf,
    session: SessionId,
    batch: Option<HistoryBatch>,
    loading: bool,
    next: Instant,
}
struct Loaded {
    serial: u64,
    result: Result<HistoryBatch, String>,
}
impl Default for ChildHistoryState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            active: Vec::new(),
            serial: 0,
        }
    }
}
fn evidence(source: &str, id: Option<&str>) -> Option<(PathBuf, SessionId)> {
    let value: serde_json::Value = serde_json::from_str(source).ok()?;
    let path = value
        .pointer("/history/sessionFile")
        .or_else(|| value.pointer("/history/session_file"))
        .or_else(|| value.get("sessionFile"))?
        .as_str()?;
    let id = id?;
    if id.is_empty() || id.len() > 256 || path.len() > 16384 || !Path::new(path).is_absolute() {
        return None;
    }
    Some((PathBuf::from(path), SessionId(id.to_owned())))
}
struct Candidate {
    owner: SessionId,
    lease: RuntimeLease,
    request: SubagentInspectionRequest,
    source: String,
    path: PathBuf,
    session: SessionId,
}
impl Candidate {
    fn matches(&self, pending: &Pending) -> bool {
        self.owner == pending.owner
            && self.lease == pending.lease
            && self.request == pending.request
            && self.source == pending.source
            && self.path == pending.path
            && self.session == pending.session
    }
}
fn read_child(
    root: &Path,
    workspace: &minipi_domain::workspace::WorkspaceId,
    path: &Path,
    session: &SessionId,
) -> Result<HistoryBatch, String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| "child history is outside session root")?;
    let directory = crate::files::WorkspaceService::for_workspace(root, workspace.clone())
        .map_err(|e| e.to_string())?;
    // Verified regular handle, containment and race checks; complete file, no tail.
    let (path, bytes, _) = directory
        .capture_history_preview(relative, u64::MAX - 1)
        .map_err(|e| format!("{e:?}"))?;
    let saved = crate::pi::history::saved::read_saved_history_snapshot(&path, session, &bytes)
        .map_err(|e| e.to_string())?;
    crate::pi::protocol::subagents::validate_child_history_batch(&saved.batch)
}
impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn tick_child_history(&mut self, changed: &mut Vec<SessionId>) {
        // Capture every retained inspection; exact requests keep overlapping windows independent.
        let mut candidates = Vec::new();
        for (owner, resource) in &self.state.sessions {
            let Some(lease) = self.state.runtime.lease(owner) else {
                continue;
            };
            let conversation = resource.conversation();
            for inspection in &conversation.subagent_inspections {
                let Some((path, session)) = evidence(
                    &inspection.source,
                    inspection
                        .reply
                        .history
                        .as_ref()
                        .and_then(|h| h.session_id.as_deref()),
                ) else {
                    continue;
                };
                let Some(async_id) = inspection.reply.async_id.clone() else {
                    continue;
                };
                let Ok(mut request) = crate::pi::protocol::subagents::new_inspection_request(
                    async_id,
                    inspection.reply.child_id.clone(),
                    100,
                ) else {
                    continue;
                };
                request.request_id = inspection.reply.request_id.clone();
                candidates.push(Candidate {
                    owner: owner.clone(),
                    lease: lease.clone(),
                    request: SubagentInspectionRequest::Legacy(request),
                    source: inspection.source.clone(),
                    path,
                    session,
                });
            }
            for inspection in &conversation.subagent_observation.inspections {
                let Some((path, session)) = evidence(
                    &inspection.source,
                    inspection
                        .reply
                        .history
                        .as_ref()
                        .and_then(|h| h.session_id.as_deref()),
                ) else {
                    continue;
                };
                let request =
                    minipi_domain::session::subagents::observation::ObservationInspectRequest {
                        request_id: inspection.reply.request_id.clone(),
                        target: inspection.reply.target.clone(),
                        limit: 100,
                    };
                candidates.push(Candidate {
                    owner: owner.clone(),
                    lease: lease.clone(),
                    request: SubagentInspectionRequest::Observation(request),
                    source: inspection.source.clone(),
                    path,
                    session,
                });
            }
        }
        candidates.retain(|c| self.validate_child_inspection(&c.lease, &c.request).is_ok());
        // A refresh of the same target can use its last successful full batch while loading.
        for c in &candidates {
            if self.state.child_history.active.iter().any(|p| c.matches(p)) {
                continue;
            }
            let batch = self
                .state
                .child_history
                .active
                .iter()
                .find(|p| {
                    p.owner == c.owner
                        && p.lease == c.lease
                        && p.path == c.path
                        && p.session == c.session
                        && p.request.target() == c.request.target()
                })
                .and_then(|p| p.batch.clone());
            self.state.child_history.serial += 1;
            self.state.child_history.active.push(Pending {
                owner: c.owner.clone(),
                serial: self.state.child_history.serial,
                source: c.source.clone(),
                lease: c.lease.clone(),
                request: c.request.clone(),
                path: c.path.clone(),
                session: c.session.clone(),
                batch,
                loading: false,
                next: Instant::now(),
            });
        }
        self.state
            .child_history
            .active
            .retain(|p| candidates.iter().any(|c| c.matches(p)));
        while let Ok(loaded) = self.state.child_history.rx.try_recv() {
            let Some(p) = self
                .state
                .child_history
                .active
                .iter_mut()
                .find(|p| p.serial == loaded.serial)
            else {
                continue;
            };
            p.loading = false;
            p.next = Instant::now() + Duration::from_secs(1);
            if let Ok(batch) = loaded.result {
                p.batch = Some(batch);
            }
        }
        for p in &mut self.state.child_history.active {
            if let Some(batch) = &p.batch {
                let conversation = self
                    .state
                    .sessions
                    .get_mut(&p.owner)
                    .unwrap()
                    .conversation_mut();
                let history = match &p.request {
                    SubagentInspectionRequest::Legacy(request) => conversation
                        .subagent_inspections
                        .iter_mut()
                        .find(|i| request.matches(&i.reply) && i.source == p.source)
                        .map(|i| &mut i.history),
                    SubagentInspectionRequest::Observation(request) => conversation
                        .subagent_observation
                        .inspections
                        .iter_mut()
                        .find(|i| request.matches(&i.reply) && i.source == p.source)
                        .map(|i| &mut i.history),
                };
                if let Some(history) = history
                    && history.as_ref() != Some(batch)
                {
                    *history = Some(batch.clone());
                    changed.push(p.owner.clone());
                }
            }
            if p.loading || Instant::now() < p.next {
                continue;
            }
            let Some(root) = p.path.parent().map(Path::to_path_buf) else {
                continue;
            };
            p.loading = true;
            let (path, session, serial) = (p.path.clone(), p.session.clone(), p.serial);
            let workspace = p.lease.session.workspace.workspace.clone();
            let tx = self.state.child_history.tx.clone();
            self.state
                .runtime
                .opening_workers()
                .spawn(Box::new(move || {
                    let result = read_child(&root, &workspace, &path, &session);
                    let _ = tx.send(Loaded { serial, result });
                }));
        }
    }
}
#[cfg(test)]
mod tests;
