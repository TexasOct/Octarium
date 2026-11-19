//! Window-owned workspace layouts. Disk contains logical tabs, never runtime receipts.
#[cfg(test)]
mod tests;
mod topology;
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use octarium_api::{SessionKey, WorkspaceKey};
use octarium_domain::workspace::{
    DecodedPanelPayload, PanelSnapshotInfo, WorkspacePanelPayload, decode_panel_payload,
};
use octarium_store::workspaces::{
    dock::{WorkspaceSnapshot, encode_panel_snapshot},
    layout::{DesktopLayout, FocusTarget, LayoutFocus, LayoutNode},
};
use octarium_ui_settings::preferences::LocalStateHandle;

use crate::nsh::window::{
    LeafId, Status, Tiling, ViewState,
    pane::{
        item::PaneItem,
        placement::{Placements, ResourceIdentity, ResourcePlacementId},
        projection::Pane,
    },
};

#[derive(Default)]
struct Retained {
    active: Option<WorkspaceKey>,
    snapshots: HashMap<WorkspaceKey, WorkspaceSnapshot>,
    saved: Option<DesktopLayout>,
    pending: Option<(DesktopLayout, Instant)>,
    startup_checked: bool,
    terminal_hints_loaded: bool,
    focus_pending: Option<LayoutFocus>,
    navigation_pending: Option<WorkspaceKey>,
}
impl Retained {
    fn snapshot(&self, state: &ViewState, workspace: &WorkspaceKey) -> Option<DesktopLayout> {
        let mut layout = state.try_dock_snapshot(workspace)?;
        // Mounting a native target and its focus acknowledgement are asynchronous.
        // A temporary pane fallback must not overwrite the saved content target.
        if let Some(focus) = &self.focus_pending
            && focus.leaf == layout.active_leaf
            && state
                .focused_content
                .with_untracked(|focused| focused.is_none())
        {
            layout.focus = Some(focus.clone());
        }
        Some(layout)
    }

    fn capture(&mut self, local: &LocalStateHandle) -> Result<(), String> {
        let Some(key) = self.active.as_ref() else {
            return Ok(());
        };
        let Some((layout, _)) = self.pending.as_ref() else {
            return Ok(());
        };
        let Some(snapshot) = self.snapshots.get_mut(key) else {
            return Ok(());
        };
        let mut next = snapshot.clone();
        next.desktop_layout = Some(layout.clone());
        local.save_workspace(key.clone(), next.clone(), Vec::new())?;
        *snapshot = next;
        self.saved = Some(layout.clone());
        self.pending = None;
        Ok(())
    }
}

