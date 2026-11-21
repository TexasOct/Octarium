//! A release is a local order edit, never a workspace selection or registry mutation.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use nsh_core::prelude::*;
use octarium_api::{ServiceId, WorkspaceKey, snapshots::RegistryVersion};
use octarium_store::persistence::client_store::{
    Patch, ProjectKey, ProjectOrderIntent, Revision, Selector,
};

use super::{Mode, Row, Target, ViewState};

#[derive(Clone, Default)]
pub(super) struct Targets(Rc<RefCell<HashMap<WorkspaceKey, ElementRef>>>);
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
impl Targets {
    pub(super) fn trigger(
        &self,
        state: ViewState,
        row: ReadSignal<Row>,
        mode: Signal<Mode>,
        rows: Memo<Vec<Row>>,
        changed: Signal<u64>,
        element: ElementRef,
        child: impl IntoElement,
    ) -> View {
        let shell = view().w_full().child(child);
        let Target::Workspace(_, key) = row.get_untracked().target else {
            return shell;
        };
        self.0.borrow_mut().insert(key.clone(), element.clone());
        let targets = self.0.clone();
        cleanup(move || {
            if targets.borrow().get(&key) == Some(&element) {
                targets.borrow_mut().remove(&key);
            }
        });
        let flight = Rc::new(RefCell::new(None));
        let begin = flight.clone();
        let release = flight.clone();
        let start = state.clone();
        let drag = state.clone();
        let targets = self.0.clone();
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
                    .filter_map(|k| targets.borrow().get(k).map(|e| (k.clone(), e.measure())))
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
}
