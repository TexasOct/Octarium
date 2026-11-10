//! Retains closing views until their runtime reports actual cleanup.
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{App, BackgroundExecutor, Entity, Task};
use octarium_domain::workspace::{WorkspaceId, WorkspaceTerminalId};

use crate::{TerminalPanel, runtime::TerminalRuntime};

/// The single deadline shared by every terminal in one deferred close.
pub const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(3);

/// Application-owned registry survives dock replacement and workspace selection.
pub struct TerminalRegistry<R: TerminalRuntime> {
    panels: HashMap<(WorkspaceId, WorkspaceTerminalId), Entity<TerminalPanel<R>>>,
    retiring: RetiringTerminals<R>,
    restore_retry: HashMap<WorkspaceId, Instant>,
    shutdown_started: bool,
    shutdown_ready: bool,
}
impl<R: TerminalRuntime> Default for TerminalRegistry<R> {
    fn default() -> Self {
        Self {
            panels: HashMap::new(),
            retiring: RetiringTerminals::default(),
            restore_retry: HashMap::new(),
            shutdown_started: false,
            shutdown_ready: false,
        }
    }
}

/// The result of asking the registry to stop every retained terminal.
pub enum DeferredClose {
    /// Nothing is retained, or a previous deferred close already succeeded.
    NotNeeded,
    /// A deferred close is in flight and already owns every pending start task.
    InProgress,
    /// The caller must await `starts` before collecting runtimes.
    Started { starts: Vec<Task<()>> },
}

/// What one reconciliation pass retained, polled, or detached.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciliation {
    /// A runtime in the active workspace reported terminal output.
    pub changed: bool,
    /// Detached dock slots the caller must forget in the dock, then persist.
    pub detached: Vec<WorkspaceTerminalId>,
}

