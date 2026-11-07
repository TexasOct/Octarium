//! Captured deletion: admission fence, committed release proof, physical drain,
//! then the original registry compare-and-write. Never replays a mutation.
use octarium_api::{Command, CommandResult, Query, QueryResult, RequestHandle, RequestPoll};
use octarium_store::workspaces::CapturedRegistryRemoval;
use octarium_wire::{WireRegistryRemoval, WireRegistryRemovalReceipt};

use super::*;

impl DaemonState {
    /// An admitted mutation can have effects even when its eventual receipt is
    /// failed or unknown. Never leave an earlier release usable across it.
    pub fn admit_command<T>(
        &self,
        workspace: &WorkspaceKey,
        command: &Command,
        admit: impl FnOnce() -> Result<T, octarium_api::BackendError>,
    ) -> Result<(T, u64), octarium_api::BackendError> {
        let mut slots = self.workspaces.lock().expect("workspace mutex poisoned");
        let slot = slots.get_mut(workspace).ok_or_else(|| {
            octarium_api::BackendError::new(
                octarium_api::ErrorCode::NotOpen,
                "workspace is no longer retained",
            )
        })?;
        let revision = slot.release_revision.checked_add(1).ok_or_else(|| {
            octarium_api::BackendError::new(
                octarium_api::ErrorCode::QueueFull,
                "workspace command revision exhausted",
            )
        })?;
        // command() only performs bounded memory admission. Keep that ordering
        // atomic with proof invalidation, but never wait for its receipt here.
        let pending = admit()?;
        slot.release_revision = revision;
        match command {
            Command::ApproveWorkspaceRelease { .. } => {}
            Command::CommitWorkspaceRelease { .. } => {
                if let Some((_, committed)) = &mut slot.release {
                    *committed = false;
                }
            }
            _ => slot.release = None,
        }
        Ok((pending, revision))
    }

    /// Retain only successful, still-current backend receipts, not client claims
    /// or a late completion that raced a subsequently admitted mutation.
    pub fn observe_release_command(
        &self,
        workspace: &WorkspaceKey,
        revision: u64,
        command: &Command,
        result: &CommandResult,
    ) {
        let mut slots = self.workspaces.lock().expect("workspace mutex poisoned");
        let Some(slot) = slots.get_mut(workspace) else {
            return;
        };
        if revision != slot.release_revision {
            return;
        }
        match (command, result) {
            (_, CommandResult::Prepared(preparation)) => {
                slot.release = Some((preparation.clone(), false))
            }
            (Command::CommitWorkspaceRelease { token }, _) => {
                if let Some((preparation, committed)) = &mut slot.release
                    && &preparation.token == token
                {
                    *committed = true;
                }
            }
            (Command::ApproveWorkspaceRelease { .. }, _) => {}
            _ => slot.release = None,
        }
    }

