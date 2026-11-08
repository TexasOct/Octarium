//! Original command handles survive observation resynchronization.
use std::collections::{HashMap, VecDeque};

use octarium_api::{
    BackendError, Command, CommandResult, ErrorCode, RequestHandle, RequestId, RequestPoll,
    ServiceId, SessionKey, Wake, WorkspaceKey,
    identity::{PreparationToken, RuntimeLease},
};

const MAX_RETAINED_COMMANDS: usize = 256;

#[derive(Clone, Debug)]
pub(in crate::controller) enum CommandOwner {
    Open(SessionKey),
    Create(WorkspaceKey),
    Prompt(SessionKey),
    Rename(SessionKey),
    Title(SessionKey),
    EnsureRuntime(SessionKey),
    DiscoverCommands(SessionKey),
    Settings(SessionKey),
    ClearQueue(RuntimeLease),
    StopWork(RuntimeLease),
    RecoveryClaim(octarium_api::commands::QueueRecoveryKey),
    RecoveryAck(octarium_api::commands::QueueRecoveryKey, RequestId),
    QueueItem {
        lease: RuntimeLease,
        item: octarium_api::identity::QueueItemId,
        action: octarium_api::commands::QueueItemAction,
    },
    Release(RuntimeLease),
    PrepareClose(SessionKey),
    PrepareCloseAt {
        session: SessionKey,
        lease: Option<RuntimeLease>,
    },
    CancelClose(CloseOwner),
    CommitClose(CloseOwner),
    Extension(RuntimeLease),
    Permission(RuntimeLease),
    Inspection {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    },
    Steering {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    },
    CancelInspection(RuntimeLease),
    ObservationRefresh(RuntimeLease),
    Archive(SessionKey),
    Restore(SessionKey),
}

#[derive(Clone, Debug)]
pub(in crate::controller) struct CloseOwner {
    pub token: PreparationToken,
    pub session: SessionKey,
    pub lease: Option<RuntimeLease>,
}

pub(in crate::controller) struct CommandOutcome {
    pub request: RequestId,
    pub owner: CommandOwner,
    /// False for invalid identity, an unreadable handle or an invalid result.
    /// Such a failure does not prove the original operation had no effects.
    pub correlated: bool,
    pub result: Result<CommandResult, BackendError>,
}

struct Pending {
    owner: CommandOwner,
    handle: RequestHandle<CommandResult>,
    notified: bool,
}

#[cfg(test)]
impl super::TypedSessionClient {
    /// Observe the exact admitted preparation without issuing another request.
    pub(in crate::controller) fn original_prepare_close_handle(
        &self,
        session: &crate::domain::SessionId,
    ) -> RequestHandle<CommandResult> {
        let mut pending = self.commands.pending.iter().filter(|pending| {
            matches!(&pending.owner, CommandOwner::PrepareCloseAt { session: key, .. } if &key.session == session)
        });
        let original = pending.next().expect("original admitted close preparation");
        assert!(pending.next().is_none(), "one original close preparation");
        original.handle.clone()
    }

    pub(in crate::controller) fn hold_request_poll(&mut self, request: RequestId, held: bool) {
        if held {
            assert!(
                self.commands
                    .pending
                    .iter()
                    .any(|pending| pending.handle.id() == &request)
            );
            self.commands.held_polls.insert(request);
        } else {
            self.commands.held_polls.remove(&request);
        }
    }
    /// Select the exact newest admitted observer before any polling can rotate
    /// the pending queue. Used only by multi-observer admission fixtures.
    pub(in crate::controller) fn latest_prompt_handle(
        &self,
        session: &crate::domain::SessionId,
    ) -> RequestHandle<CommandResult> {
        self.commands.pending.iter().rev().find(|pending| {
            matches!(&pending.owner, CommandOwner::Prompt(key) if &key.session == session)
        }).expect("newly admitted prompt observer").handle.clone()
    }

    /// Private fixture access to the original immutable receipt, without resubmission.
    pub(in crate::controller) fn original_prompt_handle(
        &self,
        session: &crate::domain::SessionId,
    ) -> RequestHandle<CommandResult> {
        let mut pending = self.commands.pending.iter().filter(|pending| {
            matches!(&pending.owner, CommandOwner::Prompt(key) if &key.session == session)
        });
        let original = pending.next().expect("original admitted prompt");
        assert!(pending.next().is_none(), "one retained prompt per session");
        original.handle.clone()
    }
}

