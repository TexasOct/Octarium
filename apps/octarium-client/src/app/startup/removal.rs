//! Background-only removal using the original release and writer receipts.
use octarium_api::{Command, CommandResult, Query, QueryResult, RequestHandle};
use octarium_ui_app::client::NavigationRemoval;

use super::*;

fn wait<T: Clone>(request: RequestHandle<T>, deadline: Instant) -> Result<T, String> {
    super::request_wait::wait(
        request,
        deadline,
        "workspace removal deadline exceeded; an admitted operation may still be settling",
    )
}

fn admit<T>(
    submit: impl FnMut() -> Result<T, octarium_api::BackendError>,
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
    ) -> Result<(), octarium_ui_app::client::NavigationRemovalFailure> {
        let started = octarium_logging::LogScope::capture()
            .map(|scope| scope.started())
            .unwrap_or_else(Instant::now);
        let selected = self.0.selected.as_ref().is_some_and(|scope| {
            request
                .workspaces
                .iter()
                .any(|w| w.id == scope.workspace.workspace)
        });
        let context = octarium_logging::LogScope::capture()
            .map(|scope| scope.context().clone())
            .unwrap_or_else(|| self.0.metadata.log_context.clone());
        let target = request.workspaces.first().and_then(|workspace| {
            self.0
                .owner
                .as_ref()
                .map(|owner| octarium_api::WorkspaceKey {
                    backend: owner.0.backend_id().clone(),
                    workspace: workspace.id.clone(),
                })
        });
        let mut phase = "validate";
        let mut effect_uncertain = false;
        let result =
            self.remove_navigation_inner(request, deadline, &mut effect_uncertain, &mut phase);
        if let Some(logger) = &self.0.metadata.logger {
            logger.emit(
                if result.is_ok() {
                    &crate::instrumentation::REMOVAL_COMPLETED
                } else {
                    &crate::instrumentation::REMOVAL_FAILED
                },
                &context,
                |f| {
                    f.unsigned("workspace_count", request.workspaces.len() as u64);
                    f.boolean("project_present", request.project.is_some());
                    f.boolean("selected", selected);
                    if let Some(reference) = target.as_ref().and_then(|target| {
                        logger.reference(
                            octarium_logging::IdentityKind::Workspace,
                            None,
                            &format!("{}:{}", target.backend.as_str(), target.workspace.as_str()),
                        )
                    }) {
                        f.reference("workspace_ref", &reference);
                    }
                    f.label("phase", phase);
                    f.label(
                        "effect",
                        if result.is_ok() {
                            "confirmed"
                        } else if effect_uncertain {
                            "uncertain"
                        } else {
                            "none"
                        },
                    );
                    f.unsigned(
                        "duration_ms",
                        started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                    );
                },
            );
        }
        result.map_err(|error| octarium_ui_app::client::NavigationRemovalFailure {
            error,
            effect_uncertain,
        })
    }
    fn remove_navigation_inner(
        &mut self,
        request: &NavigationRemoval,
        deadline: Instant,
        effects: &mut bool,
        phase: &mut &'static str,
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
        *phase = "release";
        let mut prepared = Vec::new();
        let mut unobserved_preparation = false;
        let mut persistence_started = false;
        let result = (|| -> Result<(), String> {
            for workspace in &request.workspaces {
                let key = octarium_api::WorkspaceKey {
                    backend: authority.backend_id.clone(),
                    workspace: workspace.id.clone(),
                };
                let token = owner
                    .0
                    .acquire_workspace(key.clone())
                    .map_err(|e| e.to_string())?;
                let handle = loop {
                    match owner.0.poll_workspace(&token).map_err(|e| e.to_string())? {
                        crate::workspaces::WorkspaceAcquirePoll::Ready { handle, .. } => {
                            break handle;
                        }
                        crate::workspaces::WorkspaceAcquirePoll::Failed(error) => {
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
                            Ok(octarium_api::RequestPoll::Ready(Err(_)))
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
                        Ok(octarium_api::RequestPoll::Ready(Err(_)))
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
                        crate::OwnerShutdownPoll::Complete => break,
                        crate::OwnerShutdownPoll::Failed(e) => {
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
            *phase = "persistence";
            let mut receipt = self
                .0
                .writer
                .activated
                .as_mut()
                .ok_or("activated client writer unavailable")?
                .schedule_captured_workspace_removal(
                    octarium_store::persistence::CapturedClientWorkspaceRemoval::new(
                        octarium_store::persistence::ClientWorkspaceRemoval {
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
                .remove_captured_released(
                    octarium_store::workspaces::CapturedRegistryRemoval {
                        authority: authority.clone(),
                        workspaces: ids,
                        project: request.project.as_ref().map(|p| p.id.clone()),
                        deadline,
                    },
                    &prepared
                        .iter()
                        .map(|(_, preparation, _, _)| preparation.clone())
                        .collect::<Vec<_>>(),
                )
                .map_err(|e| {
                    format!(
                        "{} (write outcome uncertain: {})",
                        e.error, e.effect_uncertain
                    )
                })?;
            *phase = "adoption";
            registry
                .with_removal_receipt(&receipt, || {
                    self.0.writer.metadata = candidate;
                    for workspace in &request.workspaces {
                        self.0.metadata.restored.remove(&workspace.id);
                    }
                    let state = &self.0.writer.metadata;
                    self.0.metadata.workspaces = octarium_ui_app::client::StartupWorkspaces {
                        projects: state.projects.values().cloned().collect(),
                        workspaces: state.workspaces.values().cloned().collect(),
                        navigation: octarium_ui_app::client::Navigation {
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
            *phase = "completed";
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

#[cfg(all(test, feature = "legacy-test-support"))]
mod tests;
