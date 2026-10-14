//! Backend-owned discovery and hidden inspection transport. Replies remain snapshots.
use super::{CommandCompletion, LocalBackendWorker};
use crate::{
    domain::SessionId,
    pi::protocol::{
        RpcResponse,
        subagents::{has_inspection_command, inspection_command},
    },
    sessions::{resource::ClosePhase, service::RuntimeAdapter},
};
use minipi_api::{
    BackendError, CommandResult, ErrorCode,
    identity::RuntimeLease,
    requests::{RequestPhase, RetainedOutcome},
};
use minipi_domain::session::subagents::observation::{
    ObservationNode, ObservationNodeKind, ObservationSteerRequest, ObservationTarget,
};
use minipi_domain::session::subagents::{
    SubagentInspectionRequest, SubagentNode, SubagentNodeKind,
};
use std::time::{Duration, Instant};

pub(super) struct PendingInspection {
    lease: RuntimeLease,
    request: HiddenSubagentRequest,
    receipt: String,
    deadline: Instant,
    completion: CommandCompletion,
}

enum HiddenSubagentRequest {
    Inspection(SubagentInspectionRequest),
    Steering(ObservationSteerRequest),
}
impl HiddenSubagentRequest {
    fn request_id(&self) -> &str {
        match self {
            Self::Inspection(request) => request.request_id(),
            Self::Steering(request) => &request.request_id,
        }
    }
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn cancel_inspection_discovery(
        &mut self,
        lease: RuntimeLease,
        request_id: &str,
    ) -> Result<CommandResult, BackendError> {
        self.inner
            .identity
            .service
            .validate_service(&lease.service)?;
        self.validate_session(&lease.session)?;
        let key = (lease.session.session.clone(), request_id.to_owned());
        if let Some(pending) = self.state.inspections.get(&key) {
            lease.validate_current(&pending.lease)?;
            if matches!(pending.request, HiddenSubagentRequest::Steering(_)) {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "view withdrawal cannot cancel child steering",
                ));
            }
            if pending.request.request_id() != request_id {
                return Err(BackendError::new(
                    ErrorCode::StaleRevision,
                    "inspection request changed",
                ));
            }
            let pending = self
                .state
                .inspections
                .remove(&key)
                .expect("captured discovery");
            self.state
                .runtime
                .forget_inspection_discovery(&lease.session.session, &pending.receipt);
            self.finish_inspection(
                pending.completion,
                Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "inspection presentation withdrew discovery",
                )),
            );
        } else if self.state.inspections.iter().any(|((id, _), pending)| {
            id == &lease.session.session
                && matches!(pending.request, HiddenSubagentRequest::Inspection(_))
        }) {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "inspection request changed",
            ));
        }
        Ok(CommandResult::Applied { revision: 0 })
    }

    fn validate_inspection(
        &self,
        lease: &RuntimeLease,
        request: &HiddenSubagentRequest,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        inspection_transport(request)
            .map_err(|error| BackendError::new(ErrorCode::InvalidInput, error))?;
        let resource = self
            .state
            .sessions
            .get(&lease.session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "inspection session absent"))?;
        if self.opening_workspace_prepared(&lease.session.workspace)
            || self
                .state
                .session_closes
                .values()
                .any(|p| p.session == lease.session)
            || !matches!(resource.close_phase(), ClosePhase::Open)
            || resource.workspace_switch_prepared()
        {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "inspection owner is prepared",
            ));
        }
        if let HiddenSubagentRequest::Steering(request) = request {
            fn find<'a>(
                nodes: &'a [ObservationNode],
                target: &ObservationTarget,
            ) -> Option<&'a ObservationNode> {
                nodes.iter().find_map(|node| {
                    if node.identity == target.identity {
                        Some(node)
                    } else {
                        find(&node.children, target)
                    }
                })
            }
            let observed = &resource.conversation().subagent_observation;
            let available = observed.connected && request.target.identity.owner_session_uuid == lease.session.session.0
                && observed.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.owner_session_uuid == lease.session.session.0 && snapshot.epoch == request.target.epoch
                        && (request.receipt_only || find(&snapshot.roots, &request.target).is_some_and(|node| {
                            node.kind == ObservationNodeKind::Agent
                                && node.controls.as_ref().is_some_and(|controls| controls.steer)
                                && matches!(node.state, minipi_domain::session::subagents::SubagentState::Running | minipi_domain::session::subagents::SubagentState::Queued)
                                && node.freshness == Some(minipi_domain::session::subagents::observation::ObservationFreshness::Live)
                        }))
                });
            return if available {
                Ok(())
            } else {
                Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "exact child steering target is unavailable",
                ))
            };
        }
        let HiddenSubagentRequest::Inspection(request) = request else {
            unreachable!()
        };
        if let SubagentInspectionRequest::Observation(request) = request {
            fn contains(nodes: &[ObservationNode], target: &ObservationTarget) -> bool {
                nodes.iter().any(|node| {
                    node.identity == target.identity || contains(&node.children, target)
                })
            }
            let observed = &resource.conversation().subagent_observation;
            if observed.connected
                && request.target.identity.owner_session_uuid == lease.session.session.0
                && observed.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.owner_session_uuid == lease.session.session.0
                        && snapshot.epoch == request.target.epoch
                        && contains(&snapshot.roots, &request.target)
                })
            {
                return Ok(());
            }
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "inspection target is unavailable",
            ));
        }
        let SubagentInspectionRequest::Legacy(request) = request else {
            unreachable!()
        };
        fn find<'a>(nodes: &'a [SubagentNode], id: &str) -> Option<&'a SubagentNode> {
            nodes.iter().find_map(|node| {
                if node.id == id {
                    Some(node)
                } else {
                    find(&node.children, id)
                }
            })
        }
        let run = resource
            .conversation()
            .subagents
            .as_ref()
            .and_then(|s| s.runs.iter().find(|r| r.id == request.async_id));
        let target = run.and_then(|run| {
            request
                .child_id
                .as_ref()
                .map_or(Some(run), |id| find(&run.children, id))
        });
        if target.is_none_or(|node| node.kind == SubagentNodeKind::HostStep) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "inspection target is unavailable",
            ));
        }
        Ok(())
    }

    fn finish_inspection(
        &mut self,
        completion: CommandCompletion,
        result: Result<CommandResult, BackendError>,
    ) {
        if matches!(completion.complete(result.clone()), Ok(true)) {
            self.state.retain(
                completion.id().clone(),
                RetainedOutcome::Command(result.map(Box::new)),
            );
        }
    }

    pub(super) fn admit_inspection(
        &mut self,
        lease: RuntimeLease,
        request: SubagentInspectionRequest,
        completion: CommandCompletion,
    ) {
        self.admit_hidden_subagent(
            lease,
            HiddenSubagentRequest::Inspection(request),
            completion,
        );
    }

    pub(super) fn admit_child_steering(
        &mut self,
        lease: RuntimeLease,
        request: ObservationSteerRequest,
        completion: CommandCompletion,
    ) {
        self.admit_hidden_subagent(lease, HiddenSubagentRequest::Steering(request), completion);
    }

    fn admit_hidden_subagent(
        &mut self,
        lease: RuntimeLease,
        request: HiddenSubagentRequest,
        completion: CommandCompletion,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let result = self.validate_inspection(&lease, &request).and_then(|()| {
            if self.state.inspections.len() >= 256 {
                return Err(BackendError::new(
                    ErrorCode::Backpressure,
                    "inspection discoveries are full",
                ));
            }
            if self.state.inspections.contains_key(&(
                lease.session.session.clone(),
                request.request_id().to_owned(),
            )) || self
                .state
                .inspections
                .keys()
                .filter(|(id, _)| id == &lease.session.session)
                .count()
                >= 4
            {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "subagent request is duplicated or session discovery capacity is full",
                ));
            }
            self.state.runtime.send_inspection_command(
                &lease,
                serde_json::json!({"type":"get_commands"}),
                deadline,
            )
        });
        match result {
            Ok(receipt) => {
                self.state.inspections.insert(
                    (
                        lease.session.session.clone(),
                        request.request_id().to_owned(),
                    ),
                    PendingInspection {
                        lease,
                        request,
                        receipt,
                        deadline,
                        completion,
                    },
                );
            }
            Err(error) => self.finish_inspection(completion, Err(error)),
        }
    }

    pub(super) fn complete_inspection_discovery(
        &mut self,
        id: &SessionId,
        generation: u64,
        receipt: &str,
        response: &RpcResponse,
    ) {
        let Some(key) = self.state.inspections.iter().find_map(|(key, pending)| {
            (&key.0 == id && pending.receipt == receipt && pending.lease.generation == generation)
                .then(|| key.clone())
        }) else {
            return;
        };
        let pending = self
            .state
            .inspections
            .remove(&key)
            .expect("matched discovery");
        let result = self
            .validate_inspection(&pending.lease, &pending.request)
            .and_then(|()| {
                if !response.success
                    || response.command.as_deref() != Some("get_commands")
                    || !inspection_capability(
                        &pending.request,
                        response.data.as_ref().unwrap_or(&serde_json::Value::Null),
                    )
                    .unwrap_or(false)
                {
                    return Err(BackendError::new(
                        ErrorCode::Unsupported,
                        "inspection extension command unavailable",
                    ));
                }
                let command = inspection_transport(&pending.request)
                    .map_err(|error| BackendError::new(ErrorCode::InvalidInput, error))?;
                self.state.runtime.send_inspection_command(
                    &pending.lease,
                    command,
                    pending.deadline,
                )?;
                Ok(match pending.request {
                    HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Legacy(
                        request,
                    )) => CommandResult::InspectionDispatched {
                        lease: pending.lease,
                        request,
                    },
                    HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Observation(
                        request,
                    )) => CommandResult::ObservationInspectionDispatched {
                        lease: pending.lease,
                        request,
                    },
                    HiddenSubagentRequest::Steering(request) => {
                        CommandResult::ChildSteeringDispatched {
                            lease: pending.lease,
                            request,
                        }
                    }
                })
            });
        self.finish_inspection(pending.completion, result);
    }

    pub(super) fn expire_inspections(&mut self, now: Instant) {
        let expired: Vec<_> = self
            .state
            .inspections
            .iter()
            .filter_map(|(id, pending)| {
                (now >= pending.deadline
                    || self
                        .validate_inspection(&pending.lease, &pending.request)
                        .is_err())
                .then_some(id.clone())
            })
            .collect();
        for id in expired {
            let pending = self
                .state
                .inspections
                .remove(&id)
                .expect("retained discovery");
            self.state
                .runtime
                .forget_inspection_discovery(&id.0, &pending.receipt);
            let error = self
                .validate_inspection(&pending.lease, &pending.request)
                .err()
                .unwrap_or_else(|| {
                    BackendError::new(ErrorCode::DeadlineExceeded, "inspection discovery expired")
                });
            self.finish_inspection(pending.completion, Err(error));
        }
    }

    pub(super) fn pending_inspection_outcome(
        &self,
        request: &minipi_api::RequestId,
    ) -> Option<RetainedOutcome> {
        self.state
            .inspections
            .values()
            .any(|pending| pending.completion.id() == request)
            .then_some(RetainedOutcome::Pending(RequestPhase::Executing))
    }
}

fn inspection_transport(request: &HiddenSubagentRequest) -> Result<serde_json::Value, String> {
    match request {
        HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Legacy(request)) => {
            inspection_command(request)
        }
        HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Observation(request)) => {
            crate::pi::protocol::subagents::observation::inspection_command(request)
        }
        HiddenSubagentRequest::Steering(request) => {
            crate::pi::protocol::subagents::observation::steer_command(request)
        }
    }
}

fn inspection_capability(
    request: &HiddenSubagentRequest,
    data: &serde_json::Value,
) -> Result<bool, String> {
    match request {
        HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Legacy(_)) => {
            has_inspection_command(data)
        }
        HiddenSubagentRequest::Inspection(SubagentInspectionRequest::Observation(_)) => {
            crate::pi::protocol::subagents::observation::has_inspection_command(data)
        }
        HiddenSubagentRequest::Steering(_) => {
            crate::pi::protocol::subagents::observation::has_steer_command(data)
        }
    }
}