#[derive(Default)]
pub(super) struct CommandRequests {
    #[cfg(test)]
    held_polls: std::collections::HashSet<RequestId>,
    pending: VecDeque<Pending>,
    outcomes: VecDeque<CommandOutcome>,
    preparations: HashMap<u64, CloseOwner>,
}

impl CommandRequests {
    pub(super) fn admit(
        &mut self,
        submit: impl FnOnce(Command) -> Result<RequestHandle<CommandResult>, BackendError>,
        service: &ServiceId,
        workspace: &WorkspaceKey,
        command: Command,
        wake: Option<&Wake>,
    ) -> Result<RequestId, BackendError> {
        let owner = CommandOwner::capture(service, workspace, &self.preparations, &command)?;
        if self.pending.len() + self.outcomes.len() >= MAX_RETAINED_COMMANDS {
            return Err(BackendError::new(
                ErrorCode::Backpressure,
                "client command receipts are full",
            ));
        }
        if matches!(
            owner,
            CommandOwner::PrepareClose(_) | CommandOwner::PrepareCloseAt { .. }
        ) && self.preparations.len()
            + self
                .pending
                .iter()
                .filter(|pending| {
                    matches!(
                        pending.owner,
                        CommandOwner::PrepareClose(_) | CommandOwner::PrepareCloseAt { .. }
                    )
                })
                .count()
            >= MAX_RETAINED_COMMANDS
        {
            return Err(BackendError::new(
                ErrorCode::Backpressure,
                "client close preparations are full",
            ));
        }
        let handle = submit(command)?;
        // Retain even an invalid admitted handle: admission may already have had
        // effects. The terminal poll reports its identity failure without replay.
        let request = handle.id().clone();
        self.pending.push_back(Pending {
            owner,
            handle,
            notified: wake.is_none(),
        });
        if let Some(wake) = wake {
            let pending = self.pending.back_mut().expect("original handle retained");
            pending.notified = pending.handle.notify_when_complete(wake.clone()).is_ok();
        }
        Ok(request)
    }

    /// Rotate pending handles so one slow opening cannot starve a later result.
    /// Pending and Busy retain the handle and schedule no additional UI frame.
    pub(super) fn poll(&mut self, service: &ServiceId, quota: usize, wake: Option<&Wake>) -> bool {
        let mut changed = false;
        for _ in 0..quota.min(self.pending.len()) {
            let mut pending = self.pending.pop_front().expect("bounded by queue length");
            #[cfg(test)]
            if self.held_polls.contains(pending.handle.id()) {
                self.pending.push_back(pending);
                continue;
            }
            if !pending.notified
                && let Some(wake) = wake
            {
                pending.notified = pending.handle.notify_when_complete(wake.clone()).is_ok();
            }
            let (result, correlated) = match validate_request(service, pending.handle.id()) {
                Err(error) => (Err(error), false),
                Ok(()) => match pending.handle.try_poll() {
                    Ok(RequestPoll::Pending) => {
                        self.pending.push_back(pending);
                        continue;
                    }
                    Err(error) if error.code == ErrorCode::Busy => {
                        self.pending.push_back(pending);
                        continue;
                    }
                    Err(error) => (Err(error), false),
                    Ok(RequestPoll::Ready(Err(error))) => (Err(error), true),
                    Ok(RequestPoll::Ready(Ok(result))) => {
                        match pending
                            .owner
                            .validate_result(service, pending.handle.id(), &result)
                        {
                            Ok(()) => (Ok(result), true),
                            Err(error) => (Err(error), false),
                        }
                    }
                },
            };
            if let Ok(result) = &result {
                match (&pending.owner, result) {
                    (
                        CommandOwner::PrepareClose(_) | CommandOwner::PrepareCloseAt { .. },
                        CommandResult::SessionClosePrepared {
                            token,
                            session,
                            lease,
                        },
                    ) => {
                        self.preparations.insert(
                            token.sequence,
                            CloseOwner {
                                token: token.clone(),
                                session: session.clone(),
                                lease: lease.clone(),
                            },
                        );
                    }
                    (CommandOwner::CancelClose(owner) | CommandOwner::CommitClose(owner), _) => {
                        self.preparations.remove(&owner.token.sequence);
                    }
                    _ => {}
                }
            }
            self.outcomes.push_back(CommandOutcome {
                request: pending.handle.id().clone(),
                owner: pending.owner,
                correlated,
                result,
            });
            changed = true;
        }
        changed
    }