impl ViewState {
    /// Restore before reconciling defaults. A separate workspace tree keeps parked
    /// resources out of another workspace's split/collapse transaction.
    pub(crate) fn install_local_topology(&self, local: LocalStateHandle) {
        if let Some(connection) = &self.connection {
            connection.install_local_preferences(local.clone());
        }
        let retained = Rc::new(RefCell::new(Retained::default()));
        let checkpoint_state = self.clone();
        let checkpoint_retained = retained.clone();
        let checkpoint_local = local.clone();
        *self.layout_checkpoint.borrow_mut() = Some(Rc::new(move || {
            let mut retained = checkpoint_retained.borrow_mut();
            if let Some(workspace) = retained.active.as_ref()
                && checkpoint_state
                    .model
                    .with_untracked(|m| m.selected.as_ref() == Some(workspace))
            {
                let Some(layout) = retained.snapshot(&checkpoint_state, workspace) else {
                    return;
                };
                retained.pending = Some((layout, Instant::now()));
                if let Err(error) = retained.capture(&checkpoint_local) {
                    checkpoint_state.model.update(|m| m.error = Some(error));
                }
            }
        }));
        let closing = retained.clone();
        let closing_local = local.clone();
        let final_state = self.clone();
        cleanup(move || {
            let mut retained = closing.borrow_mut();
            if let Some(workspace) = retained.active.as_ref()
                && final_state
                    .model
                    .with_untracked(|model| model.selected.as_ref() == Some(workspace))
                && let Some(layout) = retained.snapshot(&final_state, workspace)
            {
                retained.pending = Some((layout, Instant::now()));
            }
            let _ = retained.capture(&closing_local);
            final_state.layout_checkpoint.borrow_mut().take();
        });
        let state = self.clone();
        set_interval(Duration::from_millis(100), move || {
            let Some(document) = local.document() else {
                // Hydration failure must not disable ordinary logical tabs. Do not
                // save a default layout over an unavailable preference document.
                state.reconcile_dock_tabs();
                return;
            };
            if state.navigation_blocked() || !state.closes.with_untracked(|q| q.requests.is_empty())
            {
                return;
            }
            let model = state.model.get_untracked();
            let mut retained = retained.borrow_mut();
            if !retained.terminal_hints_loaded {
                if let Some(connection) = &state.connection {
                    for backend in &document.backends {
                        for (id, snapshot) in &backend.snapshots {
                            if let Some(layout) = &snapshot.desktop_layout {
                                fn terminal(
                                    node: &LayoutNode,
                                ) -> Option<octarium_domain::workspace::WorkspaceTerminalId>
                                {
                                    match node {
                                        LayoutNode::Split { first, second, .. } => {
                                            terminal(first).or_else(|| terminal(second))
                                        }
                                        LayoutNode::Leaf { tabs, .. } => {
                                            tabs.iter().find_map(|tab| {
                                                let PanelSnapshotInfo::Panel(value) = &tab.info
                                                else {
                                                    return None;
                                                };
                                                match decode_panel_payload(value).ok()? {
                                                    DecodedPanelPayload::Known(
                                                        WorkspacePanelPayload::Terminal(id),
                                                    ) => Some(id),
                                                    _ => None,
                                                }
                                            })
                                        }
                                    }
                                }
                                if let Some(terminal) = terminal(&layout.root) {
                                    connection.restore_terminal_identity(
                                        WorkspaceKey {
                                            backend: backend.backend_id.clone(),
                                            workspace: id.clone(),
                                        },
                                        terminal,
                                    );
                                }
                            }
                        }
                    }
                }
                retained.terminal_hints_loaded = true;
            }
            if !retained.startup_checked {
                if model.selected.is_some() {
                    retained.startup_checked = true; // Explicit early user selection wins.
                } else if !model.workspaces.is_empty() {
                    retained.startup_checked = true;
                    if let Some(saved) = document.active_workspace.as_ref()
                        && model.workspaces.iter().any(|row| &row.key == saved)
                    {
                        let saved = saved.clone();
                        drop(retained);
                        state.select_workspace(saved);
                        return;
                    }
                }
            }
            if let Some(error) = local.error() {
                state.model.update(|model| model.error = Some(error));
            }
            if retained.active != model.selected
                && let Err(error) = retained.capture(&local)
            {
                state.model.update(|m| m.error = Some(error));
                return;
            }
            if !matches!(model.status, Status::Observing) {
                return;
            }
            let Some(workspace) = model.selected.clone() else {
                return;
            };
            let Some(binding) = state.connection.as_ref().and_then(|c| c.terminal()) else {
                return;
            };
            if binding.authority_request != model.request {
                return;
            }
            let before = state.active_selection_revision();
            if retained.active.as_ref() != Some(&workspace) {
                let snapshot = retained
                    .snapshots
                    .get(&workspace)
                    .cloned()
                    .or_else(|| {
                        document
                            .backends
                            .iter()
                            .find(|b| b.backend_id == workspace.backend)
                            .and_then(|b| b.snapshots.get(&workspace.workspace))
                            .cloned()
                    })
                    .unwrap_or_else(|| {
                        WorkspaceSnapshot::for_workspace(
                            workspace.workspace.clone(),
                            binding.scope.root(),
                        )
                    });
                if let Some(layout) = &snapshot.desktop_layout {
                    if let Err(error) = state.restore_dock(&workspace, layout) {
                        // Preserve unsupported/unknown payloads rather than silently rewriting
                        // them.
                        state.model.update(|m| m.error = Some(error));
                        return;
                    }
                } else {
                    state
                        .restore_dock(&workspace, &topology::snapshot(&Tiling::default()))
                        .expect("empty layout");
                }
                retained.navigation_pending = Some(workspace.clone());
                state.focused_content.set(None);
                retained.focus_pending = snapshot
                    .desktop_layout
                    .as_ref()
                    .and_then(|layout| layout.focus.clone())
                    .or_else(|| {
                        Some(LayoutFocus {
                            leaf: state.topology.with_untracked(|tree| tree.active().0 as u32),
                            target: FocusTarget::Pane,
                        })
                    });
                retained.saved = snapshot.desktop_layout.clone();
                retained.snapshots.insert(workspace.clone(), snapshot);
                retained.active = Some(workspace.clone());
                retained.pending = None;
            }
            if let Some(workspace) = retained.navigation_pending.as_ref() {
                match local.save_active_workspace(workspace.clone()) {
                    Ok(()) => retained.navigation_pending = None,
                    Err(error) => state.model.update(|m| m.error = Some(error)),
                }
            }
            state.reconcile_dock_tabs();
            if let Some(focus) = &retained.focus_pending
                && (state.topology.with_untracked(|tree| tree.active().0 as u32) != focus.leaf
                    || state
                        .focused_content
                        .with_untracked(|focused| focused.is_some())
                    || state.restore_content_focus(&workspace, focus))
            {
                retained.focus_pending = None;
            }
            let focus_pending = retained.focus_pending.is_some();
            let layout_ready = match state.layout_ready.get_untracked() {
                Some(ready) if ready.request == model.request => super::workspace::LayoutReady {
                    focus_pending,
                    ..ready
                },
                _ => super::workspace::LayoutReady {
                    request: model.request,
                    before,
                    after: state.active_selection_revision(),
                    focus_pending,
                },
            };
            state.layout_ready.set(Some(layout_ready));
            let Some(layout) = retained.snapshot(&state, &workspace) else {
                return;
            };
            if retained.saved.as_ref() == Some(&layout) {
                retained.pending = None;
            } else if retained
                .pending
                .as_ref()
                .is_none_or(|(candidate, _)| candidate != &layout)
            {
                retained.pending = Some((layout, Instant::now()));
            } else if retained
                .pending
                .as_ref()
                .is_some_and(|(_, since)| since.elapsed() >= Duration::from_millis(300))
                && let Err(error) = retained.capture(&local)
            {
                state.model.update(|m| m.error = Some(error));
            }
        });
    }

