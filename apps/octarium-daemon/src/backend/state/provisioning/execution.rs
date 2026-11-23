//! One retained daemon attempt on the existing request executor. No session
//! startup state machine lives here: the exact service owns fresh admission,
//! settled settings, dispatch and native acknowledgement.
use std::panic::{AssertUnwindSafe, catch_unwind};

use octarium_api::{ServiceId, WorkspaceKey, workspace::provisioning::WorkspaceReservationRecord};
use octarium_store::workspaces::{WorkspaceDispatchAdmission, WorkspaceRegistryAdapter};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    catalog::WireWorkspacePoll,
    error::{WireBackendError, WireErrorCode},
    workspace::provisioning::{
        WireWorkspaceExecutionAction, WireWorkspaceExecutionReply, WireWorkspaceExecutionRequest,
        WireWorkspaceExecutionState,
    },
};

use super::*;

#[cfg(test)]
mod tests;

const CAPACITY: usize = 64;
// Leave executor workers available for Inspect, explicit release and shutdown.
const MAX_RUNNING: usize = crate::ipc::control::BUSINESS_THREADS / 2;
const DEADLINE: std::time::Duration = std::time::Duration::from_secs(110);

pub(in crate::backend::state) struct Execution {
    original: Box<WorkspaceReservationRecord>,
    state: WireWorkspaceExecutionState,
}

struct Running<'a>(&'a std::sync::atomic::AtomicUsize);
impl<'a> Running<'a> {
    fn acquire(state: &'a DaemonState) -> Result<Self, WireBackendError> {
        use std::sync::atomic::Ordering;
        state
            .provisioning_running
            .try_update(Ordering::AcqRel, Ordering::Acquire, |running| {
                (running < MAX_RUNNING).then_some(running + 1)
            })
            .map_err(|_| {
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    "execution workers are occupied",
                )
            })?;
        Ok(Self(&state.provisioning_running))
    }
}
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

struct Hold<'a> {
    state: &'a DaemonState,
    workspace: WorkspaceKey,
    /// Once an arm may have committed, observer failure is not release proof.
    retained: bool,
}
impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if !self.retained {
            self.state
                .provisioning_holds
                .lock_or_recover()
                .remove(&self.workspace);
        }
    }
}

fn unknown(detail: &str) -> WireWorkspaceExecutionState {
    WireWorkspaceExecutionState::Unknown {
        error: WireBackendError::new(WireErrorCode::UnknownOutcome, detail),
    }
}