    pub(super) fn take_outcome(&mut self) -> Option<CommandOutcome> {
        self.outcomes.pop_front()
    }
}

fn validate_request(service: &ServiceId, request: &RequestId) -> Result<(), BackendError> {
    service.validate_request(request)?;
    if request.sequence == 0 {
        return Err(BackendError::new(
            ErrorCode::InvalidInput,
            "zero command request sequence",
        ));
    }
    Ok(())
}

fn validate_token(service: &ServiceId, token: &PreparationToken) -> Result<(), BackendError> {
    service.validate_service(&token.service)?;
    if token.sequence == 0 {
        return Err(BackendError::new(
            ErrorCode::InvalidInput,
            "zero close preparation sequence",
        ));
    }
    Ok(())
}

fn validate_lease(service: &ServiceId, lease: &RuntimeLease) -> Result<(), BackendError> {
    service.validate_service(&lease.service)?;
    service.validate_workspace(&lease.session.workspace)?;
    if lease.generation == 0 {
        return Err(BackendError::new(
            ErrorCode::InvalidInput,
            "zero runtime generation",
        ));
    }
    Ok(())
}

impl CommandOwner {
    fn capture(
        service: &ServiceId,
        workspace: &WorkspaceKey,
        preparations: &HashMap<u64, CloseOwner>,
        command: &Command,
    ) -> Result<Self, BackendError> {
        let owner = match command {
            Command::OpenSession { session }
            | Command::OpenSessionAt { session, .. }
            | Command::OpenSessionInitialized { session, .. } => Self::Open(session.clone()),
            Command::CreateSession { workspace }
            | Command::CreateSessionInitialized { workspace, .. }
            | Command::CreateSessionWithProjectAgent { workspace, .. } => {
                Self::Create(workspace.clone())
            }
            Command::Prompt { session, .. } | Command::PromptWithImages { session, .. } => {
                Self::Prompt(session.clone())
            }
            Command::RenameSession { session, .. } => Self::Rename(session.clone()),
            Command::SetSessionTitle { session, .. } => Self::Title(session.clone()),
            Command::EnsureSessionRuntime { session } => Self::EnsureRuntime(session.clone()),
            Command::DiscoverSessionCommands { session } => Self::DiscoverCommands(session.clone()),
            Command::Settings { session, .. } => Self::Settings(session.clone()),
            Command::ClearQueue { lease } => Self::ClearQueue(lease.clone()),
            Command::StopWork { lease } => Self::StopWork(lease.clone()),
            Command::ClaimQueueRecovery { key } => {
                validate_request(service, &key.operation)?;
                Self::RecoveryClaim(key.clone())
            }
            Command::AcknowledgeQueueRecovery { key, claim } => {
                validate_request(service, &key.operation)?;
                validate_request(service, claim)?;
                Self::RecoveryAck(key.clone(), claim.clone())
            }
            Command::ChangeQueueItem {
                lease,
                item,
                action,
            } => Self::QueueItem {
                lease: lease.clone(),
                item: item.clone(),
                action: *action,
            },
            Command::ReleaseSession { lease } => Self::Release(lease.clone()),
            Command::PrepareSessionClose { session } => Self::PrepareClose(session.clone()),
            Command::PrepareSessionCloseAt {
                session,
                incarnation,
                lease,
            }
            | Command::PrepareSessionCloseAtBy {
                session,
                incarnation,
                lease,
                ..
            } => {
                if *incarnation == 0 {
                    return Err(BackendError::new(
                        ErrorCode::InvalidInput,
                        "zero opening incarnation",
                    ));
                }
                if let Some(lease) = lease {
                    validate_lease(service, lease)?;
                    if &lease.session != session {
                        return Err(BackendError::new(
                            ErrorCode::StaleGeneration,
                            "close lease targets another Session",
                        ));
                    }
                }
                Self::PrepareCloseAt {
                    session: session.clone(),
                    lease: lease.clone(),
                }
            }
            Command::CancelSessionClose { token } | Command::CommitSessionClose { token } => {
                validate_token(service, token)?;
                let preparation = preparations
                    .get(&token.sequence)
                    .filter(|owner| owner.token == *token)
                    .ok_or_else(|| {
                        BackendError::new(
                            ErrorCode::NotFound,
                            "close preparation is not owned by this client",
                        )
                    })?;
                if matches!(command, Command::CancelSessionClose { .. }) {
                    Self::CancelClose(preparation.clone())
                } else {
                    Self::CommitClose(preparation.clone())
                }
            }
            Command::RespondToExtension { lease, .. } => Self::Extension(lease.clone()),
            Command::DecidePermission { lease, .. } => Self::Permission(lease.clone()),
            Command::InspectSubagentObservation { lease, request } => Self::Inspection {
                lease: lease.clone(),
                request:
                    octarium_domain::session::subagents::SubagentInspectionRequest::Observation(
                        request.clone(),
                    ),
            },
            Command::SteerSubagentObservation { lease, request } => Self::Steering {
                lease: lease.clone(),
                request: request.clone(),
            },
            Command::CancelSubagentInspection { lease, .. } => {
                Self::CancelInspection(lease.clone())
            }
            Command::RefreshSubagentObservation { lease } => {
                Self::ObservationRefresh(lease.clone())
            }
            Command::ArchiveSession { session, .. } => Self::Archive(session.clone()),
            Command::RestoreSession { session } => Self::Restore(session.clone()),
            _ => {
                return Err(BackendError::new(
                    ErrorCode::Unsupported,
                    "command is outside session client authority",
                ));
            }
        };
        let target = match &owner {
            Self::Open(key)
            | Self::Prompt(key)
            | Self::Rename(key)
            | Self::Title(key)
            | Self::EnsureRuntime(key)
            | Self::DiscoverCommands(key)
            | Self::Settings(key)
            | Self::PrepareClose(key)
            | Self::PrepareCloseAt { session: key, .. }
            | Self::Archive(key)
            | Self::Restore(key) => &key.workspace,
            Self::Create(key) => key,
            Self::RecoveryClaim(key) | Self::RecoveryAck(key, _) => {
                validate_lease(service, &key.lease)?;
                &key.lease.session.workspace
            }
            Self::ClearQueue(lease)
            | Self::StopWork(lease)
            | Self::Release(lease)
            | Self::Extension(lease)
            | Self::Permission(lease)
            | Self::ObservationRefresh(lease)
            | Self::CancelInspection(lease) => {
                validate_lease(service, lease)?;
                &lease.session.workspace
            }
            Self::Inspection { lease, .. }
            | Self::Steering { lease, .. }
            | Self::QueueItem { lease, .. } => {
                validate_lease(service, lease)?;
                &lease.session.workspace
            }
            Self::CancelClose(owner) | Self::CommitClose(owner) => {
                validate_token(service, &owner.token)?;
                &owner.session.workspace
            }
        };
        service.validate_workspace(target)?;
        if target != workspace {
            return Err(BackendError::new(
                ErrorCode::Denied,
                "command belongs to another workspace scope",
            ));
        }
        Ok(owner)
    }

