//! A release is a local order edit, never a workspace selection or registry mutation.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use nsh_core::prelude::*;
use octarium_api::{ServiceId, WorkspaceKey, snapshots::RegistryVersion};
use octarium_domain::workspace::ProjectId;
use octarium_store::persistence::client_store::{
    Patch, ProjectKey, ProjectListOrderIntent, ProjectOrderIntent, Revision, Selector,
};

use super::{Mode, Row, Target, ViewState};
use crate::nsh::window::model::Model;

#[cfg(test)]
mod tests;

type RowElementKey = (ServiceId, u64, Target, usize);

#[derive(Clone, Debug, PartialEq)]
struct ProjectDisplacement {
    service: ServiceId,
    request: u64,
    moved: ProjectId,
    from_index: usize,
    target_index: usize,
    moved_stride: f32,
    project_indices: Rc<HashMap<ProjectId, usize>>,
}

#[derive(Clone, PartialEq)]
struct ProjectSettle {
    service: ServiceId,
    request: u64,
    project: ProjectId,
    offset_y: f32,
    animating: bool,
    settle_siblings: bool,
}

#[derive(Clone)]
struct ProjectGeometry {
    tops: Vec<f32>,
    bottoms: Vec<f32>,
    strides: Vec<f32>,
    midpoints: Vec<f32>,
    project_indices: Rc<HashMap<ProjectId, usize>>,
}

struct ProjectFlight {
    nonce: u64,
    moved: ProjectKey,
    service: ServiceId,
    request: u64,
    registry: Option<RegistryVersion>,
    revision: Revision,
    visible: Vec<ProjectKey>,
    from_index: usize,
    start_page_y: f32,
    last_page_y: f32,
    released: bool,
    geometry: Option<ProjectGeometry>,
    row: Row,
}

struct ProjectDrag {
    sequence: Cell<u64>,
    settle_sequence: Cell<u64>,
    flight: RefCell<Option<ProjectFlight>>,
    task: RefCell<Option<Spawned<()>>>,
    settle_task: RefCell<Option<Spawned<()>>>,
    settle_clear_task: RefCell<Option<Spawned<()>>>,
    displacement: Signal<Option<ProjectDisplacement>>,
    drag_delta: Signal<f32>,
    settle: Signal<Option<ProjectSettle>>,
}