    #[cfg(test)]
    fn dock_snapshot(&self, workspace: &WorkspaceKey) -> DesktopLayout {
        self.try_dock_snapshot(workspace)
            .expect("all retained terminal owners available")
    }
    fn try_dock_snapshot(&self, workspace: &WorkspaceKey) -> Option<DesktopLayout> {
        let mut layout = self.topology.with_untracked(topology::snapshot);
        fn fill(state: &ViewState, node: &mut LayoutNode) -> Option<()> {
            match node {
                LayoutNode::Split { first, second, .. } => {
                    fill(state, first)?;
                    fill(state, second)?;
                }
                LayoutNode::Leaf { id, tabs, selected } => {
                    let pane = Pane::new(&state.for_leaf(*id as usize));
                    let items = pane.items().get_untracked();
                    *selected = pane
                        .selected()
                        .get_untracked()
                        .and_then(|item| items.iter().position(|i| i == &item))
                        .or_else(|| (!items.is_empty()).then_some(0));
                    *tabs = items
                        .iter()
                        .map(|item| {
                            Some(encode_panel_snapshot(&match item {
                                PaneItem::Session(key) => {
                                    WorkspacePanelPayload::Session(key.session.clone())
                                }
                                PaneItem::File(file) => WorkspacePanelPayload::File(file.clone()),
                                PaneItem::Terminal(request) => {
                                    let b =
                                        state.connection.as_ref()?.retained_terminal(*request)?;
                                    let id = b.scope.terminal().clone();
                                    match b.agent_intent.map(|intent| {
                                        match b
                                            .controller
                                            .latest()
                                            .and_then(|v| v.resume_selection.clone())
                                        {
                                            Some(locator) => intent.with_locator(locator),
                                            None => intent,
                                        }
                                    }) {
                                        Some(restore) => {
                                            WorkspacePanelPayload::ManagedTerminal { id, restore }
                                        }
                                        None => WorkspacePanelPayload::Terminal(id),
                                    }
                                }
                            }))
                        })
                        .collect::<Option<Vec<_>>>()?;
                }
            }
            Some(())
        }
        fill(self, &mut layout.root)?;
        layout.closed_session_tab_ids = self.closed_tabs.with_untracked(|closed| {
            let mut ids: Vec<_> = closed
                .iter()
                .filter_map(|(key, item)| match item {
                    PaneItem::Session(session) if key == workspace => Some(session.session.clone()),
                    _ => None,
                })
                .collect();
            ids.sort_by(|a, b| a.0.cmp(&b.0));
            ids.dedup();
            ids
        });
        layout.focus = self
            .focused_content
            .with_untracked(|focused| {
                focused
                    .as_ref()
                    .filter(|(key, focus)| key == workspace && focus.leaf == layout.active_leaf)
                    .map(|(_, focus)| focus.clone())
            })
            .or({
                Some(LayoutFocus {
                    leaf: layout.active_leaf,
                    target: FocusTarget::Pane,
                })
            });
        Some(layout)
    }

