//! Independent controller-lifetime recovery grants. Destruction queues cleanup
//! on a control lane, never on the bounded business command queue.
#[cfg(all(test, unix))]
mod tests;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use octarium_api::{
    BackendError, Command, CommandResult, ErrorCode, QueueRecoveryConsumer, WorkspaceKey,
    requests::RequestQueue,
};
use octarium_wire::{
    OPERATION_RECOVERY_ACQUIRE, OPERATION_RECOVERY_RELEASE, WIRE_SCHEMA_VERSION,
    WireRecoveryAcquireRequest, WireRecoveryGrant, WireRecoveryReleaseRequest,
    WireRecoveryReleased, WireWorkspaceKey,
};

use super::{QueuedCommand, RemoteClient, remote_failed, spawn_worker};

enum Registration {
    Pending,
    Ready(u64),
    Failed(BackendError),
    Withdrawn,
}

enum Operation {
    Acquire(Arc<Mutex<Registration>>),
    Release(u64),
}

pub(super) struct Recoveries {
    sender: mpsc::Sender<Operation>,
    workspace: WorkspaceKey,
}

impl Recoveries {
    pub(super) fn start(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
    ) -> Result<Self, super::RemoteError> {
        let (sender, receiver) = mpsc::channel();
        let wire_workspace = WireWorkspaceKey::from(&workspace);
        spawn_worker("octarium-client-recoveries", move || {
            for operation in receiver {
                match operation {
                    Operation::Acquire(registration) => {
                        if matches!(
                            *registration.lock().expect("recovery registration"),
                            Registration::Withdrawn
                        ) {
                            continue;
                        }
                        let result = client.call::<WireRecoveryGrant>(
                            OPERATION_RECOVERY_ACQUIRE,
                            serde_json::json!(WireRecoveryAcquireRequest {
                                schema: WIRE_SCHEMA_VERSION,
                                workspace: wire_workspace.clone(),
                            }),
                        );
                        let result = match result {
                            Ok(grant) if grant.grant != 0 && grant.workspace == wire_workspace => {
                                Ok(grant.grant)
                            }
                            Ok(_) => Err(BackendError::new(
                                ErrorCode::InvalidInput,
                                "recovery registration returned a mismatched grant",
                            )),
                            Err(error) => Err(remote_failed(error)),
                        };
                        if result.is_err() {
                            client.disconnect("recovery registration did not complete");
                        }
                        let withdrawn = {
                            let mut state = registration.lock().expect("recovery registration");
                            if matches!(*state, Registration::Withdrawn) {
                                result.ok()
                            } else {
                                *state = match result {
                                    Ok(grant) => Registration::Ready(grant),
                                    Err(error) => Registration::Failed(error),
                                };
                                None
                            }
                        };
                        if let Some(grant) = withdrawn {
                            // Drop during an in-flight acquire cannot leak custody
                            // or let a replacement overtake its withdrawal ACK.
                            release(&client, grant);
                        }
                    }
                    Operation::Release(grant) => release(&client, grant),
                }
            }
        })?;
        Ok(Self { sender, workspace })
    }

    pub(super) fn acquire(
        &self,
        workspace: &WorkspaceKey,
        commands: RequestQueue<QueuedCommand, CommandResult>,
        stop: Arc<AtomicBool>,
    ) -> Result<QueueRecoveryConsumer, BackendError> {
        if workspace != &self.workspace || stop.load(Ordering::Acquire) {
            return Err(BackendError::new(
                ErrorCode::Denied,
                "recovery workspace is not active",
            ));
        }
        let registration = Arc::new(Mutex::new(Registration::Pending));
        self.sender
            .send(Operation::Acquire(registration.clone()))
            .map_err(|_| closed())?;
        let released_registration = registration.clone();
        let sender = self.sender.clone();
        let workspace = workspace.clone();
        Ok(QueueRecoveryConsumer::new(
            move |command| {
                if stop.load(Ordering::Acquire) {
                    return Err(closed());
                }
                let key = match &command {
                    Command::ClaimQueueRecovery { key }
                    | Command::AcknowledgeQueueRecovery { key, .. } => key,
                    _ => {
                        return Err(BackendError::new(
                            ErrorCode::InvalidInput,
                            "not a queue recovery command",
                        ));
                    }
                };
                if key.lease.session.workspace != workspace {
                    return Err(BackendError::new(
                        ErrorCode::InvalidInput,
                        "queue recovery workspace mismatch",
                    ));
                }
                // Registration and release ACKs may take network time, but
                // controller admission never waits. Existing bounded retries
                // retry the same consumer after this placeholder becomes ready.
                let grant = match &*registration.lock().expect("recovery registration") {
                    Registration::Pending => {
                        return Err(BackendError::new(
                            ErrorCode::Busy,
                            "recovery registration is pending",
                        ));
                    }
                    Registration::Ready(grant) => *grant,
                    Registration::Failed(error) => return Err(error.clone()),
                    Registration::Withdrawn => return Err(closed()),
                };
                commands.submit(QueuedCommand {
                    command,
                    permission_grant: None,
                    recovery_grant: Some(grant),
                })
            },
            move || {
                let mut state = released_registration.lock().expect("recovery registration");
                if let Registration::Ready(grant) =
                    std::mem::replace(&mut *state, Registration::Withdrawn)
                {
                    let _ = sender.send(Operation::Release(grant));
                }
            },
        ))
    }
}

fn release(client: &RemoteClient, grant: u64) {
    let result = client.call::<WireRecoveryReleased>(
        OPERATION_RECOVERY_RELEASE,
        serde_json::json!(WireRecoveryReleaseRequest {
            schema: WIRE_SCHEMA_VERSION,
            grant
        }),
    );
    if !matches!(result, Ok(reply) if reply.grant == grant) {
        client.disconnect("recovery withdrawal could not be acknowledged");
    }
}
fn closed() -> BackendError {
    BackendError::new(ErrorCode::Closed, "the recovery control lane is closed")
}
