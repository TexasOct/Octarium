//! Backend-owned discovery and hidden inspection transport. Replies remain snapshots.
use std::time::{Duration, Instant};

use minipi_api::{
    BackendError, CommandResult, ErrorCode,
    identity::RuntimeLease,
    requests::{RequestPhase, RetainedOutcome},
};
use minipi_domain::session::subagents::{
    SubagentInspectionRequest, SubagentNode, SubagentNodeKind,
    observation::{
        ObservationNode, ObservationNodeKind, ObservationSteerRequest, ObservationTarget,
    },
};

use super::{CommandCompletion, LocalBackendWorker};
use crate::{
    domain::SessionId,
    pi::protocol::{
        RpcResponse,
        subagents::{has_inspection_command, inspection_command},
    },
    sessions::{
        resource::ClosePhase,
        service::{InspectionAttemptError, RuntimeAdapter},
    },
};

pub(super) struct PendingInspection {
    lease: RuntimeLease,
    request: HiddenSubagentRequest,
    receipt: String,
    deadline: Instant,
    completion: CommandCompletion,
}

enum HiddenSubagentRequest {
    Rediscovery(String),
    Inspection(SubagentInspectionRequest),
    Steering(ObservationSteerRequest),
}
impl HiddenSubagentRequest {
    fn request_id(&self) -> &str {
        match self {
            Self::Rediscovery(request) => request,
            Self::Inspection(request) => request.request_id(),
            Self::Steering(request) => &request.request_id,
        }
    }
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn validate_child_inspection(
        &self,
        lease: &RuntimeLease,
        request: &SubagentInspectionRequest,
    ) -> Result<(), BackendError> {
        self.validate_inspection(lease, &HiddenSubagentRequest::Inspection(request.clone()))
    }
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
        } else if !self.has_child_reader(&lease, request_id)
            && self.state.inspections.iter().any(|((id, _), pending)| {
                id == &lease.session.session
                    && matches!(pending.request, HiddenSubagentRequest::Inspection(_))
            })
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "inspection request changed",
            ));
        }
        self.withdraw_child_reader(&lease, request_id);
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
            return Ok(());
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
        let won = matches!(completion.complete(result.clone()), Ok(true));
        self.log_command_result(completion.id(), &result, "command", false, won);
        if won {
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

    pub(super) fn admit_observation_refresh(
        &mut self,
        lease: RuntimeLease,
        completion: CommandCompletion,
    ) {
        match crate::pi::protocol::subagents::new_inspection_request(
            "observation-refresh".into(),
            None,
            1,
        ) {
            Ok(request) => self.admit_hidden_subagent(
                lease,
                HiddenSubagentRequest::Rediscovery(request.request_id),
                completion,
            ),
            Err(error) => self.finish_inspection(
                completion,
                Err(BackendError::new(ErrorCode::InvalidInput, error)),
            ),
        }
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
                if let HiddenSubagentRequest::Inspection(reader) = &request
                    && let Err(error) = self.register_child_reader(&lease, reader)
                {
                    self.state
                        .runtime
                        .forget_inspection_discovery(&lease.session.session, &receipt);
                    self.finish_inspection(completion, Err(error));
                    return;
                }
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
            Err(error) => {
                completion.mark_no_effect();
                self.finish_inspection(completion, Err(error));
            }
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
        let reader_lease = pending.lease.clone();
        let reader_id = pending.request.request_id().to_owned();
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
                    HiddenSubagentRequest::Rediscovery(_) => CommandResult::Applied { revision: 0 },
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
        if result.is_err() {
            self.withdraw_child_reader(&reader_lease, &reader_id);
        }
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
            self.withdraw_child_reader(&pending.lease, pending.request.request_id());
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
        HiddenSubagentRequest::Rediscovery(_) => {
            Ok(serde_json::json!({"type":"prompt","message":"/minipi-subagents-observe"}))
        }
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
        HiddenSubagentRequest::Rediscovery(_) => Ok(data
            .get("commands")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|commands| {
                commands.len() <= 4096
                    && commands.iter().any(|c| {
                        c["name"] == "minipi-subagents-observe" && c["source"] == "extension"
                    })
            })),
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

/// Original query completion remains bound to the exact runtime generation.
pub(super) struct PendingCommandDiscovery {
    catalog: bool,
    lease: RuntimeLease,
    receipt: Option<String>,
    deadline: Instant,
    completion: super::QueryCompletion,
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn admit_command_discovery(
        &mut self,
        key: minipi_api::SessionKey,
        catalog: bool,
        completion: super::QueryCompletion,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let admitted = self.validate_session(&key).and_then(|()| {
            if self.state.command_discoveries.len() >= 64 {
                return Err(BackendError::new(
                    ErrorCode::Backpressure,
                    "command discoveries are full",
                ));
            }
            let lease = self.state.runtime.lease(&key.session).ok_or_else(|| {
                BackendError::new(
                    ErrorCode::NotRunning,
                    "Start the session before discovering agent commands",
                )
            })?;
            self.validate_command_discovery(&lease)?;
            let receipt = match self.state.runtime.try_send_inspection_command(
                &lease,
                serde_json::json!({"type":"get_commands"}),
                deadline,
            ) {
                Ok(receipt) => Some(receipt),
                Err(InspectionAttemptError::MutexWouldBlock) => None,
                Err(InspectionAttemptError::Refused(error)) => return Err(error),
            };
            Ok((lease, receipt))
        });
        match admitted {
            Ok((lease, receipt)) => self
                .state
                .command_discoveries
                .push(PendingCommandDiscovery {
                    catalog,
                    lease,
                    receipt,
                    deadline,
                    completion,
                }),
            Err(error) => {
                let _ = completion.complete(Err(error));
            }
        }
    }

    pub(super) fn validate_command_discovery(
        &self,
        lease: &RuntimeLease,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        let resource = self
            .state
            .sessions
            .get(&lease.session.session)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotOpen, "command discovery session absent")
            })?;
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
                "command discovery owner is prepared",
            ));
        }
        Ok(())
    }

    /// Composer discovery must keep its host receipt until the matching reply.
    /// Other inspection callers retain their existing response policy.
    pub(super) fn command_discovery_response_matches(
        &self,
        id: &SessionId,
        generation: u64,
        receipt: &str,
        command: Option<&str>,
    ) -> bool {
        !self.state.command_discoveries.iter().any(|pending| {
            &pending.lease.session.session == id
                && pending.lease.generation == generation
                && pending.receipt.as_deref() == Some(receipt)
        }) || command == Some("get_commands")
    }

    pub(super) fn complete_command_discovery(
        &mut self,
        id: &SessionId,
        generation: u64,
        receipt: &str,
        response: &RpcResponse,
    ) {
        if response.command.as_deref() != Some("get_commands") {
            return;
        }
        let Some(ix) = self.state.command_discoveries.iter().position(|p| {
            &p.lease.session.session == id
                && p.lease.generation == generation
                && p.receipt.as_deref() == Some(receipt)
        }) else {
            return;
        };
        let pending = self.state.command_discoveries.remove(ix);
        // A successful catalog is also this session's prompt-template inventory;
        // only those commands persist a user message that can carry a label.
        let prompt_commands = (pending.catalog && response.success)
            .then(|| response.data.as_ref()?.get("commands")?.as_array())
            .flatten()
            .map(|commands| {
                commands
                    .iter()
                    .filter(|command| command["source"].as_str() == Some("prompt"))
                    .filter_map(|command| command["name"].as_str())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            });
        let result = self
            .validate_command_discovery(&pending.lease)
            .and_then(|()| {
                if Instant::now() >= pending.deadline {
                    return Err(BackendError::new(
                        ErrorCode::DeadlineExceeded,
                        "command discovery timed out",
                    ));
                }
                if !response.success {
                    return Err(BackendError::new(
                        ErrorCode::Unsupported,
                        response
                            .error
                            .clone()
                            .unwrap_or_else(|| "command discovery failed".into()),
                    ));
                }
                let data = response.data.as_ref().unwrap_or(&serde_json::Value::Null);
                let names = parse_command_inventory(data)?;
                if pending.catalog {
                    let commands = data["commands"].as_array().expect("validated inventory");
                    Ok(minipi_api::QueryResult::SessionCommandCatalog(
                        names
                            .into_iter()
                            .map(|name| {
                                let command = commands
                                    .iter()
                                    .find(|c| c["name"].as_str() == Some(&name))
                                    .expect("validated name");
                                minipi_api::queries::SessionCommand {
                                    name,
                                    description: command["description"].as_str().map(str::to_owned),
                                    source: command["source"]
                                        .as_str()
                                        .unwrap_or("extension")
                                        .to_owned(),
                                }
                            })
                            .collect(),
                    ))
                } else {
                    Ok(minipi_api::QueryResult::SessionCommands(names))
                }
            });
        if let Some(commands) = prompt_commands
            && let Some(resource) = self.state.sessions.get_mut(&pending.lease.session.session)
        {
            resource.cache_prompt_commands(commands);
        }
        let _ = pending.completion.complete(result);
    }

    pub(super) fn expire_command_discoveries(&mut self) {
        self.advance_command_discoveries(Instant::now());
    }

    pub(super) fn advance_command_discoveries(&mut self, now: Instant) {
        let pending = std::mem::take(&mut self.state.command_discoveries);
        for mut p in pending {
            let result = self.validate_command_discovery(&p.lease).and_then(|()| {
                if now >= p.deadline {
                    return Err(BackendError::new(
                        ErrorCode::DeadlineExceeded,
                        "command discovery expired; retry",
                    ));
                }
                if p.receipt.is_none() {
                    match self.state.runtime.try_send_inspection_command(
                        &p.lease,
                        serde_json::json!({"type":"get_commands"}),
                        p.deadline,
                    ) {
                        Ok(receipt) => p.receipt = Some(receipt),
                        Err(InspectionAttemptError::MutexWouldBlock) => {}
                        Err(InspectionAttemptError::Refused(error)) => return Err(error),
                    }
                }
                Ok(())
            });
            if let Err(error) = result {
                if let Some(receipt) = &p.receipt {
                    self.state
                        .runtime
                        .forget_inspection_discovery(&p.lease.session.session, receipt);
                }
                let _ = p.completion.complete(Err(error));
            } else {
                self.state.command_discoveries.push(p);
            }
        }
    }
}

fn parse_command_inventory(data: &serde_json::Value) -> Result<Vec<String>, BackendError> {
    let invalid = || BackendError::new(ErrorCode::InvalidInput, "invalid agent command inventory");
    let commands = data
        .get("commands")
        .and_then(serde_json::Value::as_array)
        .filter(|v| v.len() <= 4096)
        .ok_or_else(invalid)?;
    let mut names = Vec::new();
    for command in commands {
        let name = command
            .get("name")
            .and_then(serde_json::Value::as_str)
            .filter(|name| {
                !name.is_empty() && name.len() <= 512 && !name.chars().any(char::is_whitespace)
            })
            .ok_or_else(invalid)?;
        names.push(name.to_owned());
    }
    names.sort();
    names.dedup();
    Ok(names)
}

impl PendingCommandDiscovery {
    pub(super) fn retire(self) {
        let _ = self.completion.complete(Err(super::retirement::closed()));
    }
}

#[cfg(test)]
mod tests;