    pub fn remove_registry(
        &self,
        request: WireRegistryRemoval,
    ) -> Result<WireRegistryRemovalReceipt, WireBackendError> {
        if request.schema != octarium_wire::WIRE_SCHEMA_VERSION
            || request.timeout_ms == 0
            || request.timeout_ms > 10_000
            || !request.client_state_flushed
            || request.workspaces.len() > 64
        {
            return Err(WireBackendError::invalid(
                "invalid removal schema or deadline",
            ));
        }
        let deadline = Instant::now() + Duration::from_millis(request.timeout_ms);
        let authority = request.authority.to_api()?;
        if authority.backend_id != self.service.backend {
            return Err(WireBackendError::new(
                WireErrorCode::WrongBackend,
                "removal belongs to another backend",
            ));
        }
        let ids: Vec<_> = request
            .workspaces
            .iter()
            .map(|id| {
                octarium_domain::workspace::WorkspaceId::parse(id)
                    .map_err(|e| WireBackendError::invalid(e.to_string()))
            })
            .collect::<Result<_, _>>()?;
        let project = request
            .project
            .as_ref()
            .map(|path| {
                octarium_domain::workspace::ProjectId::from_persisted_path(std::path::Path::new(
                    path,
                ))
                .map_err(|e| WireBackendError::invalid(e.to_string()))
            })
            .transpose()?;
        if ids.iter().any(|id| !authority.workspaces.contains_key(id))
            || project.as_ref().is_some_and(|project| {
                !authority.projects.contains_key(project)
                    || authority
                        .workspaces
                        .values()
                        .any(|row| &row.project_id == project && !ids.contains(&row.id))
            })
        {
            return Err(WireBackendError::invalid(
                "captured removal target or complete project membership differs",
            ));
        }
        if ids.len() != request.releases.len()
            || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len()
        {
            return Err(WireBackendError::invalid(
                "removal requires one distinct committed release per workspace",
            ));
        }
        let proofs: Vec<octarium_api::commands::ReleasePreparation> = request
            .releases
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()?;
        let _admission = self.workspace_admission.try_write().map_err(|_| {
            WireBackendError::new(
                WireErrorCode::Busy,
                "another registry removal is in progress",
            )
        })?;
        let registry = self.owner.lock().expect("owner mutex poisoned").registry();
        if registry
            .capture_release_authority()
            .map_err(|e| WireBackendError::from(&e))?
            != authority
        {
            return Err(WireBackendError::new(
                WireErrorCode::StaleRevision,
                "captured registry authority changed",
            ));
        }
        if self
            .tickets
            .lock()
            .expect("ticket mutex poisoned")
            .values()
            .any(|ticket| ids.contains(&ticket.workspace.workspace))
        {
            return Err(WireBackendError::new(
                WireErrorCode::Busy,
                "workspace composition is still pending",
            ));
        }
        let retained = {
            let slots = self.workspaces.lock().expect("workspace mutex poisoned");
            ids.iter()
                .zip(&proofs)
                .map(|(id, proof)| {
                    let key = WorkspaceKey {
                        backend: authority.backend_id.clone(),
                        workspace: id.clone(),
                    };
                    let slot = slots.get(&key).ok_or_else(|| {
                        WireBackendError::new(
                            WireErrorCode::NotOpen,
                            "release service is no longer retained",
                        )
                    })?;
                    if !slot.owners.is_empty() {
                        return Err(WireBackendError::new(
                            WireErrorCode::Busy,
                            "workspace still has observers; release them before removal",
                        ));
                    }
                    let Some((actual, true)) = &slot.release else {
                        return Err(WireBackendError::new(
                            WireErrorCode::Rejected,
                            "workspace has no successful committed release",
                        ));
                    };
                    if proof.registry != authority
                        || actual.token != proof.token
                        || actual.leases != proof.leases
                        || actual.registry != authority
                    {
                        return Err(WireBackendError::new(
                            WireErrorCode::StaleRevision,
                            "workspace release proof changed",
                        ));
                    }
                    Ok((key, slot.token.clone(), slot.handle.clone(), proof.clone()))
                })
                .collect::<Result<Vec<_>, WireBackendError>>()?
        };
        for (_, _, handle, proof) in &retained {
            let pending = loop {
                match handle.query(Query::WorkspaceReleaseProgress {
                    token: proof.token.clone(),
                }) {
                    Ok(pending) => break pending,
                    Err(error)
                        if error.code == octarium_api::ErrorCode::Busy
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => return Err(WireBackendError::from(&error)),
                }
            };
            match wait(pending, deadline)? {
                QueryResult::ReleaseProgress(progress)
                    if progress.failures.is_empty()
                        && progress.pending.is_empty()
                        && progress.released == proof.leases => {}
                _ => {
                    return Err(WireBackendError::new(
                        WireErrorCode::Busy,
                        "committed workspace release has not physically settled",
                    ));
                }
            }
        }
        for (key, token, _, _) in &retained {
            if Instant::now() >= deadline {
                return Err(expired());
            }
            self.owner
                .lock()
                .expect("owner mutex poisoned")
                .begin_workspace_retirement(token, deadline)
                .map_err(|e| WireBackendError::from(&e))?;
            self.git.retire(key);
            self.pty.retire(key);
            loop {
                let poll = self
                    .owner
                    .lock()
                    .expect("owner mutex poisoned")
                    .poll_workspace_retirement(token)
                    .map_err(|e| WireBackendError::from(&e))?;
                match poll {
                    OwnerShutdownPoll::Complete => break,
                    OwnerShutdownPoll::Failed(error) => return Err(WireBackendError::from(&error)),
                    OwnerShutdownPoll::Pending if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(2))
                    }
                    OwnerShutdownPoll::Pending => return Err(expired()),
                }
            }
            self.git.drain_workspace(key, deadline)?;
            self.pty.drain_workspace(key, deadline)?;
            self.workspaces
                .lock()
                .expect("workspace mutex poisoned")
                .remove(key);
        }
        let receipt = registry
            .remove_captured_after_client_handoff(CapturedRegistryRemoval {
                authority,
                workspaces: ids,
                project,
                deadline,
            })
            .map_err(|failure| WireBackendError::from(&failure.error))?;
        Ok(WireRegistryRemovalReceipt {
            schema: octarium_wire::WIRE_SCHEMA_VERSION,
            backend: octarium_wire::WireBackendId::from_api(&receipt.backend_id),
            generation: receipt.generation,
            original_revision: receipt.original_revision,
            revision: receipt.revision,
            removed: receipt
                .removed
                .iter()
                .map(octarium_wire::WireWorkspaceDefinition::from)
                .collect(),
            project: receipt
                .project
                .as_ref()
                .map(octarium_wire::WireProjectMetadata::from),
        })
    }
}
fn expired() -> WireBackendError {
    WireBackendError::new(
        WireErrorCode::DeadlineExceeded,
        "original removal deadline exceeded; do not replay",
    )
}
fn wait<T: Clone>(handle: RequestHandle<T>, deadline: Instant) -> Result<T, WireBackendError> {
    loop {
        match handle.try_poll() {
            Ok(RequestPoll::Ready(result)) => {
                return result.map_err(|e| WireBackendError::from(&e));
            }
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
            Err(error) => return Err(WireBackendError::from(&error)),
        }
        if Instant::now() >= deadline {
            return Err(expired());
        }
        thread::sleep(Duration::from_millis(2));
    }
}
