//! Background-only navigator registration, rename and retained owner acquisition.
use minipi_domain::workspace::*;
use minipi_ui_app::client::{ClientPreferencesWriter as _, Navigation, NavigationOperation};
use minipi_ui_workspace::navigation::NavigationRenameTarget;

use super::*;

impl NativeStartupResources {
    pub(crate) fn refresh_navigation_view(&mut self) {
        let state = &self.0.writer.metadata;
        self.0.metadata.workspaces = minipi_ui_app::client::StartupWorkspaces {
            projects: state.projects.values().cloned().collect(),
            workspaces: state.workspaces.values().cloned().collect(),
            navigation: Navigation {
                project_order: state.project_order.clone(),
                workspace_order: state.workspace_order.clone(),
                active_workspace: state.active_workspace.clone(),
            },
        };
    }
    fn navigation_registry_command(
        &self,
        command: minipi_api::Command,
        direct: impl FnOnce(
            minipi_backend::workspaces::WorkspaceRegistryAdapter,
        ) -> Result<minipi_api::CommandResult, minipi_api::BackendError>,
    ) -> Result<minipi_api::CommandResult, String> {
        let owner = self.0.owner.as_ref().ok_or("backend owner unavailable")?;
        if let Some(scope) = &self.0.selected {
            let handle = owner
                .0
                .workspace_handle(&scope.workspace)
                .map_err(|e| e.to_string())?;
            let deadline = Instant::now() + Duration::from_secs(5);
            let timeout = "navigation registration acknowledgement timed out";
            let request =
                super::request_wait::admit(|| handle.command(command.clone()), deadline, timeout)?;
            return super::request_wait::wait(request, deadline, timeout);
        }
        direct(owner.0.registry()).map_err(|e| e.to_string())
    }
    fn merge_navigation_registry(&mut self) -> Result<(), String> {
        // The outgoing capture may still be queued. Its dormant membership must
        // be durable before registry definitions replace the local projection.
        self.0
            .writer
            .activated
            .as_ref()
            .ok_or("activated workspace writer unavailable")?
            .flush(Duration::from_secs(5))?;
        let registry = self
            .0
            .owner
            .as_ref()
            .ok_or("backend owner unavailable")?
            .0
            .registry();
        // Snapshot writes update the durable registry without refreshing this
        // adapter's cache. Refresh from that same generation before reading it.
        registry.flush().map_err(|error| error.to_string())?;
        let registry = registry.snapshot();
        let mut candidate = self.0.writer.metadata.clone();
        for p in registry.projects {
            candidate.projects.insert(p.id.clone(), p);
        }
        for w in registry.workspaces {
            candidate.snapshots.entry(w.id.clone()).or_insert_with(|| {
                minipi_backend::workspaces::dock::WorkspaceSnapshot::for_workspace(
                    w.id.clone(),
                    w.project_id.as_path(),
                )
            });
            candidate.workspaces.insert(w.id.clone(), w);
        }
        let mut projects: Vec<_> = candidate
            .projects
            .keys()
            .filter(|id| !candidate.project_order.contains(id))
            .cloned()
            .collect();
        projects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        candidate.project_order.extend(projects);
        let mut workspaces: Vec<_> = candidate
            .workspaces
            .keys()
            .filter(|id| !candidate.workspace_order.contains(id))
            .cloned()
            .collect();
        workspaces.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        candidate.workspace_order.extend(workspaces);
        candidate.validate().map_err(|e| e.to_string())?;
        self.0.writer.metadata = candidate;
        Ok(())
    }
    pub(crate) fn navigate_retained(
        &mut self,
        operation: NavigationOperation,
    ) -> Result<(), String> {
        // All validation, registry durability and acquisition run away from GPUI.
        let old_ids: std::collections::HashSet<_> =
            self.0.writer.metadata.workspaces.keys().cloned().collect();
        let selected = match operation {
            NavigationOperation::Select(id) => Some(id),
            NavigationOperation::AddProject(path) => {
                let project = crate::project_validation::validate_project_directory(path).run()?;
                let root = project.id.as_path().to_path_buf();
                let name = project.display_name.clone();
                let description = project.description.clone();
                self.navigation_registry_command(
                    minipi_api::Command::RegisterProject {
                        root: root.clone(),
                        display_name: name.clone(),
                        description: description.clone(),
                    },
                    |registry| registry.register_project(root, name, description),
                )?;
                self.merge_navigation_registry()?;
                Some(
                    self.0
                        .writer
                        .metadata
                        .workspace_order
                        .iter()
                        .find(|id| {
                            self.0
                                .writer
                                .metadata
                                .workspaces
                                .get(*id)
                                .is_some_and(|w| w.project_id == project.id)
                        })
                        .ok_or("registered default workspace unavailable")?
                        .clone(),
                )
            }
            NavigationOperation::NewWorkspace(project) => {
                self.merge_navigation_registry()?;
                let mut candidate = self.0.writer.metadata.clone();
                let mut index = 1;
                let name = loop {
                    let name = format!("Workspace {index}");
                    if !candidate
                        .workspaces
                        .values()
                        .any(|w| w.project_id == project && w.name.eq_ignore_ascii_case(&name))
                    {
                        break name;
                    }
                    index += 1;
                };
                let id = candidate
                    .create_workspace(&project, name)
                    .map_err(|e| e.to_string())?;
                let definition = candidate.workspaces[&id].clone();
                self.navigation_registry_command(
                    minipi_api::Command::RegisterWorkspace {
                        definition: definition.clone(),
                    },
                    |registry| registry.register_workspace(definition),
                )?;
                // Adopt the exact admitted definition, including its snapshot and order.
                self.0.writer.metadata = candidate;
                Some(id)
            }
            NavigationOperation::Rename { target, name } => {
                self.merge_navigation_registry()?;
                let mut candidate = self.0.writer.metadata.clone();
                match target {
                    NavigationRenameTarget::Project(id) => {
                        let description = candidate
                            .projects
                            .get(&id)
                            .ok_or("project unavailable")?
                            .description
                            .clone();
                        candidate
                            .update_project(&id, name, description)
                            .map_err(|e| e.to_string())?;
                        let project = candidate.projects[&id].clone();
                        self.navigation_registry_command(
                            minipi_api::Command::UpdateProject {
                                project: project.clone(),
                            },
                            |registry| registry.update_project(project),
                        )?;
                    }
                    NavigationRenameTarget::Workspace(id) => {
                        candidate
                            .rename_workspace(&id, name)
                            .map_err(|e| e.to_string())?;
                        let definition = candidate.workspaces[&id].clone();
                        self.navigation_registry_command(
                            minipi_api::Command::UpdateWorkspace {
                                definition: definition.clone(),
                            },
                            |registry| registry.update_workspace(definition),
                        )?;
                    }
                }
                self.0.writer.metadata = candidate;
                None
            }
        };
        self.merge_navigation_registry()?;
        for id in self
            .0
            .writer
            .metadata
            .workspace_order
            .iter()
            .filter(|id| !old_ids.contains(*id))
        {
            let snapshot = self.0.writer.metadata.snapshots[id].clone();
            self.0
                .writer
                .activated
                .as_mut()
                .ok_or("activated workspace writer unavailable")?
                .schedule_workspace_snapshot(snapshot, vec![])?;
        }
        if let Some(id) = selected {
            self.select_retained_workspace(id)?;
        } else {
            let state = &self.0.writer.metadata;
            self.0.writer.schedule_navigation(Navigation {
                project_order: state.project_order.clone(),
                workspace_order: state.workspace_order.clone(),
                active_workspace: state.active_workspace.clone(),
            })?;
        }
        self.refresh_navigation_view();
        Ok(())
    }
    fn select_retained_workspace(&mut self, id: WorkspaceId) -> Result<(), String> {
        self.select_retained_workspace_inner(id)
    }
    fn select_retained_workspace_inner(&mut self, id: WorkspaceId) -> Result<(), String> {
        let definition = self
            .0
            .writer
            .metadata
            .workspaces
            .get(&id)
            .ok_or("workspace unavailable")?;
        let root = definition.project_id.as_path().to_path_buf();
        let service = minipi_backend::files::WorkspaceService::for_workspace(&root, id.clone())
            .map_err(|e| e.to_string())?
            .with_logger(self.0.metadata.logger.clone());
        let owner = self.0.owner.as_mut().ok_or("backend owner unavailable")?;
        let workspace = minipi_api::WorkspaceKey {
            backend: owner.0.backend_id().clone(),
            workspace: id.clone(),
        };
        // Reacquiring an existing slot returns its original token/service. No release,
        // stop, rebind, session creation or replacement owner is involved.
        let token = owner
            .0
            .acquire_workspace(workspace.clone())
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let logger = self.0.metadata.logger.clone();
        let original_context = minipi_logging::LogScope::capture()
            .map(|scope| scope.context().clone())
            .unwrap_or_default();
        let emit = |reason, binding: Option<&minipi_backend::app::HostBinding>| {
            if let Some(logger) = &logger {
                let context = binding
                    .and_then(|binding| binding.service())
                    .map(|service| {
                        let service_ref = logger
                            .reference(
                                minipi_logging::IdentityKind::Service,
                                None,
                                &format!(
                                    "{}:{}:{}",
                                    service.backend.as_str().len(),
                                    service.backend.as_str(),
                                    service.epoch
                                ),
                            )
                            .expect("bounded service");
                        original_context
                            .clone()
                            .with_reference(minipi_logging::IdentityKind::Service, service_ref)
                    })
                    .unwrap_or_else(|| original_context.clone());
                let backend_ref = logger.reference(
                    minipi_logging::IdentityKind::Service,
                    None,
                    workspace.backend.as_str(),
                );
                let context = if let Some(workspace_ref) = logger.reference(
                    minipi_logging::IdentityKind::Workspace,
                    backend_ref.as_ref(),
                    workspace.workspace.as_str(),
                ) {
                    context.with_reference(minipi_logging::IdentityKind::Workspace, workspace_ref)
                } else {
                    context
                };
                logger.emit(&crate::instrumentation::ACQUIRE_RESULT, &context, |f| {
                    f.label("reason", reason);
                    f.label("phase", "acquire");
                });
            }
        };
        let (binding, handle) = wait_acquired(|| owner.0.poll_workspace(&token), deadline, &emit)?;
        let state = &self.0.writer.metadata;
        self.0.writer.schedule_navigation(Navigation {
            project_order: state.project_order.clone(),
            workspace_order: state.workspace_order.clone(),
            active_workspace: Some(id.clone()),
        })?;
        let session_root = self
            .0
            .metadata
            .session_root_override
            .clone()
            .or_else(|| minipi_pi::history::index::default_session_root(&root))
            .unwrap_or_else(|| root.join(".pi-sessions"));
        self.0.selected = Some(StartupScope {
            workspace: workspace.clone(),
            token: token.clone(),
            binding,
            handle,
            workspace_root: root.clone(),
            session_root,
        });
        self.0.metadata.file_service = Some(service);
        self.0.metadata.restored.insert(
            id.clone(),
            crate::capture::restored_saved(
                &self.0.writer.metadata.snapshots[&id],
                &self.0.writer.metadata,
            ),
        );
        self.1 = Some(NativeSelectedDescriptor {
            workspace,
            token,
            root,
        });
        Ok(())
    }
}

fn wait_acquired(
    mut poll: impl FnMut()
        -> Result<minipi_backend::app::WorkspaceAcquirePoll, minipi_api::BackendError>,
    deadline: Instant,
    emit: &impl Fn(&'static str, Option<&minipi_backend::app::HostBinding>),
) -> Result<(minipi_backend::app::HostBinding, minipi_api::BackendHandle), String> {
    loop {
        let polled = match poll() {
            Ok(result) => result,
            Err(error) => {
                emit("failed", None);
                return Err(error.to_string());
            }
        };
        match polled {
            minipi_backend::app::WorkspaceAcquirePoll::Ready { binding, handle } => {
                emit("ready", Some(&binding));
                return Ok((binding, handle));
            }
            minipi_backend::app::WorkspaceAcquirePoll::Failed(error) => {
                emit("failed", None);
                return Err(error.to_string());
            }
            _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            _ => {
                emit("deadline_exceeded", None);
                return Err("workspace acquisition timed out".into());
            }
        }
    }
}
#[cfg(test)]
#[path = "navigation/tests.rs"]
mod tests;