impl<R: TerminalRuntime> TerminalRegistry<R> {
    /// Read the original retained panel without admitting another launch.
    pub fn get(
        &self,
        workspace: &WorkspaceId,
        id: &WorkspaceTerminalId,
    ) -> Option<&Entity<TerminalPanel<R>>> {
        self.panels.get(&(workspace.clone(), id.clone()))
    }
    pub fn settlements(&self, cx: &App) -> Vec<crate::settlement::StartSettlement<R>> {
        self.panels()
            .map(|panel| panel.read(cx).settlement())
            .collect()
    }
    pub fn get_or_insert_with(
        &mut self,
        workspace: WorkspaceId,
        id: WorkspaceTerminalId,
        create: impl FnOnce() -> Entity<TerminalPanel<R>>,
    ) -> Entity<TerminalPanel<R>> {
        self.panels
            .entry((workspace, id))
            .or_insert_with(create)
            .clone()
    }
    /// Reuse a retained panel without admitting another launch. Failed admission
    /// leaves the key vacant, so a later explicit attempt can still succeed.
    pub fn get_or_try_insert_with<E>(
        &mut self,
        workspace: WorkspaceId,
        id: WorkspaceTerminalId,
        create: impl FnOnce() -> Result<Entity<TerminalPanel<R>>, E>,
    ) -> Result<Entity<TerminalPanel<R>>, E> {
        use std::collections::hash_map::Entry;
        match self.panels.entry((workspace, id)) {
            Entry::Occupied(entry) => Ok(entry.get().clone()),
            Entry::Vacant(entry) => Ok(entry.insert(create()?).clone()),
        }
    }
    /// Terminal identities of the active workspace whose shell exited and whose
    /// automatic close no owner claimed yet. Each identity is reported once; the
    /// caller turns it into the same close request as the tab's close control.
    pub fn exited(&mut self, active: &WorkspaceId, cx: &mut App) -> Vec<WorkspaceTerminalId> {
        let mut exited = Vec::new();
        for ((workspace, id), panel) in &self.panels {
            if workspace == active && panel.update(cx, |panel, _| panel.claim_exit_close()) {
                exited.push(id.clone());
            }
        }
        exited
    }
    /// Launch admission: a closing application, an in-flight deferred close, and
    /// a committing workspace switch each refuse another terminal.
    pub fn admits_launch(&self, closing: bool, workspace_switch_committing: bool) -> bool {
        !(closing || self.shutdown_started || workspace_switch_committing)
    }
    pub fn close(&mut self, workspace: &WorkspaceId, id: &WorkspaceTerminalId, cx: &mut App) {
        if let Some(panel) = self.panels.remove(&(workspace.clone(), id.clone())) {
            self.retiring.retire(panel, cx);
        }
    }
    /// Native selection metadata is durable for hidden workspaces too. Output
    /// changes do not participate and never schedule persistence here.
    pub fn restore_changes(&mut self, cx: &mut App) -> Vec<WorkspaceId> {
        let mut changed = Vec::new();
        for ((workspace, _), panel) in &self.panels {
            if panel.update(cx, |panel, _| panel.restore_changed())
                && self
                    .restore_retry
                    .get(workspace)
                    .is_none_or(|deadline| Instant::now() >= *deadline)
                && !changed.contains(workspace)
            {
                changed.push(workspace.clone());
            }
        }
        changed
    }
    /// Called only after the owner accepted a capture of this workspace.
    pub fn defer_restore_capture(&mut self, workspace: &WorkspaceId) {
        self.restore_retry
            .insert(workspace.clone(), Instant::now() + Duration::from_secs(1));
    }
    pub fn acknowledge_restore_capture(&mut self, workspace: &WorkspaceId, cx: &mut App) {
        self.restore_retry.remove(workspace);
        for ((owner, _), panel) in &self.panels {
            if owner == workspace {
                panel.update(cx, |panel, _| panel.acknowledge_restore_capture());
            }
        }
    }
    /// Refresh only retained managed leaves in an original close capture. Native
    /// Session leaves and every layout decision remain at their original checkpoint.
    pub fn refresh_restore_capture(
        &self,
        workspace: &WorkspaceId,
        state: &mut gpui_kit::component::dock::DockAreaState,
        cx: &App,
    ) -> bool {
        use gpui_kit::component::dock::{BasePanel as _, DockState, PanelInfo, PanelState};
        use octarium_domain::workspace::{
            DecodedPanelPayload, TERMINAL_PANEL_NAME, WorkspacePanelPayload, decode_panel_payload,
        };
        fn visit<R: TerminalRuntime>(
            registry: &TerminalRegistry<R>,
            workspace: &WorkspaceId,
            node: &mut PanelState,
            cx: &App,
        ) -> bool {
            let mut changed = false;
            if node.panel_name == TERMINAL_PANEL_NAME
                && node.children.is_empty()
                && let PanelInfo::Panel(value) = &node.info
                && let Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::ManagedTerminal {
                    id,
                    ..
                })) = decode_panel_payload(value)
                && let Some(panel) = registry.get(workspace, &id)
            {
                let latest = panel.read(cx).dump(cx);
                if *node != latest {
                    *node = latest;
                    changed = true;
                }
            }
            for child in &mut node.children {
                changed |= visit(registry, workspace, child, cx);
            }
            changed
        }
        let mut changed = visit(self, workspace, &mut state.center, cx);
        for side in [
            &mut state.left_dock,
            &mut state.right_dock,
            &mut state.bottom_dock,
        ]
        .into_iter()
        .flatten()
        {
            let mut root = side.panel().clone();
            if visit(self, workspace, &mut root, cx) {
                *side = DockState::new(root, side.placement(), side.size(), side.open());
                changed = true;
            }
        }
        changed
    }
    pub fn poll(&mut self, active: &WorkspaceId, cx: &mut App) -> bool {
        self.retiring.poll(cx);
        self.poll_active(active, cx)
    }
    /// Explicit resource closes remove retained panels, including hidden
    /// workspaces. A panel of the active workspace whose dock slot vanished is a
    /// detached slot the caller must forget; a panel whose workspace closed is
    /// not. Retention until cleanup and active-only change polling match `poll`.
    pub fn reconcile(
        &mut self,
        active: &WorkspaceId,
        is_retained_workspace: impl Fn(&WorkspaceId) -> bool,
        mounted: Option<&HashMap<WorkspaceTerminalId, bool>>,
        cx: &mut App,
    ) -> Reconciliation {
        let mut outcome = Reconciliation::default();
        if self.panels.is_empty() {
            self.retiring.poll(cx);
            return outcome;
        }
        let mut retired = Vec::new();
        self.panels.retain(|(workspace, id), panel| {
            let detached =
                workspace == active && mounted.is_some_and(|slots| !slots.contains_key(id));
            if is_retained_workspace(workspace) && !detached {
                return true;
            }
            panel.update(cx, |panel, _| panel.request_close());
            retired.push((panel.clone(), detached.then(|| id.clone())));
            false
        });
        for (panel, detached) in retired {
            if let Some(id) = detached {
                outcome.detached.push(id);
            }
            self.retiring.retire(panel, cx);
        }
        self.retiring.poll(cx);
        outcome.changed = self.poll_active(active, cx);
        outcome
    }
    /// Includes hidden and already retiring terminals; the caller must await starts
    /// before collecting runtimes and calling shutdown_until on a worker.
    pub fn panels(&self) -> impl Iterator<Item = &Entity<TerminalPanel<R>>> {
        self.panels.values().chain(self.retiring.panels.iter())
    }
    /// Retained runtimes, including hidden and already retiring terminals.
    pub fn runtimes(&self, cx: &App) -> Vec<Arc<R>> {
        self.panels()
            .filter_map(|panel| panel.read(cx).runtime().cloned())
            .collect()
    }
    /// Mark every retained terminal closing and hand out its pending start task.
    /// A start still being composed must also be owned before the process exits.
    pub fn begin_deferred_close(&mut self, cx: &mut App) -> DeferredClose {
        if (self.panels.is_empty() && self.retiring.is_empty()) || self.shutdown_ready {
            return DeferredClose::NotNeeded;
        }
        if self.shutdown_started {
            return DeferredClose::InProgress;
        }
        self.shutdown_started = true;
        let starts = self
            .panels
            .values()
            .chain(self.retiring.panels.iter())
            .filter_map(|panel| {
                panel.update(cx, |panel, _| {
                    panel.request_close();
                    panel.take_start_task()
                })
            })
            .collect();
        DeferredClose::Started { starts }
    }
    /// Blocking worker step; only call after every pending start was awaited.
    pub fn shutdown_all(&self, cx: &App, deadline: Instant) -> Result<(), String> {
        shutdown_runtimes(self.runtimes(cx), deadline)
    }
    /// Success becomes readiness; a failure leaves the retained panels for retry
    /// and the caller to report.
    pub fn finish_deferred_close(&mut self, result: Result<(), String>) -> Result<(), String> {
        if result.is_ok() {
            self.shutdown_ready = true;
        }
        result
    }
    fn poll_active(&mut self, active: &WorkspaceId, cx: &mut App) -> bool {
        let mut changed = false;
        for ((workspace, _), panel) in &self.panels {
            if workspace == active {
                changed |= panel.update(cx, |panel, cx| panel.poll(cx));
            }
        }
        changed
    }
}