    fn restore_dock(&self, workspace: &WorkspaceKey, layout: &DesktopLayout) -> Result<(), String> {
        let mut tree = topology::restore(layout)?;
        let mut placements = self.placements.get_untracked();
        placements
            .destinations
            .retain(|(key, _), _| key != workspace);
        placements
            .unopened_files
            .retain(|(key, _)| key != workspace);
        // Validate the complete payload set before allocating any runtime owner.
        fn validate(
            node: &LayoutNode,
            seen: &mut Vec<WorkspacePanelPayload>,
        ) -> Result<(), String> {
            match node {
                LayoutNode::Split { first, second, .. } => {
                    validate(first, seen)?;
                    validate(second, seen)?;
                }
                LayoutNode::Leaf { tabs, .. } => {
                    for tab in tabs {
                        let PanelSnapshotInfo::Panel(value) = &tab.info else {
                            return Err("unsupported desktop tab".into());
                        };
                        let DecodedPanelPayload::Known(payload) =
                            decode_panel_payload(value).map_err(|e| e.to_string())?
                        else {
                            return Err(
                                "Saved desktop contains unsupported tabs; original layout retained"
                                    .into(),
                            );
                        };
                        if let WorkspacePanelPayload::ManagedTerminal { restore, .. } = &payload
                            && restore.kind().is_none()
                        {
                            return Err(
                                "Saved terminal agent is unsupported; original layout retained"
                                    .into(),
                            );
                        }
                        if seen.iter().any(|p| p == &payload || matches!((p, &payload), (WorkspacePanelPayload::Terminal(a) | WorkspacePanelPayload::ManagedTerminal { id: a, .. }, WorkspacePanelPayload::Terminal(b) | WorkspacePanelPayload::ManagedTerminal { id: b, .. }) if a == b)) { return Err("duplicate saved desktop tab".into()); }
                        seen.push(payload);
                    }
                }
            }
            Ok(())
        }
        validate(&layout.root, &mut Vec::new())?;
        fn decode(
            state: &ViewState,
            workspace: &WorkspaceKey,
            node: &LayoutNode,
            placements: &mut Placements,
        ) -> Result<(), String> {
            match node {
                LayoutNode::Split { first, second, .. } => {
                    decode(state, workspace, first, placements)?;
                    decode(state, workspace, second, placements)?;
                }
                LayoutNode::Leaf { id, tabs, selected } => {
                    let destination = placements
                        .destinations
                        .entry((workspace.clone(), LeafId(*id as usize)))
                        .or_default();
                    for tab in tabs {
                        let PanelSnapshotInfo::Panel(value) = &tab.info else {
                            return Err("unsupported desktop tab".into());
                        };
                        let item = match decode_panel_payload(value).map_err(|e| e.to_string())? {
                            DecodedPanelPayload::Known(WorkspacePanelPayload::Session(session)) => {
                                PaneItem::Session(SessionKey {
                                    workspace: workspace.clone(),
                                    session,
                                })
                            }
                            DecodedPanelPayload::Known(WorkspacePanelPayload::File(file)) => {
                                placements
                                    .unopened_files
                                    .insert((workspace.clone(), file.clone()));
                                PaneItem::File(file)
                            }
                            DecodedPanelPayload::Known(WorkspacePanelPayload::Terminal(
                                terminal,
                            )) => {
                                let binding = state
                                    .connection
                                    .as_ref()
                                    .ok_or("Terminal workspace unavailable")?
                                    .ensure_terminal(terminal)?;
                                PaneItem::Terminal(binding.request)
                            }
                            DecodedPanelPayload::Known(
                                WorkspacePanelPayload::ManagedTerminal { id, restore },
                            ) => {
                                let binding = state
                                    .connection
                                    .as_ref()
                                    .ok_or("Terminal workspace unavailable")?
                                    .ensure_managed_terminal(id, restore)?;
                                PaneItem::Terminal(binding.request)
                            }
                            _ => return Err(
                                "Saved desktop contains unsupported tabs; original layout retained"
                                    .into(),
                            ),
                        };
                        if placements_placeholder_duplicate(&destination.items, &item) {
                            return Err("duplicate saved desktop tab".into());
                        }
                        if let PaneItem::Terminal(request) = &item {
                            placements.resources.insert(
                                ResourcePlacementId {
                                    workspace: workspace.clone(),
                                    identity: ResourceIdentity::Terminal {
                                        binding_request: *request,
                                    },
                                },
                                LeafId(*id as usize),
                            );
                        }
                        destination.items.push(item);
                    }
                    destination.selected =
                        selected.and_then(|index| destination.items.get(index).cloned());
                }
            }
            Ok(())
        }
        decode(self, workspace, &layout.root, &mut placements)?;
        let mut seen = Vec::new();
        for ((key, _), tabs) in &placements.destinations {
            if key != workspace {
                continue;
            }
            for item in &tabs.items {
                if seen.contains(item) {
                    return Err("duplicate saved desktop tab".into());
                }
                seen.push(item.clone());
            }
        }
        let count = tree.leaves().iter().map(|id| id.0 + 1).max().unwrap_or(1);
        while self.leaves.with_untracked(Vec::len) < count {
            self.append_leaf(LeafId(self.leaves.with_untracked(Vec::len)));
        }
        // Rebind observed identities to the restored logical owners. Keep parked
        // workspace custody intact; never synthesize runtime identities from disk.
        let destinations = placements.destinations.clone();
        placements.resources.retain(|resource, leaf| {
            if &resource.workspace != workspace {
                return true;
            }
            let item = match &resource.identity {
                ResourceIdentity::Session { key, .. } => PaneItem::Session(key.clone()),
                ResourceIdentity::File { file, .. } => PaneItem::File(file.clone()),
                ResourceIdentity::Terminal { binding_request } => {
                    PaneItem::Terminal(*binding_request)
                }
            };
            if let Some(((_, owner), _)) = destinations
                .iter()
                .find(|((key, _), tabs)| key == workspace && tabs.items.contains(&item))
            {
                *leaf = *owner;
                true
            } else {
                false
            }
        });
        placements
            .canonical
            .retain(|_, resource| placements.resources.contains_key(resource));
        placements.editor = placements
            .canonical
            .get(&crate::nsh::window::pane::placement::CanonicalHost::Editor)
            .and_then(|r| placements.resources.get(r))
            .copied();
        placements.terminal = placements
            .canonical
            .get(&crate::nsh::window::pane::placement::CanonicalHost::Terminal)
            .and_then(|r| placements.resources.get(r))
            .copied();
        // Never recycle retired registry indices when restoring a smaller tree.
        tree.reserve_leaf_ids(self.leaves.with_untracked(Vec::len));
        batch(|| {
            self.closed_tabs.update(|closed| {
                closed.retain(|(key, _)| key != workspace);
                closed.extend(layout.closed_session_tab_ids.iter().map(|session| {
                    (
                        workspace.clone(),
                        PaneItem::Session(SessionKey {
                            workspace: workspace.clone(),
                            session: session.clone(),
                        }),
                    )
                }));
            });
            self.placements.set(placements);
            self.topology.set(tree);
            self.restore_leaf_selections(workspace);
        });
        // Restore is an explicit logical open, not a native mount. Admit only
        // after the complete validated layout has been published. The controller
        // retains original launch/attach custody across hydration/reconciliation.
        for tab in seen {
            if let PaneItem::Terminal(request) = tab
                && let Some(binding) = self
                    .connection
                    .as_ref()
                    .and_then(|c| c.retained_terminal(request))
            {
                binding
                    .controller
                    .launch_once(binding.request, binding.scope, binding.opener)?;
            }
        }
        Ok(())
    }

