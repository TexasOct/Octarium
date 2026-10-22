//! Background-only removal using the original release and writer receipts.
use super::*;
use minipi_api::{Command, CommandResult, Query, QueryResult, RequestHandle};
use minipi_app_ui::client::NavigationRemoval;

fn wait<T: Clone>(request: RequestHandle<T>, deadline: Instant) -> Result<T, String> {
    super::request_wait::wait(
        request,
        deadline,
        "workspace removal deadline exceeded; an admitted operation may still be settling",
    )
}

fn admit<T>(
    submit: impl FnMut() -> Result<T, minipi_api::BackendError>,
    deadline: Instant,
) -> Result<T, String> {
    super::request_wait::admit(
        submit,
        deadline,
        "workspace removal admission deadline exceeded",
    )
}
impl NativeStartupResources {
    pub(crate) fn remove_navigation_captured(
        &mut self,
        request: &NavigationRemoval,
        deadline: Instant,
    ) -> Result<(), minipi_app_ui::client::NavigationRemovalFailure> {
        let mut effect_uncertain = false;
        self.remove_navigation_inner(request, deadline, &mut effect_uncertain)
            .map_err(|error| minipi_app_ui::client::NavigationRemovalFailure {
                error,
                effect_uncertain,
            })
    }
    fn remove_navigation_inner(
        &mut self,
        request: &NavigationRemoval,
        deadline: Instant,
        effects: &mut bool,
    ) -> Result<(), String> {
        let owner = self.0.owner.as_mut().ok_or("backend owner unavailable")?;
        let registry = owner.0.registry();
        let authority = registry
            .capture_release_authority()
            .map_err(|e| e.to_string())?;
        if request.authority.as_ref() != Some(&authority) {
            return Err("Original registry authority changed; review removal again".into());
        }
        let mut candidate = self.0.writer.metadata.clone();
        for workspace in &request.workspaces {
            candidate
                .remove_workspace(&workspace.id)
                .map_err(|e| e.to_string())?;
        }
        if let Some(project) = &request.project {
            candidate
                .remove_project(&project.id)
                .map_err(|e| e.to_string())?;
        }
        if request
            .workspaces
            .iter()
            .any(|w| authority.workspaces.get(&w.id) != Some(w))
            || request
                .project
                .as_ref()
                .is_some_and(|p| authority.projects.get(&p.id) != Some(p))
        {
            return Err("The removal target changed; review it again".into());
        }
        if let Some(project) = &request.project {
            let mut current: Vec<_> = authority
                .workspaces
                .values()
                .filter(|w| w.project_id == project.id)
                .map(|w| w.id.clone())
                .collect();
            let mut requested: Vec<_> = request.workspaces.iter().map(|w| w.id.clone()).collect();
            current.sort_by(|a, b| a.as_str().cmp(b.as_str()));
            requested.sort_by(|a, b| a.as_str().cmp(b.as_str()));
            if current != requested {
                return Err("Project membership changed; review removal again".into());
            }
        }
        let mut prepared = Vec::new();
        let mut unobserved_preparation = false;
        let mut persistence_started = false;
        let result = (|| -> Result<(), String> {
            for workspace in &request.workspaces {
                let key = minipi_api::WorkspaceKey {
                    backend: authority.backend_id.clone(),
                    workspace: workspace.id.clone(),
                };
                let token = owner
                    .0
                    .acquire_workspace(key.clone())
                    .map_err(|e| e.to_string())?;
                let handle = loop {
                    match owner.0.poll_workspace(&token).map_err(|e| e.to_string())? {
                        minipi_backend::app::WorkspaceAcquirePoll::Ready { handle, .. } => {
                            break handle;
                        }
                        minipi_backend::app::WorkspaceAcquirePoll::Failed(error) => {
                            return Err(error.to_string());
                        }
                        _ if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(2))
                        }
                        _ => return Err("workspace acquisition deadline exceeded".into()),
                    }
                };
                let admission = admit(
                    || {
                        handle.command(Command::PrepareWorkspaceReleaseBy {
                            workspace: key.clone(),
                            admission_deadline: deadline,
                        })
                    },
                    deadline,
                )?;
                let preparation = match wait(admission.clone(), deadline) {
                    Ok(CommandResult::Prepared(preparation)) => preparation,
                    Err(error) => {
                        unobserved_preparation = !matches!(
                            admission.try_poll(),
                            Ok(minipi_api::RequestPoll::Ready(Err(_)))
                        );
                        *effects |= unobserved_preparation;
                        return Err(error);
                    }
                    _ => {
                        unobserved_preparation = true;
                        *effects = true;
                        return Err("workspace release did not return a preparation".into());
                    }
                };
                let valid = preparation.registry == authority;
                prepared.push((handle, preparation, token, false));
                if !valid {
                    return Err("registry changed during removal preparation".into());
                }
            }
            for (handle, preparation, _, _) in &prepared {
                wait(
                    admit(
                        || {
                            handle.command(Command::ApproveWorkspaceRelease {
                                token: preparation.token.clone(),
                                leases: preparation.leases.clone(),
                            })
                        },
                        deadline,
                    )?,
                    deadline,
                )?;
                match wait(
                    admit(
                        || {
                            handle.query(Query::ValidateWorkspaceRelease {
                                token: preparation.token.clone(),
                            })
                        },
                        deadline,
                    )?,
                    deadline,
                )? {
                    QueryResult::ReleaseValidated(current)
                        if current.token == preparation.token
                            && current.leases == preparation.leases
                            && current.registry == preparation.registry => {}
                    _ => return Err("workspace release approval changed".into()),
                }
            }
            for (handle, preparation, _, committed) in &mut prepared {
                let command = admit(
                    || {
                        handle.command(Command::CommitWorkspaceRelease {
                            token: preparation.token.clone(),
                        })
                    },
                    deadline,
                )?;
                *effects = true;
                *committed = true;
                if let Err(error) = wait(command.clone(), deadline) {
                    if matches!(
                        command.try_poll(),
                        Ok(minipi_api::RequestPoll::Ready(Err(_)))
                    ) {
                        // A terminal refusal may still permit cancellation. The
                        // backend token guard decides whether effects committed.
                        *committed = false;
                    }
                    return Err(error);
                }
                loop {
                    let progress = wait(
                        admit(
                            || {
                                handle.query(Query::WorkspaceReleaseProgress {
                                    token: preparation.token.clone(),
                                })
                            },
                            deadline,
                        )?,
                        deadline,
                    )?;
                    match progress {
                        QueryResult::ReleaseProgress(p) if !p.failures.is_empty() => {
                            return Err(format!("workspace release failed: {:?}", p.failures));
                        }
                        QueryResult::ReleaseProgress(p)
                            if p.pending.is_empty() && p.released == preparation.leases =>
                        {
                            break;
                        }
                        _ if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(2))
                        }
                        _ => return Err("workspace release did not settle".into()),
                    }
                }
            }
            for (_, _, token, _) in &prepared {
                owner
                    .0
                    .begin_workspace_retirement(token, deadline)
                    .map_err(|e| e.to_string())?;
                loop {
                    match owner
                        .0
                        .poll_workspace_retirement(token)
                        .map_err(|e| e.to_string())?
                    {
                        minipi_backend::app::OwnerShutdownPoll::Complete => break,
                        minipi_backend::app::OwnerShutdownPoll::Failed(e) => {
                            return Err(e.to_string());
                        }
                        _ if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(2))
                        }
                        _ => return Err("workspace retirement deadline exceeded".into()),
                    }
                }
            }
            let ids = request
                .workspaces
                .iter()
                .map(|w| w.id.clone())
                .collect::<Vec<_>>();
            let projects = request
                .project
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>();
            *effects = true;
            persistence_started = true;
            let mut receipt = self
                .0
                .writer
                .activated
                .as_mut()
                .ok_or("activated client writer unavailable")?
                .schedule_captured_workspace_removal(
                    minipi_backend::persistence::CapturedClientWorkspaceRemoval::new(
                        minipi_backend::persistence::ClientWorkspaceRemoval {
                            backend_id: authority.backend_id.clone(),
                            workspaces: ids.clone(),
                            projects,
                        },
                        authority.clone(),
                        deadline,
                    ),
                )?;
            loop {
                if let Some(result) = receipt.try_poll() {
                    result?;
                    break;
                }
                if Instant::now() >= deadline {
                    return Err(
                        "client removal acknowledgement timed out; do not replay the removal"
                            .into(),
                    );
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let receipt = registry
                .remove_captured(minipi_backend::workspaces::CapturedRegistryRemoval {
                    authority: authority.clone(),
                    workspaces: ids,
                    project: request.project.as_ref().map(|p| p.id.clone()),
                    deadline,
                })
                .map_err(|e| {
                    format!(
                        "{} (write outcome uncertain: {})",
                        e.error, e.effect_uncertain
                    )
                })?;
            registry
                .with_removal_receipt(&receipt, || {
                    self.0.writer.metadata = candidate;
                    for workspace in &request.workspaces {
                        self.0.metadata.restored.remove(&workspace.id);
                    }
                    let state = &self.0.writer.metadata;
                    self.0.metadata.workspaces = minipi_app_ui::client::StartupWorkspaces {
                        projects: state.projects.values().cloned().collect(),
                        workspaces: state.workspaces.values().cloned().collect(),
                        navigation: minipi_app_ui::client::Navigation {
                            project_order: state.project_order.clone(),
                            workspace_order: state.workspace_order.clone(),
                            active_workspace: state.active_workspace.clone(),
                        },
                    };
                    if self.0.selected.as_ref().is_some_and(|s| {
                        request
                            .workspaces
                            .iter()
                            .any(|w| w.id == s.workspace.workspace)
                    }) {
                        self.0.selected = None;
                        self.1 = None;
                    }
                })
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(mut error) = result {
            let mut cancelled_all = !unobserved_preparation && !persistence_started;
            for (handle, preparation, _, committed) in prepared {
                if !committed {
                    let cancel = admit(
                        || {
                            handle.command(Command::CancelWorkspaceRelease {
                                token: preparation.token.clone(),
                            })
                        },
                        deadline,
                    )
                    .and_then(|request| wait(request, deadline));
                    if let Err(cleanup) = cancel {
                        cancelled_all = false;
                        *effects = true;
                        error.push_str(&format!("; release cancellation unresolved: {cleanup}"));
                    }
                } else {
                    cancelled_all = false;
                }
            }
            if cancelled_all {
                *effects = false;
            }
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minipi_app_ui::{
        client::{NativeWindowResources, StartupView},
        ports::StartupPort,
    };
    use minipi_backend::{
        app::{AppServices, StartupConfig},
        persistence::{UiMetadataStore, UiStateV3},
        workspaces::dock::WorkspaceSnapshot,
    };
    use minipi_domain::workspace::*;

    fn fixture() -> (tempfile::TempDir, NativeStartupResources) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        std::fs::write(root.join("keep.txt"), "project file").unwrap();
        let project = ProjectId::from_persisted_path(&root).unwrap();
        let mut state = UiStateV3::default();
        state.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: "Project".into(),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        for name in ["first", "second"] {
            let id = WorkspaceId::parse(name).unwrap();
            state.workspaces.insert(
                id.clone(),
                WorkspaceDefinition {
                    id: id.clone(),
                    project_id: project.clone(),
                    name: name.into(),
                    session_ids: vec![],
                },
            );
            state.workspace_order.push(id.clone());
            state
                .snapshots
                .insert(id.clone(), WorkspaceSnapshot::for_workspace(id, &root));
        }
        state.active_workspace = Some(WorkspaceId::parse("first").unwrap());
        let path = root.join("metadata.json");
        UiMetadataStore::new(path.clone()).save(&state).unwrap();
        let resources = NativeStartupResources::new(
            LocalStartup(AppServices::from_config(StartupConfig {
                metadata_path: path,
                session_root_override: Some(root.join("history")),
            }))
            .resolve(1),
        );
        (directory, resources)
    }
    #[test]
    fn native_removal_prunes_exact_client_refs_and_cascades_project_without_touching_files() {
        let (directory, mut resources) = fixture();
        let workspace = WorkspaceId::parse("first").unwrap();
        let file = WorkspaceFileId::new("keep.txt").unwrap();
        resources
            .0
            .drafts
            .save(&minipi_backend::persistence::FileDraft {
                workspace_id: workspace.clone(),
                file_id: file.clone(),
                revision: 7,
                text: "unsaved text".into(),
                baseline_text: None,
                baseline_fingerprint: None,
                line_ending: minipi_backend::files::LineEnding::Lf,
                source_state: minipi_backend::persistence::DraftSourceState::Dirty,
            })
            .unwrap();
        let history = directory.path().join("history");
        std::fs::create_dir_all(&history).unwrap();
        let transcript = "{\"type\":\"session\",\"id\":\"retained\"}\n";
        std::fs::write(history.join("retained.jsonl"), transcript).unwrap();
        let view = resources.workspaces();
        let first = view
            .workspaces
            .iter()
            .find(|w| w.id.as_str() == "first")
            .unwrap()
            .clone();
        let mut request = NavigationRemoval {
            authority: None,
            workspaces: vec![first],
            project: None,
        };
        resources.capture_navigation_removal(&mut request).unwrap();
        resources
            .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
            .unwrap();
        assert_eq!(resources.workspaces().workspaces.len(), 1);
        assert!(resources.workspaces().navigation.active_workspace.is_none());
        assert!(resources.selected_descriptor().unwrap().is_none());
        let mut request = NavigationRemoval {
            authority: None,
            workspaces: resources.workspaces().workspaces.clone(),
            project: Some(resources.workspaces().projects[0].clone()),
        };
        resources.capture_navigation_removal(&mut request).unwrap();
        resources
            .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
            .unwrap();
        assert!(resources.workspaces().projects.is_empty());
        assert!(resources.0.writer.metadata.snapshots.is_empty());
        let registry = resources.0.owner.as_ref().unwrap().0.registry();
        assert!(registry.snapshot().workspaces.is_empty());
        assert!(registry.snapshot().projects.is_empty());
        assert_eq!(
            std::fs::read_to_string(directory.path().join("keep.txt")).unwrap(),
            "project file"
        );
        assert_eq!(
            resources
                .0
                .drafts
                .load(&workspace, &file)
                .unwrap()
                .unwrap()
                .text,
            "unsaved text"
        );
        assert_eq!(
            std::fs::read_to_string(history.join("retained.jsonl")).unwrap(),
            transcript
        );
        // Reopen from disk rather than trusting only the updated view.
        let owner = &resources.0.owner.as_ref().unwrap().0;
        let backend: serde_json::Value = serde_json::from_slice(
            &std::fs::read(owner.paths().backend_state_path(owner.generation())).unwrap(),
        )
        .unwrap();
        assert!(backend["workspaces"].as_object().unwrap().is_empty());
        assert!(backend["projects"].as_object().unwrap().is_empty());
        let client =
            std::fs::read_to_string(owner.paths().client_state_path(owner.generation())).unwrap();
        assert!(!client.contains("\"first\"") && !client.contains("\"second\""));
    }
    #[test]
    fn changed_target_is_refused_before_client_references_are_removed() {
        let (_directory, mut resources) = fixture();
        let mut request = NavigationRemoval {
            authority: None,
            workspaces: resources.workspaces().workspaces.clone(),
            project: Some(resources.workspaces().projects[0].clone()),
        };
        resources.capture_navigation_removal(&mut request).unwrap();
        let registry = resources.0.owner.as_ref().unwrap().0.registry();
        let mut changed = request.workspaces[0].clone();
        changed.name = "replacement".into();
        registry.update_workspace(changed).unwrap();
        let failure = resources
            .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
            .unwrap_err();
        assert!(!failure.effect_uncertain);
        assert_eq!(resources.workspaces().workspaces.len(), 2);
        assert_eq!(resources.0.writer.metadata.snapshots.len(), 2);
    }
}
