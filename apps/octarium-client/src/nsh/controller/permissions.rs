//! Client response custody and original decision observers. No approval policy or
//! execution authority lives here; Backend validates the exact grant and lease.
use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, PermissionConsumerRequest, RequestHandle,
    RequestPoll, ServiceId, SessionKey, WorkspaceKey, identity::RuntimeLease,
    snapshots::SessionSnapshot,
};
use octarium_domain::session::permission::{
    PermissionConsumerGuard, PermissionDecision, PermissionRequest,
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct PermissionTarget {
    pub(crate) service: ServiceId,
    pub(crate) session: SessionKey,
    pub(crate) generation: u64,
    pub(crate) incarnation: Option<u64>,
    pub(crate) request: String,
}

impl PermissionTarget {
    // Opening incarnation fences a new UI action, but does not create a new
    // permission identity within the same runtime lease. Reopening a panel
    // must not make an uncertain original decision eligible for resubmission.
    fn same_request(&self, other: &Self) -> bool {
        self.service == other.service
            && self.session == other.session
            && self.generation == other.generation
            && self.request == other.request
    }

    fn from_snapshot(
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        request: &str,
    ) -> Option<Self> {
        let generation = snapshot.generation.filter(|generation| *generation != 0)?;
        Some(Self {
            service: service.clone(),
            session: snapshot.key.clone(),
            generation,
            incarnation: snapshot.opening.as_ref().map(|opening| opening.incarnation),
            request: request.to_owned(),
        })
    }
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PermissionView {
    pub(crate) target: PermissionTarget,
    pub(crate) request: PermissionRequest,
    pub(crate) enabled: bool,
    pub(crate) status: String,
}
pub(crate) struct DecisionIntent {
    pub(crate) submission: u64,
    pub(crate) target: PermissionTarget,
    pub(crate) request: PermissionRequest,
    pub(crate) decision: PermissionDecision,
}
struct Registration {
    service: ServiceId,
    workspace: WorkspaceKey,
    pending: Option<PermissionConsumerRequest>,
    guard: Option<PermissionConsumerGuard>,
    status: String,
}
struct Decision {
    target: PermissionTarget,
    handle: Option<RequestHandle<CommandResult>>,
    status: String,
    blocked: bool,
    unreadable: bool,
}

#[derive(Default)]
pub(crate) struct Permissions {
    registration: Option<Registration>,
    decisions: Vec<Decision>,
}

impl Permissions {
    /// One guard for the responding workspace controller, not a tab or snapshot.
    pub(crate) fn attach(&mut self, backend: &BackendHandle, workspace: &WorkspaceKey) {
        self.withdraw();
        let (pending, status) = match backend.request_permission_consumer(workspace, None) {
            Ok(pending) => (
                Some(pending),
                "Registering permission response capability…".into(),
            ),
            Err(error) => (None, format!("Permission responses unavailable: {error}")),
        };
        self.registration = Some(Registration {
            service: backend.identity(),
            workspace: workspace.clone(),
            pending,
            guard: None,
            status,
        });
    }

    /// Pending and ready custody both withdraw before a connection is replaced.
    /// Admitted original observers remain retained and are never replayed.
    pub(crate) fn withdraw(&mut self) {
        self.registration = None;
    }

    fn ready(&self, service: &ServiceId, workspace: &WorkspaceKey) -> bool {
        self.registration.as_ref().is_some_and(|registration| {
            registration.service == *service
                && registration.workspace == *workspace
                && registration.guard.is_some()
        })
    }

    pub(crate) fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(registration) = &mut self.registration
            && let Some(pending) = &mut registration.pending
        {
            match pending.try_take() {
                Ok(None) => {}
                Err(error) if error.code == ErrorCode::Busy => {}
                Ok(Some(guard)) => {
                    registration.pending = None;
                    registration.guard = Some(guard);
                    registration.status =
                        "Choose a response explicitly. No approval is selected by default.".into();
                    changed = true;
                }
                Err(error) => {
                    registration.pending = None;
                    registration.status = format!(
                        "Permission responses unavailable: {error}. Select the workspace again to retry registration."
                    );
                    changed = true;
                }
            }
        }
        for decision in &mut self.decisions {
            let Some(handle) = &decision.handle else {
                continue;
            };
            let result = match handle.try_poll() {
                Ok(RequestPoll::Pending) => continue,
                Err(error) if error.code == ErrorCode::Busy => continue,
                Err(error) => {
                    if !decision.unreadable {
                        decision.status = format!(
                            "Cannot read the original response receipt: {error}. Outcome is unknown; the decision will not be resubmitted."
                        );
                        decision.unreadable = true;
                        changed = true;
                    }
                    continue;
                }
                Ok(RequestPoll::Ready(result)) => result,
            };
            let correlated =
                handle.id().service == decision.target.service && handle.id().sequence != 0;
            decision.handle = None;
            match result {
                Ok(CommandResult::Applied { .. }) if correlated => {
                    decision.status =
                        "Response accepted. Waiting for authoritative request removal.".into();
                }
                Err(error)
                    if correlated
                        && !matches!(error.code, ErrorCode::UnknownOutcome | ErrorCode::Busy) =>
                {
                    decision.status = format!(
                        "Response refused: {error}. Review the current request before choosing again."
                    );
                    decision.blocked = false;
                }
                _ => {
                    decision.status = "Response outcome is unknown. It will not be submitted again; wait for authoritative request removal.".into();
                }
            }
            changed = true;
        }
        changed
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.decisions
            .iter()
            .all(|decision| decision.handle.is_none())
    }

    pub(crate) fn decide(
        &mut self,
        backend: &BackendHandle,
        snapshot: &SessionSnapshot,
        intent: DecisionIntent,
    ) -> Result<(), String> {
        let target = &intent.target;
        if backend.identity() != target.service
            || !self.ready(&target.service, &target.session.workspace)
            || PermissionTarget::from_snapshot(&target.service, snapshot, &target.request).as_ref()
                != Some(target)
            || snapshot.transition_prepared
            || !snapshot.permissions.iter().any(|request| {
                request == &intent.request
                    && request.id == target.request
                    && request.accepts(&intent.decision)
            })
        {
            return Err("Permission request or responding connection changed. Review the latest request before responding.".into());
        }
        if self
            .decisions
            .iter()
            .any(|decision| decision.target.same_request(target) && decision.blocked)
        {
            return Err("This permission decision already has an original receipt. It will not be resubmitted.".into());
        }
        // Publication is the only submission. Queue refusal is not an admitted decision.
        let handle = backend
            .command(Command::DecidePermission {
                lease: RuntimeLease {
                    service: target.service.clone(),
                    session: target.session.clone(),
                    generation: target.generation,
                },
                request: target.request.clone(),
                decision: intent.decision,
            })
            .map_err(|error| error.to_string())?;
        let correlated = handle.id().service == target.service && handle.id().sequence != 0;
        self.decisions
            .retain(|decision| !decision.target.same_request(target));
        self.decisions.push(Decision {
            target: intent.target,
            handle: Some(handle),
            status: if correlated {
                "Submitting response · waiting for the original receipt…".into()
            } else {
                "Response observer identity is invalid. Retaining it without resubmission.".into()
            },
            blocked: true,
            unreadable: false,
        });
        Ok(())
    }

    pub(crate) fn view(
        &self,
        snapshot: &SessionSnapshot,
        service: Option<&ServiceId>,
    ) -> Vec<PermissionView> {
        let Some(service) = service else {
            return Vec::new();
        };
        snapshot
            .permissions
            .iter()
            .filter_map(|request| {
                let target = PermissionTarget::from_snapshot(service, snapshot, &request.id)?;
                let decision = self
                    .decisions
                    .iter()
                    .find(|decision| decision.target.same_request(&target));
                let ready = self.ready(service, &snapshot.key.workspace);
                let status = if snapshot.transition_prepared {
                    "Session transition is pending; responses are disabled.".into()
                } else if let Some(decision) = decision {
                    decision.status.clone()
                } else {
                    self.registration
                        .as_ref()
                        .map(|registration| registration.status.clone())
                        .unwrap_or_else(|| "No responding connection is registered.".into())
                };
                Some(PermissionView {
                    target,
                    request: request.clone(),
                    enabled: ready
                        && !snapshot.transition_prepared
                        && decision.is_none_or(|decision| !decision.blocked),
                    status,
                })
            })
            .collect()
    }

    /// Bound terminal UI bookkeeping to authoritative observations. Pending
    /// original handles outlive request removal/navigation until they settle.
    pub(crate) fn reconcile(&mut self, service: &ServiceId, snapshot: &SessionSnapshot) {
        self.decisions.retain(|decision| {
            // Navigation or losing observation is not authoritative removal.
            // Uncertain/accepted decisions must still block on a later visit.
            decision.handle.is_some()
                || decision.target.service != *service
                || decision.target.session != snapshot.key
                || (PermissionTarget::from_snapshot(service, snapshot, &decision.target.request)
                    .is_some_and(|target| target.same_request(&decision.target))
                    && snapshot
                        .permissions
                        .iter()
                        .any(|request| request.id == decision.target.request))
        });
    }
}