impl Default for ProjectDrag {
    fn default() -> Self {
        Self {
            sequence: Cell::new(0),
            settle_sequence: Cell::new(0),
            flight: RefCell::new(None),
            task: RefCell::new(None),
            settle_task: RefCell::new(None),
            settle_clear_task: RefCell::new(None),
            displacement: signal(None),
            drag_delta: signal(0.0),
            settle: signal(None),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Targets {
    workspaces: Rc<RefCell<HashMap<WorkspaceKey, ElementRef>>>,
    row_elements: Rc<RefCell<HashMap<RowElementKey, ElementRef>>>,
    project_drag: Rc<ProjectDrag>,
}

struct Flight {
    project: ProjectKey,
    moved: WorkspaceKey,
    service: ServiceId,
    request: u64,
    registry: RegistryVersion,
    revision: Revision,
    visible: Vec<WorkspaceKey>,
}

impl Flight {
    fn begin(state: &ViewState, row: &Row, mode: Mode, rows: &[Row]) -> Option<Self> {
        if mode != Mode::Projects || state.navigation_blocked() || row.diagnostic.is_some() {
            return None;
        }
        let Target::Workspace(project, moved) = &row.target else {
            return None;
        };
        let service = row.service.clone()?;
        let registry = state.model.with_untracked(|m| {
            m.matches_registry(row.request, &service)
                .then(|| m.registry_version.clone())
                .flatten()
        })?;
        let project = ProjectKey {
            backend: service.backend.clone(),
            project: project.clone(),
        };
        let visible = rows
            .iter()
            .filter_map(|r| match &r.target {
                Target::Workspace(p, k)
                    if p == &project.project
                        && r.service.as_ref() == Some(&service)
                        && r.request == row.request
                        && r.diagnostic.is_none() =>
                {
                    Some(k.clone())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if !visible.contains(moved) {
            return None;
        }
        let saved = state
            .presentation
            .get()?
            .read(&Selector::order(project.clone()));
        let mut projected = visible.clone();
        let rank: HashMap<_, _> = saved
            .value
            .workspaces
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        projected.sort_by_key(|key| rank.get(&key.workspace).copied().unwrap_or(usize::MAX));
        if projected != visible {
            return None;
        }
        let revision = saved.revision;
        Some(Self {
            project,
            moved: moved.clone(),
            service,
            request: row.request,
            registry,
            revision,
            visible,
        })
    }

    fn apply(
        &self,
        state: &ViewState,
        row: &Row,
        mode: Mode,
        rows: &[Row],
        hit: &WorkspaceKey,
        after: bool,
    ) -> Result<bool, String> {
        let Some(current) = Self::begin(state, row, mode, rows) else {
            return Ok(false);
        };
        if self.project != current.project
            || self.moved != current.moved
            || self.request != current.request
            || self.service != current.service
            || self.registry != current.registry
            || self.visible != current.visible
            || self.revision != current.revision
            || hit == &self.moved
        {
            return Ok(false);
        }
        let Some(i) = self.visible.iter().position(|k| k == hit) else {
            return Ok(false);
        };
        let before = self.visible.get(i + usize::from(after)).cloned();
        use crate::runtime::workspace::controller::{
            ProjectScope,
            order::{Grouping, MoveWithinProject, OrderView},
        };
        let store = state.presentation.get().ok_or("Order store unavailable")?;
        let scope = ProjectScope {
            backend: self.project.backend.clone(),
            project: self.project.project.clone(),
        };
        let members = state.model.with_untracked(|m| {
            m.workspaces
                .iter()
                .filter(|r| r.key.backend == scope.backend)
                .map(|r| (r.key.workspace.clone(), r.project_id.clone()))
                .collect::<Vec<_>>()
        });
        let view = OrderView {
            grouping: Grouping::ByProject,
            project: &scope,
            registry_backend: &self.service.backend,
            visible: &members,
            revision: current.revision.0,
        };
        let plan = MoveWithinProject {
            project: scope.clone(),
            moved: self.moved.clone(),
            before,
            expected_order_revision: self.revision.0,
        };
        plan.validate(&view)
            .map_err(|e| format!("Workspace order: {e:?}"))?;
        store
            .submit(Patch::Order {
                project: self.project.clone(),
                expected: self.revision,
                intent: ProjectOrderIntent::Move {
                    moved: plan.moved,
                    before: plan.before,
                    visible: self.visible.clone(),
                },
            })
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}

fn registry_for_row(
    model: &Model,
    request: u64,
    service: &ServiceId,
) -> Option<Option<RegistryVersion>> {
    if model.matches_registry(request, service) {
        return Some(model.registry_version.clone());
    }
    if model.connected && model.request == request {
        return model
            .daemons
            .iter()
            .find(|d| !d.primary && d.connected && d.service.as_ref() == Some(service))
            .map(|d| d.registry_version.clone());
    }
    None
}

fn visible_projects_for_row(row: &Row, rows: &[Row]) -> Option<(ServiceId, Vec<ProjectKey>)> {
    let service = row.service.clone()?;
    let visible = rows
        .iter()
        .filter_map(|r| match &r.target {
            Target::Project(project)
                if r.service.as_ref() == Some(&service)
                    && r.request == row.request
                    && r.diagnostic.is_none() =>
            {
                Some(ProjectKey {
                    backend: service.backend.clone(),
                    project: project.clone(),
                })
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    Some((service, visible))
}

fn can_reorder_project(row: &Row, rows: &[Row]) -> bool {
    let Target::Project(project) = &row.target else {
        return false;
    };
    visible_projects_for_row(row, rows).is_some_and(|(_, visible)| {
        visible.len() >= 2 && visible.iter().any(|k| &k.project == project)
    })
}

fn row_project(row: &Row) -> Option<&ProjectId> {
    if row.diagnostic.is_some() {
        return None;
    }
    match &row.target {
        Target::Project(project)
        | Target::NewWorkspace(project)
        | Target::Workspace(project, _) => Some(project),
    }
}

fn compute_target_index(from_index: usize, pointer_y: f32, midpoints: &[f32]) -> usize {
    if let Some(j) = (from_index + 1..midpoints.len())
        .rev()
        .find(|&j| pointer_y >= midpoints[j])
    {
        j
    } else if let Some(j) = (0..from_index).find(|&j| pointer_y <= midpoints[j]) {
        j
    } else {
        from_index
    }
}

fn project_displacement(
    from_index: usize,
    target_index: usize,
    moved_stride: f32,
    index: usize,
) -> f32 {
    if from_index < target_index && from_index < index && index <= target_index {
        -moved_stride
    } else if target_index < from_index && target_index <= index && index < from_index {
        moved_stride
    } else {
        0.0
    }
}

fn clamp_drag_delta(raw_dy: f32, from_index: usize, tops: &[f32], bottoms: &[f32]) -> f32 {
    let min_dy = tops[0] - tops[from_index] - 8.0;
    let max_dy = bottoms[bottoms.len() - 1] - bottoms[from_index] + 8.0;
    raw_dy.clamp(min_dy, max_dy)
}

fn new_slot_top(from_index: usize, target_index: usize, tops: &[f32], strides: &[f32]) -> f32 {
    if target_index > from_index {
        (tops[target_index] + strides[target_index]) - strides[from_index]
    } else {
        tops[target_index]
    }
}

fn compute_geometry(
    visible: &[ProjectKey],
    tops: Vec<f32>,
    bottoms: Vec<f32>,
) -> Option<ProjectGeometry> {
    if tops.len() != visible.len() || bottoms.len() != visible.len() || visible.len() < 2 {
        return None;
    }
    let n = visible.len();
    let mut strides = Vec::with_capacity(n);
    let mut midpoints = Vec::with_capacity(n);
    for i in 0..n {
        let stride = if i + 1 < n {
            (tops[i + 1] - tops[i]).max(0.0)
        } else {
            (bottoms[i] - tops[i]).max(0.0)
        };
        strides.push(stride);
        midpoints.push(tops[i] + stride * 0.5);
    }
    let project_indices = Rc::new(
        visible
            .iter()
            .enumerate()
            .map(|(i, key)| (key.project.clone(), i))
            .collect(),
    );
    Some(ProjectGeometry {
        tops,
        bottoms,
        strides,
        midpoints,
        project_indices,
    })
}

impl ProjectFlight {
    fn begin(
        nonce: u64,
        state: &ViewState,
        row: &Row,
        mode: Mode,
        rows: &[Row],
        start_page_y: f32,
    ) -> Option<Self> {
        if mode != Mode::Projects || state.navigation_blocked() || row.diagnostic.is_some() {
            return None;
        }
        let Target::Project(moved_id) = &row.target else {
            return None;
        };
        let (service, visible) = visible_projects_for_row(row, rows)?;
        if visible.len() < 2 {
            return None;
        }
        let from_index = visible.iter().position(|k| &k.project == moved_id)?;
        let registry = state
            .model
            .with_untracked(|m| registry_for_row(m, row.request, &service))?;
        let saved = state
            .presentation
            .get()?
            .read(&Selector::project_order(service.backend.clone()));
        let mut projected = visible.clone();
        let rank: HashMap<_, _> = saved
            .value
            .projects
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        projected.sort_by_key(|key| rank.get(&key.project).copied().unwrap_or(usize::MAX));
        if projected != visible {
            return None;
        }
        Some(Self {
            nonce,
            moved: visible[from_index].clone(),
            service,
            request: row.request,
            registry,
            revision: saved.revision,
            visible,
            from_index,
            start_page_y,
            last_page_y: start_page_y,
            released: false,
            geometry: None,
            row: row.clone(),
        })
    }

    fn matches(&self, current: &Self) -> bool {
        self.moved == current.moved
            && self.service == current.service
            && self.request == current.request
            && self.registry == current.registry
            && self.revision == current.revision
            && self.visible == current.visible
            && self.from_index == current.from_index
    }

    fn apply_move(
        &self,
        state: &ViewState,
        mode: Mode,
        rows: &[Row],
        target_index: usize,
    ) -> Result<bool, String> {
        if target_index == self.from_index || target_index >= self.visible.len() {
            return Ok(false);
        }
        let Some(current) = Self::begin(0, state, &self.row, mode, rows, self.start_page_y) else {
            return Ok(false);
        };
        if !self.matches(&current) {
            return Ok(false);
        }
        let before = if target_index > self.from_index {
            self.visible.get(target_index + 1).cloned()
        } else {
            self.visible.get(target_index).cloned()
        };
        use crate::runtime::workspace::controller::order::{
            Grouping, MoveProject, ProjectListView,
        };
        let store = state.presentation.get().ok_or("Order store unavailable")?;
        let visible_ids = self
            .visible
            .iter()
            .map(|k| k.project.clone())
            .collect::<Vec<_>>();
        let view = ProjectListView {
            grouping: Grouping::ByProject,
            registry_backend: &self.service.backend,
            visible: &visible_ids,
            revision: current.revision.0,
        };
        let plan = MoveProject {
            backend: self.service.backend.clone(),
            moved: self.moved.clone(),
            before,
            expected_order_revision: self.revision.0,
        };
        plan.validate(&view)
            .map_err(|e| format!("Project order: {e:?}"))?;
        store
            .submit(Patch::ProjectOrder {
                backend: self.service.backend.clone(),
                expected: self.revision,
                intent: ProjectListOrderIntent::Move {
                    moved: plan.moved,
                    before: plan.before,
                    visible: self.visible.clone(),
                },
            })
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}

impl Targets {
    pub(super) fn register_row(&self, row: ReadSignal<Row>, element: ElementRef) {
        let captured = row.get_untracked();
        let Some(service) = captured.service else {
            return;
        };
        let key = (
            service,
            captured.request,
            captured.target,
            captured.occurrence,
        );
        self.row_elements.borrow_mut().insert(key.clone(), element);
        let row_elements = self.row_elements.clone();
        cleanup(move || {
            if row_elements.borrow().get(&key) == Some(&element) {
                row_elements.borrow_mut().remove(&key);
            }
        });
    }

    pub(super) fn project_row_offset_y(&self, row: ReadSignal<Row>) -> f32 {
        let current = row.get();
        let Some(service) = &current.service else {
            return 0.0;
        };
        let Some(project_id) = row_project(&current) else {
            return 0.0;
        };
        if let Some(displacement) = self.project_drag.displacement.get()
            && &displacement.service == service
            && displacement.request == current.request
        {
            if &displacement.moved == project_id {
                return self.project_drag.drag_delta.get();
            }
            if let Some(&index) = displacement.project_indices.get(project_id) {
                return project_displacement(
                    displacement.from_index,
                    displacement.target_index,
                    displacement.moved_stride,
                    index,
                );
            }
            return 0.0;
        }
        if let Some(settle) = self.project_drag.settle.get()
            && &settle.service == service
            && settle.request == current.request
            && &settle.project == project_id
        {
            return settle.offset_y;
        }
        0.0
    }

    pub(super) fn animate_project_transform(&self, row: ReadSignal<Row>) -> bool {
        if reduce_motion() {
            return false;
        }
        let current = row.get();
        let Some(service) = &current.service else {
            return false;
        };
        let Some(project_id) = row_project(&current) else {
            return false;
        };
        if let Some(displacement) = self.project_drag.displacement.get()
            && &displacement.service == service
            && displacement.request == current.request
        {
            return &displacement.moved != project_id;
        }
        if let Some(settle) = self.project_drag.settle.get()
            && &settle.service == service
            && settle.request == current.request
        {
            return settle.animating && (&settle.project == project_id || settle.settle_siblings);
        }
        false
    }

    pub(super) fn is_project_dragged(&self, row: ReadSignal<Row>) -> bool {
        let current = row.get();
        let Some(service) = &current.service else {
            return false;
        };
        let Some(project_id) = row_project(&current) else {
            return false;
        };
        self.project_drag.displacement.get().is_some_and(|d| {
            &d.service == service && d.request == current.request && &d.moved == project_id
        })
    }

    pub(super) fn is_project_drag_header(&self, row: ReadSignal<Row>) -> bool {
        matches!(row.get().target, Target::Project(_)) && self.is_project_dragged(row)
    }

    pub(super) fn reconcile_active_drag(
        &self,
        state: &ViewState,
        mode: Mode,
        rows: &[Row],
        blocked: bool,
    ) {
        let valid = {
            let flight = self.project_drag.flight.borrow();
            let Some(flight) = flight.as_ref() else {
                return;
            };
            if mode != Mode::Projects || blocked {
                false
            } else {
                ProjectFlight::begin(0, state, &flight.row, mode, rows, flight.start_page_y)
                    .is_some_and(|current| flight.matches(&current))
            }
        };
        if !valid {
            self.cancel_project_drag();
        }
    }

    pub(super) fn cancel(&self) {
        self.project_drag.flight.borrow_mut().take();
        if let Some(task) = self.project_drag.task.borrow_mut().take() {
            task.cancel();
        }
        if let Some(task) = self.project_drag.settle_task.borrow_mut().take() {
            task.cancel();
        }
        if let Some(task) = self.project_drag.settle_clear_task.borrow_mut().take() {
            task.cancel();
        }
        batch(|| {
            self.project_drag.displacement.set(None);
            self.project_drag.drag_delta.set(0.0);
            self.project_drag.settle.set(None);
        });
    }

    fn cancel_project_drag(&self) {
        let Some(flight) = self.project_drag.flight.borrow_mut().take() else {
            return;
        };
        if let Some(task) = self.project_drag.task.borrow_mut().take() {
            task.cancel();
        }
        self.schedule_return_settle(flight.service, flight.request, flight.moved.project, true);
    }

    fn clear_settle_tasks(&self) {
        let next = self.project_drag.settle_sequence.get().wrapping_add(1);
        self.project_drag.settle_sequence.set(next);
        if let Some(task) = self.project_drag.settle_task.borrow_mut().take() {
            task.cancel();
        }
        if let Some(task) = self.project_drag.settle_clear_task.borrow_mut().take() {
            task.cancel();
        }
    }

    fn schedule_return_settle(
        &self,
        service: ServiceId,
        request: u64,
        project: ProjectId,
        settle_siblings: bool,
    ) {
        self.clear_settle_tasks();
        if reduce_motion() {
            batch(|| {
                self.project_drag.displacement.set(None);
                self.project_drag.drag_delta.set(0.0);
                self.project_drag.settle.set(None);
            });
            return;
        }
        let seq = self.project_drag.settle_sequence.get();
        batch(|| {
            self.project_drag.displacement.set(None);
            self.project_drag.drag_delta.set(0.0);
            self.project_drag.settle.set(Some(ProjectSettle {
                service,
                request,
                project,
                offset_y: 0.0,
                animating: true,
                settle_siblings,
            }));
        });
        let drag = self.project_drag.clone();
        *self.project_drag.settle_clear_task.borrow_mut() =
            Some(set_timeout(Duration::from_millis(320), move || {
                if drag.settle_sequence.get() == seq {
                    drag.settle.set(None);
                }
            }));
    }

    fn schedule_drop_settle(
        &self,
        service: ServiceId,
        request: u64,
        project: ProjectId,
        start_offset: f32,
        changed: Signal<u64>,
    ) {
        self.clear_settle_tasks();
        let animate = !reduce_motion() && start_offset.abs() > 0.5;
        let seq = self.project_drag.settle_sequence.get();
        batch(|| {
            self.project_drag.displacement.set(None);
            self.project_drag.drag_delta.set(0.0);
            changed.update(|v| *v += 1);
            if animate {
                self.project_drag.settle.set(Some(ProjectSettle {
                    service: service.clone(),
                    request,
                    project: project.clone(),
                    offset_y: start_offset,
                    animating: false,
                    settle_siblings: false,
                }));
            } else {
                self.project_drag.settle.set(None);
            }
        });
        if !animate {
            return;
        }
        let drag = self.project_drag.clone();
        *self.project_drag.settle_task.borrow_mut() = Some(request_animation_frame(move |_| {
            if drag.settle_sequence.get() != seq {
                return;
            }
            drag.settle.set(Some(ProjectSettle {
                service,
                request,
                project,
                offset_y: 0.0,
                animating: true,
                settle_siblings: false,
            }));
            let clear_drag = drag.clone();
            *drag.settle_clear_task.borrow_mut() =
                Some(set_timeout(Duration::from_millis(320), move || {
                    if clear_drag.settle_sequence.get() == seq {
                        clear_drag.settle.set(None);
                    }
                }));
        }));
    }

    fn start_project_drag(
        &self,
        state: &ViewState,
        row: &Row,
        mode: Mode,
        rows: &[Row],
        at: Point<Points>,
        changed: Signal<u64>,
    ) {
        self.cancel();
        let Some(nonce) = self.project_drag.sequence.get().checked_add(1) else {
            return;
        };
        self.project_drag.sequence.set(nonce);
        let Some(flight) = ProjectFlight::begin(nonce, state, row, mode, rows, at.y.0) else {
            return;
        };
        let measurements = {
            let elements = self.row_elements.borrow();
            let mut pairs = Vec::with_capacity(flight.visible.len());
            for key in &flight.visible {
                let first_el = rows.iter().find_map(|r| {
                    if r.service.as_ref() == Some(&flight.service)
                        && r.request == flight.request
                        && r.diagnostic.is_none()
                        && matches!(&r.target, Target::Project(p) if p == &key.project)
                    {
                        elements
                            .get(&(
                                flight.service.clone(),
                                flight.request,
                                r.target.clone(),
                                r.occurrence,
                            ))
                            .copied()
                    } else {
                        None
                    }
                });
                let last_el = rows.iter().rev().find_map(|r| {
                    if r.service.as_ref() == Some(&flight.service)
                        && r.request == flight.request
                        && r.diagnostic.is_none()
                        && row_project(r) == Some(&key.project)
                    {
                        elements
                            .get(&(
                                flight.service.clone(),
                                flight.request,
                                r.target.clone(),
                                r.occurrence,
                            ))
                            .copied()
                    } else {
                        None
                    }
                });
                let (Some(first_el), Some(last_el)) = (first_el, last_el) else {
                    return;
                };
                pairs.push((first_el.measure(), last_el.measure()));
            }
            pairs
        };
        *self.project_drag.flight.borrow_mut() = Some(flight);
        let targets = self.clone();
        let state = state.clone();
        let rows_snapshot = rows.to_vec();
        *self.project_drag.task.borrow_mut() = Some(spawn(async move {
            let mut tops = Vec::with_capacity(measurements.len());
            let mut bottoms = Vec::with_capacity(measurements.len());
            for (first_m, last_m) in measurements {
                let (Some(first), Some(last)) = (first_m.await, last_m.await) else {
                    if targets
                        .project_drag
                        .flight
                        .borrow()
                        .as_ref()
                        .is_some_and(|f| f.nonce == nonce)
                    {
                        targets.cancel_project_drag();
                    }
                    return;
                };
                tops.push(first.page.y.0);
                bottoms.push(last.page.y.0 + last.frame.size.height.0);
            }
            targets.project_measured(nonce, tops, bottoms, &state, mode, &rows_snapshot, changed);
        }));
    }

    fn project_measured(
        &self,
        nonce: u64,
        tops: Vec<f32>,
        bottoms: Vec<f32>,
        state: &ViewState,
        mode: Mode,
        rows: &[Row],
        changed: Signal<u64>,
    ) {
        let finished = {
            let mut slot = self.project_drag.flight.borrow_mut();
            let Some(flight) = slot.as_mut() else {
                return;
            };
            if flight.nonce != nonce {
                return;
            }
            let Some(geometry) = compute_geometry(&flight.visible, tops, bottoms) else {
                drop(slot);
                self.cancel_project_drag();
                return;
            };
            flight.geometry = Some(geometry);
            if flight.released {
                slot.take()
            } else {
                self.publish_preview(flight);
                None
            }
        };
        if let Some(flight) = finished {
            self.finish_project_drag(flight, state, mode, rows, changed);
        }
    }

    fn move_project_drag(&self, page_y: f32) {
        let mut slot = self.project_drag.flight.borrow_mut();
        let Some(flight) = slot.as_mut() else {
            return;
        };
        flight.last_page_y = page_y;
        if flight.geometry.is_some() {
            self.publish_preview(flight);
        }
    }

    fn release_project_drag(
        &self,
        page_y: f32,
        state: &ViewState,
        mode: Mode,
        rows: &[Row],
        changed: Signal<u64>,
    ) {
        let ready = {
            let mut slot = self.project_drag.flight.borrow_mut();
            let Some(flight) = slot.as_mut() else {
                return;
            };
            flight.last_page_y = page_y;
            flight.released = true;
            if flight.geometry.is_some() {
                slot.take()
            } else {
                None
            }
        };
        if let Some(flight) = ready {
            self.finish_project_drag(flight, state, mode, rows, changed);
        }
    }

    fn publish_preview(&self, flight: &ProjectFlight) {
        let Some(geom) = &flight.geometry else {
            return;
        };
        let delta_y = clamp_drag_delta(
            flight.last_page_y - flight.start_page_y,
            flight.from_index,
            &geom.tops,
            &geom.bottoms,
        );
        let target_index =
            compute_target_index(flight.from_index, flight.last_page_y, &geom.midpoints);
        let next = ProjectDisplacement {
            service: flight.service.clone(),
            request: flight.request,
            moved: flight.moved.project.clone(),
            from_index: flight.from_index,
            target_index,
            moved_stride: geom.strides[flight.from_index],
            project_indices: geom.project_indices.clone(),
        };
        batch(|| {
            if self
                .project_drag
                .displacement
                .with_untracked(|d| d.as_ref() != Some(&next))
            {
                self.project_drag.displacement.set(Some(next));
            }
            self.project_drag.drag_delta.set(delta_y);
        });
    }

    fn finish_project_drag(
        &self,
        flight: ProjectFlight,
        state: &ViewState,
        mode: Mode,
        rows: &[Row],
        changed: Signal<u64>,
    ) {
        let Some(geom) = &flight.geometry else {
            self.schedule_return_settle(flight.service, flight.request, flight.moved.project, true);
            return;
        };
        let target_index =
            compute_target_index(flight.from_index, flight.last_page_y, &geom.midpoints);
        if target_index == flight.from_index {
            self.schedule_return_settle(
                flight.service,
                flight.request,
                flight.moved.project,
                false,
            );
            return;
        }
        let clamped_dy = clamp_drag_delta(
            flight.last_page_y - flight.start_page_y,
            flight.from_index,
            &geom.tops,
            &geom.bottoms,
        );
        match flight.apply_move(state, mode, rows, target_index) {
            Ok(true) => {
                let target_top =
                    new_slot_top(flight.from_index, target_index, &geom.tops, &geom.strides);
                let start_offset = (geom.tops[flight.from_index] + clamped_dy) - target_top;
                self.schedule_drop_settle(
                    flight.service,
                    flight.request,
                    flight.moved.project,
                    start_offset,
                    changed,
                );
            }
            Ok(false) => {
                self.schedule_return_settle(
                    flight.service,
                    flight.request,
                    flight.moved.project,
                    true,
                );
            }
            Err(error) => {
                state.model.update(|m| m.error = Some(error));
                self.schedule_return_settle(
                    flight.service,
                    flight.request,
                    flight.moved.project,
                    true,
                );
            }
        }
    }

    pub(super) fn trigger(
        &self,
        cx: TriggerContext,
        element: ElementRef,
        child: impl IntoElement,
    ) -> View {
        let shell = view().w_full().child(child);
        match cx.row.get_untracked().target {
            Target::Workspace(_, key) => self.workspace_trigger(cx, element, key, shell),
            Target::Project(_) => self.project_trigger(cx, shell),
            Target::NewWorkspace(_) => shell,
        }
    }

    fn workspace_trigger(
        &self,
        cx: TriggerContext,
        element: ElementRef,
        key: WorkspaceKey,
        shell: View,
    ) -> View {
        let TriggerContext {
            state,
            row,
            mode,
            rows,
            changed,
        } = cx;
        self.workspaces.borrow_mut().insert(key.clone(), element);
        let workspaces = self.workspaces.clone();
        cleanup(move || {
            if workspaces.borrow().get(&key) == Some(&element) {
                workspaces.borrow_mut().remove(&key);
            }
        });
        let flight = Rc::new(RefCell::new(None));
        let begin = flight.clone();
        let release = flight.clone();
        let start = state.clone();
        let drag = state.clone();
        let workspaces = self.workspaces.clone();
        shell
            .claim_touches(TouchClaim::on_move().ask(move |r: &ClaimRequest| {
                let d = r.event.gesture.delta;
                if mode.get_untracked() == Mode::Projects
                    && !drag.navigation_blocked()
                    && row.get_untracked().diagnostic.is_none()
                    && drag.presentation.get().is_some()
                    && d.y.0.abs() >= 5.
                    && d.y.0.abs() > d.x.0.abs()
                {
                    r.claim()
                }
            }))
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| {
                *begin.borrow_mut() = Flight::begin(
                    &start,
                    &row.get_untracked(),
                    mode.get_untracked(),
                    &rows.get_untracked(),
                );
            })
            .on_responder_terminate(move |_: &ResponderEvent| {
                flight.borrow_mut().take();
            })
            .on_responder_release(move |event: &ResponderEvent| {
                let Some(capture) = release.borrow_mut().take() else {
                    return;
                };
                let at = event.page;
                let state = state.clone();
                let measured = capture
                    .visible
                    .iter()
                    .filter_map(|k| workspaces.borrow().get(k).map(|e| (k.clone(), e.measure())))
                    .collect::<Vec<_>>();
                spawn(async move {
                    for (key, measurement) in measured {
                        let Some(r) = measurement.await else { continue };
                        let x = at.x.0 - r.page.x.0;
                        let y = at.y.0 - r.page.y.0;
                        if x >= 0.
                            && x < r.frame.size.width.0
                            && y >= 0.
                            && y < r.frame.size.height.0
                        {
                            match capture.apply(
                                &state,
                                &row.get_untracked(),
                                mode.get_untracked(),
                                &rows.get_untracked(),
                                &key,
                                y >= r.frame.size.height.0 / 2.,
                            ) {
                                Ok(true) => changed.update(|v| *v += 1),
                                Err(e) => state.model.update(|m| m.error = Some(e)),
                                _ => {}
                            }
                            break;
                        }
                    }
                });
            })
    }

    fn project_trigger(&self, cx: TriggerContext, shell: View) -> View {
        let TriggerContext {
            state,
            row,
            mode,
            rows,
            changed,
        } = cx;
        let claim_state = state.clone();
        let grant_targets = self.clone();
        let grant_state = state.clone();
        let move_targets = self.clone();
        let release_targets = self.clone();
        let terminate_targets = self.clone();
        shell
            .claim_touches(TouchClaim::on_move().ask(move |r: &ClaimRequest| {
                let d = r.event.gesture.delta;
                if mode.get_untracked() == Mode::Projects
                    && !claim_state.navigation_blocked()
                    && row.get_untracked().diagnostic.is_none()
                    && claim_state.presentation.get().is_some()
                    && claim_state.model.with_untracked(|m| m.connected)
                    && d.y.0.abs() >= 5.0
                    && d.y.0.abs() > d.x.0.abs()
                    && can_reorder_project(&row.get_untracked(), &rows.get_untracked())
                {
                    r.claim();
                }
            }))
            .keep_touches(true)
            .on_responder_grant(move |event: &ResponderEvent| {
                grant_targets.start_project_drag(
                    &grant_state,
                    &row.get_untracked(),
                    mode.get_untracked(),
                    &rows.get_untracked(),
                    event.page,
                    changed,
                );
            })
            .on_responder_move(move |event: &ResponderEvent| {
                move_targets.move_project_drag(event.page.y.0);
            })
            .on_responder_terminate(move |_: &ResponderEvent| {
                terminate_targets.cancel_project_drag();
            })
            .on_responder_release(move |event: &ResponderEvent| {
                release_targets.release_project_drag(
                    event.page.y.0,
                    &state,
                    mode.get_untracked(),
                    &rows.get_untracked(),
                    changed,
                );
            })
    }
}

pub(super) struct TriggerContext {
    pub(super) state: ViewState,
    pub(super) row: ReadSignal<Row>,
    pub(super) mode: Signal<Mode>,
    pub(super) rows: Memo<Vec<Row>>,
    pub(super) changed: Signal<u64>,
}