/// `starts` belong to every retained panel, including a shell still being
/// composed; runtimes are collected only after they completed so nothing is
/// missed. A worker thread shuts every runtime down under one shared deadline
/// computed once that point was reached.
pub async fn deferred_shutdown<R: TerminalRuntime>(
    starts: Vec<Task<()>>,
    executor: BackgroundExecutor,
    runtimes: impl FnOnce() -> Vec<Arc<R>>,
) -> Result<(), String> {
    for start in starts {
        start.await;
    }
    let runtimes = runtimes();
    executor
        .spawn(async move {
            let deadline = Instant::now() + SHUTDOWN_DEADLINE;
            shutdown_runtimes(runtimes, deadline)
        })
        .await
}

/// Every runtime receives the same deadline; failures are aggregated into one
/// message instead of hiding later ones behind the first.
pub fn shutdown_runtimes<R: TerminalRuntime>(
    runtimes: Vec<Arc<R>>,
    deadline: Instant,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for runtime in runtimes {
        if let Err(error) = runtime.shutdown_until(deadline) {
            failures.push(error);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

pub struct RetiringTerminals<R: TerminalRuntime> {
    panels: Vec<Entity<TerminalPanel<R>>>,
}
impl<R: TerminalRuntime> Default for RetiringTerminals<R> {
    fn default() -> Self {
        Self { panels: Vec::new() }
    }
}
impl<R: TerminalRuntime> RetiringTerminals<R> {
    pub fn retire(&mut self, panel: Entity<TerminalPanel<R>>, cx: &mut App) {
        panel.update(cx, |panel, _| panel.request_close());
        self.panels.push(panel);
    }
    pub fn poll(&mut self, cx: &App) {
        self.panels
            .retain(|panel| !panel.read(cx).cleanup_finished());
    }
    pub fn is_empty(&self) -> bool {
        self.panels.is_empty()
    }
}

#[cfg(test)]
mod tests;
