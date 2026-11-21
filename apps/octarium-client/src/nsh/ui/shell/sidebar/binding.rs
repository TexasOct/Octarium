//! Presentation-only bridge to the shared ordered/disclosure owner. Virtual
//! project IDs are retained per Backend; they never escape as registry authority.
use std::collections::HashMap;

use octarium_api::{BackendId, ServiceId, WorkspaceKey};
use octarium_domain::workspace::ProjectId;

use super::summary::{Activity, GitFacts, Summary};
use crate::nsh::{
    ui::shell::sidebar::model::{NavigationModel, ProjectRow},
    window::model::Model,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Target {
    Project(ProjectId),
    NewWorkspace(ProjectId),
    Workspace(ProjectId, WorkspaceKey),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Projects,
    Activity,
}

#[derive(Clone, PartialEq)]
pub(super) struct Row {
    pub(super) service: Option<ServiceId>,
    pub(super) request: u64,
    pub(super) target: Target,
    pub(super) occurrence: usize,
    pub(super) title: String,
    pub(super) diagnostic: Option<&'static str>,
    pub(super) expanded: bool,
    pub(super) selected: bool,
    pub(super) summary: Option<Summary>,
    pub(super) section_start: bool,
}

impl Row {
    fn activity(&self) -> Activity {
        self.summary
            .as_ref()
            .map_or(Activity::Unobserved, |summary| summary.activity)
    }
}

#[derive(Default)]
pub(super) struct Binding {
    backend: Option<BackendId>,
    git_service: Option<ServiceId>,
    git: HashMap<WorkspaceKey, GitFacts>,
    projects: HashMap<ProjectId, ProjectId>,
    next_project: u64,
    navigation: NavigationModel,
}

impl Binding {
    fn project_key(&mut self, id: &ProjectId, backend: &BackendId) -> ProjectId {
        self.projects
            .entry(id.clone())
            .or_insert_with(|| {
                // A bounded, collision-free namespace, not a caption or row index.
                // Domain project paths may already occupy their full length limit.
                let backend = backend
                    .as_str()
                    .bytes()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                let serial = self.next_project;
                self.next_project += 1;
                ProjectId::from_persisted_path(std::path::Path::new(&format!(
                    "/navigation/{backend}/{serial}"
                )))
                .expect("bounded ASCII navigation identity")
            })
            .clone()
    }

    pub(super) fn rows(&mut self, model: &Model, mode: Mode) -> Vec<Row> {
        self.ordered_rows(model, mode, None)
    }
    pub(super) fn ordered_rows(
        &mut self,
        model: &Model,
        mode: Mode,
        store: Option<&octarium_store::persistence::client_store::ClientStore>,
    ) -> Vec<Row> {
        let backend = model
            .registry_service
            .as_ref()
            .map(|service| service.backend.clone());
        if self.backend != backend {
            *self = Self {
                backend: backend.clone(),
                ..Self::default()
            };
        }
        // Retain last observed Git facts within this daemon epoch. Unlike Git
        // identity, activity is live and is never carried across observation scopes.
        if self.git_service != model.registry_service {
            self.git_service = model.registry_service.clone();
            self.git.clear();
        }
        if let Some((key, git)) = GitFacts::observed(model) {
            self.git.insert(key.clone(), git);
        }
        self.git
            .retain(|key, _| model.workspaces.iter().any(|row| &row.key == key));
        let mut groups = Vec::new();
        let mut shared = Vec::new();
        for project in &model.projects {
            let mut children = model
                .workspaces
                .iter()
                .filter(|row| row.project_id == project.id)
                .collect::<Vec<_>>();
            let diagnostic = if backend.is_none() {
                Some("Backend authority unavailable")
            } else if model
                .projects
                .iter()
                .filter(|row| row.id == project.id)
                .count()
                != 1
            {
                Some("Ambiguous project identity")
            } else if children
                .iter()
                .any(|row| Some(&row.key.backend) != backend.as_ref())
            {
                Some("Foreign or mixed Backend authority")
            } else if children.iter().any(|row| {
                model
                    .workspaces
                    .iter()
                    .filter(|other| other.key == row.key)
                    .count()
                    != 1
            }) {
                Some("Ambiguous workspace identity")
            } else {
                None
            };
            if mode == Mode::Projects
                && diagnostic.is_none()
                && let (Some(store), Some(backend)) = (store, &backend)
            {
                use octarium_store::persistence::client_store::{ProjectKey, Selector};
                let order = store
                    .read(&Selector::order(ProjectKey {
                        backend: backend.clone(),
                        project: project.id.clone(),
                    }))
                    .value;
                let rank: HashMap<_, _> = order
                    .workspaces
                    .iter()
                    .enumerate()
                    .map(|(i, id)| (id, i))
                    .collect();
                children.sort_by_key(|r| rank.get(&r.key.workspace).copied().unwrap_or(usize::MAX));
            }
            let virtual_id = backend
                .as_ref()
                .map(|backend| self.project_key(&project.id, backend));
            if diagnostic.is_none() {
                shared.push(ProjectRow {
                    id: virtual_id.clone().expect("validated Backend"),
                    workspaces: children
                        .iter()
                        .map(|row| row.key.workspace.clone())
                        .collect(),
                });
            }
            groups.push((project, children, virtual_id, diagnostic));
        }
        let selected = model
            .selected
            .as_ref()
            .filter(|key| {
                Some(&key.backend) == backend.as_ref()
                    && shared
                        .iter()
                        .any(|project| project.workspaces.contains(&key.workspace))
            })
            .map(|key| key.workspace.clone());
        // These policies belong exclusively to NavigationModel: ordering,
        // disclosure preservation/pruning and selected-parent revelation.
        self.navigation.hydrate(&shared, selected);
        self.projects
            .retain(|id, _| model.projects.iter().any(|row| &row.id == id));
        let mut rows = Vec::new();
        for (project, children, virtual_id, diagnostic) in groups {
            let expanded = diagnostic.is_some()
                || virtual_id
                    .as_ref()
                    .is_some_and(|id| self.navigation.is_expanded(id));
            if mode == Mode::Projects {
                rows.push(Row {
                    service: model.registry_service.clone(),
                    request: model.request,
                    target: Target::Project(project.id.clone()),
                    occurrence: 0,
                    title: project.title.clone(),
                    diagnostic,
                    expanded,
                    selected: false,
                    summary: None,
                    section_start: false,
                });
            }
            if mode == Mode::Projects && expanded && children.is_empty() && diagnostic.is_none() {
                rows.push(Row {
                    service: model.registry_service.clone(),
                    request: model.request,
                    target: Target::NewWorkspace(project.id.clone()),
                    occurrence: 0,
                    title: project.title.clone(),
                    diagnostic: None,
                    expanded: false,
                    selected: false,
                    summary: None,
                    section_start: false,
                });
            }
            if expanded || mode == Mode::Activity {
                rows.extend(children.into_iter().map(|row| Row {
                    service: model.registry_service.clone(),
                    request: model.request,
                    target: Target::Workspace(project.id.clone(), row.key.clone()),
                    occurrence: 0,
                    title: row.title.clone(),
                    diagnostic,
                    summary: Some(Summary::for_workspace(
                        model,
                        row,
                        &self.git,
                        mode,
                        diagnostic.is_none(),
                    )),
                    section_start: false,
                    expanded: false,
                    selected: diagnostic.is_none()
                        && self.navigation.is_active(&row.key.workspace)
                        && model.selected.as_ref() == Some(&row.key),
                }));
            }
        }
        // Keep malformed, unparented facts visible without inventing authority.
        rows.extend(
            model
                .workspaces
                .iter()
                .filter(|row| {
                    !model
                        .projects
                        .iter()
                        .any(|project| project.id == row.project_id)
                })
                .map(|row| Row {
                    service: model.registry_service.clone(),
                    request: model.request,
                    target: Target::Workspace(row.project_id.clone(), row.key.clone()),
                    occurrence: 0,
                    title: row.title.clone(),
                    diagnostic: Some("Project authority unavailable"),
                    summary: Some(Summary::for_workspace(model, row, &self.git, mode, false)),
                    section_start: false,
                    expanded: false,
                    selected: false,
                }),
        );
        let mut occurrences = HashMap::new();
        for row in &mut rows {
            // Request admission gates actions, not shared hydration/disclosure.
            // Optimistic UI selection advances request before worker publication.
            let occurrence = occurrences.entry(row.target.clone()).or_insert(0);
            row.occurrence = *occurrence;
            *occurrence += 1;
        }
        if mode == Mode::Activity {
            rows.sort_by_key(Row::activity);
            let mut previous = None;
            for row in &mut rows {
                let activity = row.activity();
                row.section_start = previous != Some(activity);
                previous = Some(activity);
            }
        }
        rows
    }

    pub(super) fn toggle(&mut self, project: &ProjectId) {
        if let Some(key) = self.projects.get(project) {
            self.navigation.toggle_project(key);
        }
    }
}

#[cfg(test)]
mod tests;