impl DaemonState {
    /// Runs only on the existing daemon request executor. Disconnection of the
    /// observer neither drops this stack nor revokes the internal workspace hold.
    /// Duplicates and Inspect observe retained state; they never execute again.
    pub(crate) fn answer_workspace_execution(
        &self,
        request: WireWorkspaceExecutionRequest,
        images: bool,
    ) -> Result<WireWorkspaceExecutionReply, WireBackendError> {
        request.validate()?;
        match request.action {
            WireWorkspaceExecutionAction::Inspect {
                expected_service,
                operation,
            } => {
                let expected = expected_service.to_api()?;
                self.validate_execution_service(&expected, false)?;
                let operation =
                    WorkspaceProvisioningId::parse(operation).map_err(WireBackendError::invalid)?;
                let record = self.workspace_reservation(&operation)?;
                let execution = if let Some(record) = &record {
                    let registry = self.owner.lock_or_recover().registry();
                    let executions = self.provisioning_executions.lock_or_recover();
                    observed_execution(&registry, record, executions.get(&operation))?
                        .unwrap_or(WireWorkspaceExecutionState::Reserved)
                } else {
                    WireWorkspaceExecutionState::Missing
                };
                Ok(WireWorkspaceExecutionReply {
                    schema: WIRE_SCHEMA_VERSION,
                    operation: operation.as_str().to_owned(),
                    record: record.as_ref().map(Into::into),
                    execution,
                })
            }
            WireWorkspaceExecutionAction::Execute {
                expected_service,
                record,
            } => {
                self.validate_execution_service(&expected_service.to_api()?, true)?;
                let record = record.to_api(self.provisioning_client())?;
                if !images && !record.original.intent.payload.attachments.is_empty() {
                    return Err(WireBackendError::new(
                        WireErrorCode::Unsupported,
                        "the text execution route does not accept attachments",
                    ));
                }
                let operation = record.original.intent.operation.clone();
                // Only the exact durable original may occupy retained capacity.
                // This read grants no arm/start permission; the arm transaction
                // independently validates its live membership fences.
                match self.workspace_reservation(&operation)? {
                    Some(original) if original == record => {}
                    Some(_) => {
                        return Err(WireBackendError::new(
                            WireErrorCode::Conflict,
                            "execution original differs from durable reservation",
                        ));
                    }
                    None => {
                        return Err(WireBackendError::new(
                            WireErrorCode::NotFound,
                            "execution reservation is missing",
                        ));
                    }
                }
                let registry = self.owner.lock_or_recover().registry();
                {
                    // Serialize observation and new process-custody admission.
                    // Clone the registry before this lock; never hold owner here.
                    let mut executions = self.provisioning_executions.lock_or_recover();
                    if let Some(observed) =
                        observed_execution(&registry, &record, executions.get(&operation))?
                    {
                        return Ok(execution_reply(&record, observed));
                    }
                    if executions.len() >= CAPACITY {
                        return Err(WireBackendError::new(
                            WireErrorCode::Backpressure,
                            "retained execution custody is full",
                        ));
                    }
                    executions.insert(
                        operation.clone(),
                        Execution {
                            original: Box::new(record.clone()),
                            state: WireWorkspaceExecutionState::Pending,
                        },
                    );
                }
                let execution = match catch_unwind(AssertUnwindSafe(|| {
                    self.run_workspace_execution(&record)
                })) {
                    Ok(Ok(state)) => state,
                    // A marker may have become visible during pre-arm refusal.
                    // Only a successful no-marker read supports a safe refusal.
                    Ok(Err(error)) => match observed_execution(&registry, &record, None) {
                        Ok(Some(observed)) => observed,
                        Ok(None) => WireWorkspaceExecutionState::Refused { error },
                        Err(error) => unknown(&format!(
                            "could not establish pre-dispatch refusal: {error}"
                        )),
                    },
                    Err(_) => unknown("original execution worker panicked; never replay"),
                };
                self.provisioning_executions
                    .lock_or_recover()
                    .get_mut(&operation)
                    .expect("retained executions are never evicted")
                    .state = execution.clone();
                Ok(execution_reply(&record, execution))
            }
        }
    }