    fn validate_result(
        &self,
        service: &ServiceId,
        request: &RequestId,
        result: &CommandResult,
    ) -> Result<(), BackendError> {
        match (self, result) {
            (
                Self::RecoveryClaim(expected),
                CommandResult::QueueRecoveryClaimed {
                    request: actual,
                    key,
                    claim,
                    ..
                },
            ) if request == actual && expected == key => {
                validate_request(service, claim)?;
            }
            (
                Self::RecoveryAck(expected, expected_claim),
                CommandResult::QueueRecoveryAcknowledged {
                    request: actual,
                    key,
                    claim,
                },
            ) if request == actual && expected == key && expected_claim == claim => {}
            (
                Self::StopWork(expected),
                CommandResult::StopAfterQueueReconciliation {
                    request: actual,
                    operation,
                    lease,
                    observed,
                    ..
                },
            ) if request == actual => {
                expected.validate_current(lease)?;
                expected.validate_current(&observed.lease)?;
                validate_request(service, operation)?;
                validate_request(service, &observed.operation)?;
            }
            (
                Self::QueueItem {
                    lease,
                    item,
                    action,
                },
                CommandResult::QueueItemChanged(receipt),
            ) if request == &receipt.request
                && item == &receipt.item
                && action == &receipt.action =>
            {
                lease.validate_current(&receipt.lease)?;
                validate_request(service, &receipt.operation)?;
                // The observer is client-local; operation keeps the backend's
                // stable recovery identity across the IPC boundary.
            }
            (
                Self::Steering {
                    lease: expected,
                    request: original,
                },
                CommandResult::ChildSteeringDispatched { lease, request },
            ) if original == request => {
                expected.validate_current(lease)?;
            }
            (
                Self::Inspection {
                    lease: expected,
                    request:
                        octarium_domain::session::subagents::SubagentInspectionRequest::Observation(
                            original,
                        ),
                },
                CommandResult::ObservationInspectionDispatched { lease, request },
            ) if original == request => {
                expected.validate_current(lease)?;
            }
            (Self::Open(expected), CommandResult::SessionOpened(actual)) if expected == actual => {}
            (Self::Create(expected), CommandResult::SessionCreated(actual))
                if expected == &actual.workspace => {}
            (
                Self::DiscoverCommands(expected),
                CommandResult::SessionCommandsDiscovered { lease, .. },
            )
            | (Self::EnsureRuntime(expected), CommandResult::RuntimeAttached { lease })
                if expected == &lease.session =>
            {
                validate_lease(service, lease)?;
            }
            (Self::Prompt(expected), CommandResult::Delivered(receipt))
                if expected == &receipt.lease.session && request == &receipt.request =>
            {
                validate_lease(service, &receipt.lease)?;
            }
            (Self::ClearQueue(expected), CommandResult::QueueControlled(receipt))
                if receipt.kind == octarium_api::QueueControlKind::ClearQueue
                    && request == &receipt.request =>
            {
                expected.validate_current(&receipt.lease)?;
                validate_request(service, &receipt.operation)?;
            }
            (Self::StopWork(expected), CommandResult::QueueControlled(receipt))
                if receipt.kind == octarium_api::QueueControlKind::StopWork
                    && request == &receipt.request =>
            {
                expected.validate_current(&receipt.lease)?;
                validate_request(service, &receipt.operation)?;
            }
            (Self::Release(expected), CommandResult::Released { lease }) => {
                expected.validate_current(lease)?;
            }
            (Self::CommitClose(owner), CommandResult::Released { lease }) => {
                owner
                    .lease
                    .as_ref()
                    .ok_or_else(|| {
                        BackendError::new(
                            ErrorCode::StaleGeneration,
                            "dormant close returned a runtime release",
                        )
                    })?
                    .validate_current(lease)?;
            }
            (Self::CommitClose(owner), CommandResult::Applied { .. }) if owner.lease.is_none() => {}
            (
                Self::PrepareClose(expected)
                | Self::PrepareCloseAt {
                    session: expected, ..
                },
                CommandResult::SessionClosePrepared {
                    token,
                    session,
                    lease,
                },
            ) if expected == session => {
                validate_token(service, token)?;
                if let Self::PrepareCloseAt {
                    lease: expected, ..
                } = self
                    && expected != lease
                {
                    return Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "close preparation changed its observed lease",
                    ));
                }
                if let Some(lease) = lease {
                    validate_lease(service, lease)?;
                    if &lease.session != expected {
                        return Err(BackendError::new(
                            ErrorCode::StaleGeneration,
                            "close preparation belongs to another session",
                        ));
                    }
                }
            }
            (
                Self::Rename(_)
                | Self::Title(_)
                | Self::Settings(_)
                | Self::CancelClose(_)
                | Self::Extension(_)
                | Self::Permission(_)
                | Self::CancelInspection(_)
                | Self::ObservationRefresh(_)
                | Self::Archive(_)
                | Self::Restore(_),
                CommandResult::Applied { .. },
            ) => {}
            _ => {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "command result disagrees with its original request",
                ));
            }
        }
        Ok(())
    }
}
