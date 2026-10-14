//! Persist backend identities before publishing new navigator rows or layouts.

use crate::domain::workspace::{ProjectId, ProjectMetadata};
use crate::ui::app::AppView;
use gpui_kit::{Context, Window};
use minipi_api::{BackendHandle, Command, Query, QueryResult, RequestPoll};
use minipi_backend::persistence::SplitStorePaths;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct RegistrationSource {
    registry: minipi_backend::workspaces::WorkspaceRegistryAdapter,
    handle: Option<BackendHandle>,
    paths: SplitStorePaths,
    generation: String,
    backend_id: minipi_api::BackendId,
}

impl RegistrationSource {
    fn for_view(view: &AppView) -> Option<Self> {
        let handle = view.catalog_source().map(|(handle, _)| handle);
        let owner = view.saved.owner_identity.as_ref()?;
        Some(Self::new(owner, handle))
    }
    fn new(
        owner: &crate::ui::shell::persistence::BackendOwnerIdentity,
        handle: Option<BackendHandle>,
    ) -> Self {
        Self {
            registry: owner.registry.clone(),
            handle,
            paths: owner.paths.clone(),
            generation: owner.generation.clone(),
            backend_id: owner.backend_id.clone(),
        }
    }

    fn is_current(&self, view: &AppView) -> bool {
        view.saved.owner_identity.as_ref().is_some_and(|owner| {
            owner.generation == self.generation
                && owner.backend_id == self.backend_id
                && owner.paths.backend_state_path(&owner.generation)
                    == self.paths.backend_state_path(&self.generation)
        })
    }

    // Runs on the background executor. Never wait in a GPUI callback.
    fn register(
        &self,
        command: Command,
    ) -> Result<minipi_api::snapshots::RegistrySnapshot, String> {
        if let Some(handle) = &self.handle {
            let deadline = Instant::now() + Duration::from_secs(5);
            match handle
                .command(command)
                .map_err(|e| e.to_string())?
                .wait_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| e.to_string())?
            {
                RequestPoll::Ready(result) => {
                    result.map_err(|e| e.to_string())?;
                }
                RequestPoll::Pending => return Err("workspace registration timed out".into()),
            }
            match handle
                .query(Query::Registry)
                .map_err(|e| e.to_string())?
                .wait_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| e.to_string())?
            {
                RequestPoll::Ready(Ok(QueryResult::Registry(registry))) => Ok(registry),
                RequestPoll::Ready(Err(error)) => Err(error.to_string()),
                _ => Err("workspace registry response was unavailable".into()),
            }
        } else {
            // An unselected host has no scoped runtime service. Its registry
            // can still admit the first project without composing a cwd scope.
            let registry = &self.registry;
            match command {
                Command::RegisterProject {
                    root,
                    display_name,
                    description,
                } => registry.register_project(root, display_name, description),
                Command::RegisterWorkspace { definition } => {
                    registry.register_workspace(definition)
                }
                _ => return Err("unsupported navigator registration".into()),
            }
            .map_err(|e| e.to_string())?;
            Ok(registry.snapshot())
        }
    }
}

impl AppView {
    pub(in crate::ui) fn add_validated_project(
        &mut self,
        project: ProjectMetadata,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        let Some(source) = RegistrationSource::for_view(self) else {
            let mut candidate = self.saved.metadata.clone();
            match candidate
                .register_project(project)
                .map_err(|e| e.to_string())
                .and_then(|id| self.schedule_candidate_metadata(candidate).map(|_| id))
            {
                Ok(id) => self.request_workspace_switch(id, window, cx),
                Err(error) => self
                    .shell
                    .push_banner(format!("Could not add project: {error}")),
            }
            return;
        };
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let job_source = source.clone();
            let project_id = project.id.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    job_source.register(Command::RegisterProject {
                        root: project.id.as_path().to_path_buf(),
                        display_name: project.display_name,
                        description: project.description,
                    })
                })
                .await;
            let _ = weak.update_in(cx, |view, window, cx| {
                if !source.is_current(view) || view.reject_persisted_mutation_while_closing(cx) {
                    return;
                }
                let result = result.and_then(|registry| {
                    let mut candidate = view.saved.metadata.clone();
                    let project = registry
                        .projects
                        .into_iter()
                        .find(|p| p.id == project_id)
                        .ok_or_else(|| "registered project was not returned".to_owned())?;
                    candidate.projects.insert(project_id.clone(), project);
                    if !candidate.project_order.contains(&project_id) {
                        candidate.project_order.push(project_id.clone());
                    }
                    let mut definitions: Vec<_> = registry
                        .workspaces
                        .into_iter()
                        .filter(|w| w.project_id == project_id)
                        .collect();
                    definitions.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
                    for definition in definitions {
                        let id = definition.id.clone();
                        if !candidate.workspaces.contains_key(&id) {
                            candidate.snapshots.insert(
                                id.clone(),
                                crate::workspaces::dock::WorkspaceSnapshot::for_workspace(
                                    id.clone(),
                                    project_id.as_path(),
                                ),
                            );
                            candidate.workspace_order.push(id.clone());
                            candidate.workspaces.insert(id, definition);
                        }
                    }
                    let id = candidate
                        .workspace_order
                        .iter()
                        .find(|id| candidate.workspaces[*id].project_id == project_id)
                        .cloned()
                        .ok_or_else(|| "registered project has no workspace".to_owned())?;
                    view.schedule_candidate_metadata(candidate)?;
                    Ok(id)
                });
                match result {
                    Ok(id) => view.request_workspace_switch(id, window, cx),
                    Err(error) => view
                        .shell
                        .push_banner(format!("Could not add project: {error}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn create_workspace(
        &mut self,
        project_id: &ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        let mut candidate = self.saved.metadata.clone();
        let name = format!("Workspace {}", candidate.workspace_order.len() + 1);
        let id = match candidate.create_workspace(project_id, name) {
            Ok(id) => id,
            Err(error) => {
                self.shell
                    .push_banner(format!("Could not create workspace: {error}"));
                cx.notify();
                return;
            }
        };
        let Some(source) = RegistrationSource::for_view(self) else {
            if let Err(error) = self.schedule_candidate_metadata(candidate) {
                self.shell
                    .push_banner(format!("Could not create workspace: {error}"));
            }
            cx.notify();
            return;
        };
        let definition = candidate.workspaces[&id].clone();
        let snapshot = candidate.snapshots[&id].clone();
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let job_source = source.clone();
            let registered = definition.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    job_source.register(Command::RegisterWorkspace {
                        definition: registered,
                    })
                })
                .await;
            let _ = weak.update_in(cx, |view, _, cx| {
                if !source.is_current(view) || view.reject_persisted_mutation_while_closing(cx) {
                    return;
                }
                let result = result.and_then(|_| {
                    let mut candidate = view.saved.metadata.clone();
                    if candidate.workspaces.contains_key(&id) {
                        return Ok(());
                    }
                    candidate.workspaces.insert(id.clone(), definition);
                    candidate.workspace_order.push(id.clone());
                    candidate.snapshots.insert(id, snapshot);
                    view.schedule_candidate_metadata(candidate)
                });
                if let Err(error) = result {
                    view.shell
                        .push_banner(format!("Could not create workspace: {error}"));
                }
                cx.notify();
            });
        })
        .detach();
    }
}