    fn validate_execution_service(
        &self,
        expected: &ServiceId,
        exact: bool,
    ) -> Result<(), WireBackendError> {
        if expected.backend != self.service.backend {
            return Err(WireBackendError::new(
                WireErrorCode::WrongBackend,
                "execution belongs to another backend",
            ));
        }
        if exact && expected != &self.service {
            return Err(WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "execution service changed",
            ));
        }
        Ok(())
    }

    fn hold_execution(&self, workspace: &WorkspaceKey) -> Result<Hold<'_>, WireBackendError> {
        // Same ordering as retirement and release publication. Removal holds the
        // exclusive admission guard; every live execution invalidates old proof.
        let _admission = self.workspace_operation()?;
        let mut slots = self.workspaces.lock_or_recover();
        let mut holds = self.provisioning_holds.lock_or_recover();
        if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
            return Err(WireBackendError::new(
                WireErrorCode::Stopping,
                "daemon is stopping",
            ));
        }
        if holds.contains(workspace) {
            return Err(WireBackendError::new(
                WireErrorCode::Busy,
                "workspace has another provisioning original",
            ));
        }
        if let Some(slot) = slots.get_mut(workspace) {
            let revision = slot.release_revision.checked_add(1).ok_or_else(|| {
                WireBackendError::new(
                    WireErrorCode::QueueFull,
                    "workspace command revision exhausted",
                )
            })?;
            slot.release_revision = revision;
            slot.release = None;
        }
        holds.insert(workspace.clone());
        Ok(Hold {
            state: self,
            workspace: workspace.clone(),
            retained: false,
        })
    }

    fn run_workspace_execution(
        &self,
        record: &WorkspaceReservationRecord,
    ) -> Result<WireWorkspaceExecutionState, WireBackendError> {
        if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
            return Err(WireBackendError::new(
                WireErrorCode::Stopping,
                "daemon is stopping",
            ));
        }
        let payload = &record.original.intent.payload;
        if record.effective_agent != "pi"
            || record.effective_settings.model.is_none()
            || record.effective_settings.thinking.is_none()
        {
            return Err(WireBackendError::new(
                WireErrorCode::Unsupported,
                "execution requires explicit Pi model and thinking settings",
            ));
        }
        payload
            .first_prompt_images()
            .map_err(|error| WireBackendError::from(&error))?;
        let _running = Running::acquire(self)?;
        let mut hold = self.hold_execution(&record.destination.workspace)?;
        let registry = self.owner.lock_or_recover().registry();
        // Arm before any startup. Historical/lost-ack markers cannot cause even
        // speculative startup. The new winner is consumed on every later exit.
        let winner = {
            let _admission = self.workspace_operation()?;
            hold.retained = true;
            match registry.arm_workspace_dispatch(record) {
                Ok(WorkspaceDispatchAdmission::Won(winner)) => {
                    hold.retained = true;
                    winner
                }
                Ok(WorkspaceDispatchAdmission::AlreadyArmed(_)) => {
                    hold.retained = false;
                    return Ok(unknown("dispatch is already armed; never replay"));
                }
                Err(error) => {
                    // A lost write acknowledgement may have installed a marker.
                    // Never advertise this as a safe pre-effect refusal.
                    hold.retained = true;
                    return Ok(unknown(&format!("dispatch arm is uncertain: {error}")));
                }
            }
        };
        let armed = winner.armed().clone();
        let deadline = std::time::Instant::now() + DEADLINE;
        let mut acquired = self.acquire_interest(None, &record.destination.workspace);
        let (token, service) = loop {
            match acquired {
                WireWorkspacePoll::Ready { .. } => {
                    let slots = self.workspaces.lock_or_recover();
                    if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
                        return Ok(unknown("daemon stopped before original startup"));
                    }
                    let Some(slot) = slots.get(&record.destination.workspace) else {
                        return Ok(unknown("armed workspace disappeared"));
                    };
                    break (slot.token.clone(), slot.handle.identity());
                }
                WireWorkspacePoll::Pending { ticket } if std::time::Instant::now() < deadline => {
                    if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
                        return Ok(unknown("daemon stopped during original acquisition"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    let Ok(_admission) = self.workspace_operation() else {
                        return Ok(unknown(
                            "original workspace publication was fenced; never replay",
                        ));
                    };
                    acquired = self.poll_admitted(None, ticket);
                }
                WireWorkspacePoll::Pending { .. } => {
                    return Ok(unknown("original workspace acquisition timed out"));
                }
                WireWorkspacePoll::Failed { error, .. } => {
                    return Ok(unknown(&format!("armed acquisition refused: {error}")));
                }
            }
        };
        let acceptance = {
            let slots = self.workspaces.lock_or_recover();
            if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
                return Ok(unknown("daemon stopped before original startup"));
            }
            if !slots
                .get(&record.destination.workspace)
                .is_some_and(|slot| slot.token == token)
            {
                return Ok(unknown("original acquisition changed before admission"));
            }
            match self
                .owner
                .lock_or_recover()
                .start_reserved_prompt(&token, &service, winner)
            {
                Ok(acceptance) => acceptance,
                Err(error) => return Ok(unknown(&format!("armed startup refused: {error}"))),
            }
        };
        loop {
            if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
                return Ok(unknown(
                    "daemon stopped while the original native outcome was pending",
                ));
            }
            match acceptance.try_poll() {
                Ok(Some(Ok(accepted))) => {
                    if accepted.armed() != &armed
                        || accepted.lease().service != service
                        || accepted.lease().session != record.destination
                    {
                        return Ok(unknown("native acceptance does not match the original"));
                    }
                    // Only this private, service-issued positive proof can
                    // consume the original recording custody. A lost write
                    // acknowledgement remains Unknown, never a safe refusal.
                    let receipt = match accepted.record_native_ack() {
                        Ok(receipt) => receipt,
                        Err(error) => {
                            return Ok(unknown(&format!(
                                "native acknowledgement persistence is uncertain: {error}"
                            )));
                        }
                    };
                    hold.retained = false;
                    // Preserve the v1 vocabulary. Its historical identity is
                    // never a current runtime lease or replay grant.
                    return Ok(accepted_state(receipt));
                }
                Ok(Some(Err(error))) | Err(error) => {
                    return Ok(WireWorkspaceExecutionState::Unknown {
                        error: WireBackendError::from(&error),
                    });
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(2))
                }
                Ok(None) => {
                    return Ok(unknown(
                        "original native acceptance timed out; never replay",
                    ));
                }
            }
        }
    }
}