    pub(crate) fn collapse_empty_panes(&self) {
        let Some(workspace) = self.model.with_untracked(|m| m.selected.clone()) else {
            return;
        };
        let mut tree = self.topology.get_untracked();
        let mut placements = self.placements.get_untracked();
        for id in tree.leaves() {
            if tree.leaves().len() <= 1 {
                break;
            }
            if placements
                .destinations
                .get(&(workspace.clone(), id))
                .is_none_or(|tabs| tabs.items.is_empty())
            {
                tree.retire(id);
                placements.destinations.remove(&(workspace.clone(), id));
            }
        }
        batch(|| {
            self.topology.set(tree);
            self.placements.set(placements);
            self.restore_leaf_selections(&workspace);
        });
    }

    fn restore_leaf_selections(&self, workspace: &WorkspaceKey) {
        for id in self.topology.with_untracked(Tiling::leaves) {
            let owner = self.for_leaf(id.0);
            let item = self.placements.with_untracked(|p| {
                p.destinations
                    .get(&(workspace.clone(), id))
                    .and_then(|d| d.selected.clone())
            });
            owner.selected.set(match &item {
                Some(PaneItem::Session(key)) => Some(key.clone()),
                _ => None,
            });
            owner
                .session_surface
                .set(matches!(item, Some(PaneItem::Session(_))));
        }
    }

