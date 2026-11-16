//! Session launch admission, native bindings and agent overrides.

use octarium_api::{
    commands::CommandResult,
    error::{BackendError, ErrorCode},
};
use octarium_domain::{
    SessionId,
    workspace::{ProjectId, WorkspaceId},
};

use super::WorkspaceRegistryAdapter;
use crate::persistence::BackendStateError;

impl WorkspaceRegistryAdapter {
    pub fn project_agent(&self, project: &ProjectId, legacy: &str) -> Result<String, BackendError> {
        let state = self
            .state
            .lock()
            .map_err(|_| BackendError::new(ErrorCode::WorkerFailed, "registry poisoned"))?;
        if !state.state.projects.contains_key(project) {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "project is not registered",
            ));
        }
        Ok(state
            .state
            .project_agents
            .get(project)
            .cloned()
            .unwrap_or_else(|| legacy.into()))
    }
    pub fn set_project_agent(
        &self,
        project: &ProjectId,
        agent: String,
        legacy: &str,
    ) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.mutate(|candidate| {
                if !candidate.projects.contains_key(project) {
                    return Err(BackendStateError::InvalidProject);
                }
                for session in candidate
                    .workspaces
                    .values()
                    .flat_map(|workspace| workspace.session_ids.iter())
                {
                    candidate
                        .session_agents
                        .entry(session.clone())
                        .or_insert_with(|| legacy.into());
                }
                candidate.project_agents.insert(project.clone(), agent);
                Ok(())
            })?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }
    pub fn session_agent(
        &self,
        workspace: &WorkspaceId,
        id: &SessionId,
        legacy: &str,
    ) -> Result<Option<String>, BackendError> {
        let state = self
            .state
            .lock()
            .map_err(|_| BackendError::new(ErrorCode::WorkerFailed, "registry poisoned"))?;
        let definition =
            state.state.workspaces.get(workspace).ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "workspace is not registered")
            })?;
        if let Some(owner) = state.state.session_owner(id) {
            if owner != workspace {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "session belongs to another workspace",
                ));
            }
            return Ok(Some(
                state
                    .state
                    .session_agents
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| legacy.into()),
            ));
        }
        let _ = definition;
        Ok(None)
    }
    /// Retention atomically admits membership and immutable adapter ownership.
    /// Discovery supplies provenance, never a replacement for an existing owner.
    pub fn bind_session_agent(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        discovered: Option<&str>,
        legacy: &str,
    ) -> Result<String, BackendError> {
        self.bind_session_launch(workspace, id, discovered, legacy)
            .map(|(agent, _)| agent)
    }

    pub fn bind_session_launch(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        discovered: Option<&str>,
        legacy: &str,
    ) -> Result<(String, u64), BackendError> {
        let mut bound = None;
        let mut revision = 0;
        self.mutate(|state| {
            state.mutate(|candidate| {
                let agent = if let Some(owner) = candidate.session_owner(&id) {
                    if owner != workspace {
                        return Err(BackendStateError::DuplicateSessionOwner);
                    }
                    let agent = candidate
                        .session_agents
                        .get(&id)
                        .map(String::as_str)
                        .unwrap_or(legacy);
                    if discovered.is_some_and(|key| key != agent) {
                        return Err(BackendStateError::DuplicateSessionOwner);
                    }
                    agent.to_owned()
                } else {
                    let definition = candidate
                        .workspaces
                        .get(workspace)
                        .ok_or(BackendStateError::InvalidProject)?;
                    let agent = discovered
                        .or_else(|| {
                            candidate
                                .project_agents
                                .get(&definition.project_id)
                                .map(String::as_str)
                        })
                        .unwrap_or(legacy)
                        .to_owned();
                    candidate.assign_session(workspace, id.clone())?;
                    agent
                };
                candidate.session_agents.insert(id.clone(), agent.clone());
                bound = Some(agent);
                Ok(())
            })?;
            revision = state.session_epochs.get(&id).copied().unwrap_or(0);
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok((bound.expect("successful session binding"), revision))
    }
    /// Creates a fresh immutable session owner and updates its project's default
    /// in one durable registry revision. Existing session ownership is unchanged.
    pub fn bind_new_session_with_project_agent(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        agent: &str,
        legacy: &str,
    ) -> Result<(String, u64), BackendError> {
        let mut epoch = 0;
        self.mutate(|state| {
            state.mutate(|candidate| {
                if candidate.session_owner(&id).is_some() {
                    return Err(BackendStateError::DuplicateSessionOwner);
                }
                let project = candidate
                    .workspaces
                    .get(workspace)
                    .ok_or(BackendStateError::MissingWorkspace)?
                    .project_id
                    .clone();
                // Missing legacy owners must be frozen before changing any
                // inherited project preference, never rebound to today's choice.
                for session in candidate
                    .workspaces
                    .values()
                    .flat_map(|definition| definition.session_ids.iter())
                {
                    candidate
                        .session_agents
                        .entry(session.clone())
                        .or_insert_with(|| legacy.to_owned());
                }
                candidate.project_agents.insert(project, agent.to_owned());
                candidate
                    .workspaces
                    .get_mut(workspace)
                    .expect("validated workspace")
                    .session_ids
                    .push(id.clone());
                candidate
                    .session_agents
                    .insert(id.clone(), agent.to_owned());
                // BackendStateV1::mutate validates membership, capacity and
                // agent identities before publishing this single candidate.
                Ok(())
            })?;
            epoch = state.session_epochs[&id];
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok((agent.to_owned(), epoch))
    }

    pub fn find_native_binding(
        &self,
        agent: &octarium_agent_protocol::AgentKey,
        native: &SessionId,
    ) -> Option<crate::persistence::SessionBinding> {
        self.state
            .lock()
            .ok()?
            .state
            .session_bindings
            .values()
            .find(|binding| binding.agent == *agent && binding.native.session_id == *native)
            .cloned()
    }
    pub fn session_binding(&self, id: &SessionId) -> Option<crate::persistence::SessionBinding> {
        self.state
            .lock()
            .ok()?
            .state
            .session_bindings
            .get(id)
            .cloned()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn confirm_session_binding(
        &self,
        binding: crate::persistence::SessionBinding,
    ) -> Result<(), BackendError> {
        self.mutate(|state| {
            state.bind_native(binding)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(())
    }

    pub fn confirm_session_launch(
        &self,
        binding: crate::persistence::SessionBinding,
        revision: u64,
    ) -> Result<(), BackendError> {
        self.mutate(|state| {
            if state
                .session_epochs
                .get(&binding.session_id)
                .copied()
                .unwrap_or(0)
                != revision
            {
                return Err(BackendStateError::ConflictingSessionBinding);
            }
            state.bind_native(binding)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(())
    }

    /// Retention claims exact local ownership and native identity atomically.
    pub fn admit_native_sessions(
        &self,
        workspace: &WorkspaceId,
        candidates: Vec<(
            SessionId,
            octarium_agent_protocol::AgentKey,
            octarium_agent_protocol::NativeSessionIdentity,
        )>,
    ) -> Result<Vec<SessionId>, BackendError> {
        let mut locals = Vec::with_capacity(candidates.len());
        self.mutate(|state| {
            state.mutate(|candidate| {
                for (proposed, agent, native) in candidates {
                    if let Some(binding) = candidate.session_bindings.values().find(|binding| {
                        binding.agent == agent && binding.native.session_id == native.session_id
                    }) {
                        if binding.workspace_id != *workspace
                            || binding.native != native
                            || binding.session_id != proposed
                        {
                            return Err(BackendStateError::ConflictingSessionBinding);
                        }
                        locals.push(binding.session_id.clone());
                    } else {
                        if candidate.session_bindings.contains_key(&proposed)
                            || candidate
                                .session_agents
                                .get(&proposed)
                                .is_some_and(|owner| owner != agent.as_str())
                        {
                            return Err(BackendStateError::ConflictingSessionBinding);
                        }
                        candidate.assign_session(workspace, proposed.clone())?;
                        candidate
                            .session_agents
                            .insert(proposed.clone(), agent.as_str().to_owned());
                        candidate.session_bindings.insert(
                            proposed.clone(),
                            crate::persistence::SessionBinding::new(
                                proposed.clone(),
                                workspace.clone(),
                                agent,
                                native,
                            ),
                        );
                        locals.push(proposed);
                    }
                }
                Ok(())
            })?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(locals)
    }
}