/// Durable acceptance wins, but an armed live worker still owns Pending. A
/// historical marker outranks local terminal refusals and every fresh admission
/// limit. No result here grants permission to restart or resend the original.
fn observed_execution(
    registry: &WorkspaceRegistryAdapter,
    record: &WorkspaceReservationRecord,
    retained: Option<&Execution>,
) -> Result<Option<WireWorkspaceExecutionState>, WireBackendError> {
    if let Some(receipt) = registry
        .workspace_native_ack(&record.original.client, &record.original.intent.operation)
        .map_err(|error| WireBackendError::from(&error))?
    {
        receipt
            .validate_against(record, &receipt.armed)
            .map_err(|error| WireBackendError::from(&error))?;
        return Ok(Some(accepted_state(receipt)));
    }
    if let Some(entry) = retained {
        if *entry.original != *record {
            return Err(WireBackendError::new(
                WireErrorCode::Conflict,
                "execution original differs",
            ));
        }
        if matches!(
            entry.state,
            WireWorkspaceExecutionState::Pending | WireWorkspaceExecutionState::Unknown { .. }
        ) {
            // Preserve the retained original's uncertainty and diagnostic; a
            // marker only needs to override a contradictory safe refusal.
            return Ok(Some(entry.state.clone()));
        }
    }
    if registry
        .workspace_dispatch_armed(&record.original.client, &record.original.intent.operation)
        .map_err(|error| WireBackendError::from(&error))?
        .is_some()
    {
        return Ok(Some(unknown(
            "a durable dispatch marker grants no restart or replay permission",
        )));
    }
    Ok(retained.map(|entry| entry.state.clone()))
}

fn accepted_state(
    receipt: octarium_api::workspace::provisioning::WorkspaceNativeAckReceipt,
) -> WireWorkspaceExecutionState {
    WireWorkspaceExecutionState::AcceptedInProcess {
        service: (&receipt.historical_lease().service).into(),
        generation: receipt.generation,
        opening_incarnation: receipt.opening_incarnation,
        request_id: receipt.request_id,
        dispatch_revision: receipt.armed.revision,
    }
}

fn execution_reply(
    record: &WorkspaceReservationRecord,
    execution: WireWorkspaceExecutionState,
) -> WireWorkspaceExecutionReply {
    WireWorkspaceExecutionReply {
        schema: WIRE_SCHEMA_VERSION,
        operation: record.original.intent.operation.as_str().to_owned(),
        record: Some(record.into()),
        execution,
    }
}