    /// Reconcile logical tabs. Missing saved sessions are re-admitted through
    /// retained Open receipts; native mounts and reconciliation never launch.
    pub(crate) fn reconcile_dock_tabs(&self) {
        if self.navigation_blocked() || !self.closes.with_untracked(|q| q.requests.is_empty()) {
            return;
        }
        let model = self.model.get_untracked();
        if !matches!(model.status, Status::Observing) {
            return;
        }
        let Some(workspace) = model.selected.clone() else {
            return;
        };
        let mut next = self.placements.get_untracked();
        let tree = self.topology.get_untracked();
        let mut changed = false;
        // A fresh daemon has no retained SessionRows. Absence is not deletion:
        // reopen saved logical identities so the service restores the durable
        // native binding, then let ordinary observation supply row authority.
        if let (Some(connection), Some(service)) = (&self.connection, &model.service) {
            for ((key, leaf), tabs) in &next.destinations {
                if key != &workspace || !tree.contains(*leaf) {
                    continue;
                }
                for item in &tabs.items {
                    let PaneItem::Session(session) = item else {
                        continue;
                    };
                    if session.workspace != workspace
                        || model.sessions.iter().any(|row| &row.key == session)
                        || self.closed_tabs.with_untracked(|closed| {
                            closed.contains(&(workspace.clone(), item.clone()))
                        })
                    {
                        continue;
                    }
                    // A full mailbox is retried on the next pass; admitted
                    // attempts deduplicate by request + full service identity.
                    let _ = connection.sessions().restore(
                        model.request,
                        service.clone(),
                        session.clone(),
                    );
                }
            }
        }
        for row in &model.sessions {
            let item = PaneItem::Session(row.key.clone());
            // Only the adapter's exact-source verdict can remove a stale tab.
            // NotOpen, a missing snapshot, disconnect and read failures cannot.
            if row.key.workspace == workspace
                && model.service.is_some()
                && row.incarnation.is_some()
                && row.generation.is_none()
                && matches!(row.state, octarium_domain::RuntimeState::Dormant)
                && row.composer.durable_revision.is_some()
                && row.composer.all_drafts_empty
                && row.composer.text.is_empty()
                && row.composer.attachments.is_empty()
                && row.composer.images.is_empty()
                && !row.composer.pending
                && !self
                    .session_hosts()
                    .iter()
                    .any(|host| host.id.key == row.key && host.composer.retention_pending())
                && row.history_error.as_ref().is_some_and(|error| {
                    error.code == octarium_api::ErrorCode::SourceMissing
                        && error.resource.as_deref()
                            == Some(&octarium_api::identity::ResourceKey::Session(
                                row.key.clone(),
                            ))
                })
            {
                for ((key, _), tabs) in &mut next.destinations {
                    if key != &workspace {
                        continue;
                    }
                    let before = tabs.items.len();
                    tabs.items.retain(|known| known != &item);
                    changed |= before != tabs.items.len();
                    if tabs.selected.as_ref() == Some(&item) {
                        tabs.selected = tabs.items.first().cloned();
                    }
                }
                next.resources.retain(|resource, _| !matches!(&resource.identity, ResourceIdentity::Session { key, .. } if key == &row.key));
                self.closed_tabs.update(|closed| {
                    if !closed.contains(&(workspace.clone(), item.clone())) {
                        closed.push((workspace.clone(), item.clone()));
                    }
                });
                self.close_session_host(&row.key, row.incarnation);
                continue;
            }
            if self
                .closed_tabs
                .with_untracked(|closed| closed.contains(&(workspace.clone(), item.clone())))
            {
                continue;
            }
            let leaf = next
                .destinations
                .iter()
                .find_map(|((key, leaf), d)| {
                    (key == &workspace && tree.contains(*leaf) && d.items.contains(&item))
                        .then_some(*leaf)
                })
                .unwrap_or(tree.active());
            let tabs = next
                .destinations
                .entry((workspace.clone(), leaf))
                .or_default();
            if !tabs.items.contains(&item) {
                tabs.items.push(item.clone());
                changed = true;
            }
            if tabs.selected.is_none() {
                tabs.selected = Some(item);
                changed = true;
            }
            let resource = ResourcePlacementId {
                workspace: workspace.clone(),
                identity: ResourceIdentity::Session {
                    authority_request: model.request,
                    key: row.key.clone(),
                    service: model.service.clone(),
                    incarnation: row.incarnation,
                    generation: row.generation,
                    revision: row.revision,
                },
            };
            if next.resources.get(&resource) != Some(&leaf) {
                next.place_resource(resource, leaf);
                changed = true;
            }
        }
        if changed {
            batch(|| {
                self.placements.set(next);
                self.restore_leaf_selections(&workspace);
            });
        }
        // Only the selected session of each visible pane needs a native host.
        // Background tabs remain logical and do not send OpenSession.
        for id in tree.leaves() {
            let owner = self.for_leaf(id.0);
            match Pane::new(&owner).selected().get_untracked() {
                Some(PaneItem::Session(key))
                    if model.sessions.iter().any(|row| row.key == key)
                        && owner.selected_host().is_none() =>
                {
                    let active = self.topology.with_untracked(|tree| tree.active());
                    owner.admit_session(key);
                    self.topology.update(|tree| tree.focus(active));
                }
                Some(PaneItem::File(file)) => {
                    if let Some(editor) = owner.file_editor(&workspace) {
                        let view = editor.view();
                        let placed = self.placements.with_untracked(|p| p.resources.iter().any(|(r, leaf)| r.workspace == workspace && *leaf == id && matches!(&r.identity, ResourceIdentity::File { file: known, incarnation } if known == &file && view.documents.iter().any(|d| d.file == file && d.incarnation == *incarnation))));
                        if !placed && let Some(scope) = view.scope {
                            owner.restore_selected_file(scope, file);
                        }
                    }
                }
                Some(PaneItem::Terminal(request)) => {
                    let placed = self.placements.with_untracked(|p| {
                        p.resources.iter().any(|(r, leaf)| {
                            r.workspace == workspace
                                && *leaf == id
                                && matches!(r.identity, ResourceIdentity::Terminal { binding_request } if binding_request == request)
                        })
                    });
                    if !placed {
                        let active = self.topology.with_untracked(|tree| tree.active());
                        Pane::new(&owner).open(PaneItem::Terminal(request));
                        self.topology.update(|tree| tree.focus(active));
                    }
                }
                _ => (),
            }
        }
    }
}
fn placements_placeholder_duplicate(items: &[PaneItem], item: &PaneItem) -> bool {
    items.contains(item)
}
