//! Runtime host multiplexer for the agents that own sessions in a directory.
//!
//! Each agent key gets one lazily built host. The multiplexer forwards lifecycle,
//! commands and custody/subagent events, and records the native identity reported
//! by `start` so a reader can fence on it.
use std::time::Duration;

use super::*;

impl AgentDirectory {
    pub fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(DirectoryHost {
            directory: self.clone(),
            hosts: HashMap::new(),
            permission_consumer: Default::default(),
            wake: None,
            logger: None,
            identities: HashMap::new(),
        })
    }
}

struct DirectoryHost {
    directory: AgentDirectory,
    hosts: HashMap<AgentKey, Box<dyn AgentRuntimeHost>>,
    permission_consumer: octarium_domain::session::permission::PermissionConsumer,
    wake: Option<AgentWake>,
    logger: Option<octarium_logging::Logger>,
    identities: HashMap<SessionId, octarium_logging::LogContext>,
}
impl DirectoryHost {
    fn selected(
        &mut self,
        id: &SessionId,
    ) -> Result<&mut Box<dyn AgentRuntimeHost>, AgentCommandError> {
        let key = self
            .directory
            .key(id)
            .map_err(|e| AgentCommandError::Rejected {
                code: None,
                message: e.to_string(),
            })?;
        self.hosts
            .get_mut(&key)
            .ok_or_else(|| AgentCommandError::NotRunning {
                session_id: id.clone(),
            })
    }
}
impl AgentRuntimeHost for DirectoryHost {
    fn set_permission_consumer(
        &mut self,
        consumer: octarium_domain::session::permission::PermissionConsumer,
    ) {
        self.permission_consumer = consumer.clone();
        for host in self.hosts.values_mut() {
            host.set_permission_consumer(consumer.clone());
        }
    }
    fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.logger = logger.clone();
        for host in self.hosts.values_mut() {
            host.set_logger(logger.clone());
        }
    }
    fn bind_session_identity(&mut self, id: &SessionId, identity: octarium_logging::LogContext) {
        self.identities.insert(id.clone(), identity);
    }
    fn set_event_ready_wake(&mut self, wake: Option<AgentWake>) {
        self.wake = wake.clone();
        for host in self.hosts.values_mut() {
            host.set_event_ready_wake(wake.clone());
        }
    }
    fn status(&self, id: &SessionId) -> AgentStatus {
        self.directory
            .key(id)
            .ok()
            .and_then(|key| self.hosts.get(&key))
            .map_or(AgentStatus::NotRunning, |host| host.status(id))
    }
    fn start(
        &mut self,
        mut request: AgentLaunchRequest,
    ) -> Result<AgentStartResult, AgentStartError> {
        let selected = self
            .directory
            .candidate_key(&request.session, None)
            .map_err(|e| AgentStartError::InvalidResume {
                detail: e.to_string(),
            })?;
        let (key, revision) = if let Some((registry, scope)) = &self.directory.scope {
            let (agent, revision) = registry
                .bind_session_launch(
                    &scope.workspace,
                    request.session.clone(),
                    Some(selected.as_str()),
                    self.directory.legacy.as_str(),
                )
                .map_err(|e| AgentStartError::InvalidResume {
                    detail: e.to_string(),
                })?;
            (AgentKey::new(agent), Some(revision))
        } else {
            (
                self.directory.bind(&request.session).map_err(|e| {
                    AgentStartError::InvalidResume {
                        detail: e.to_string(),
                    }
                })?,
                None,
            )
        };
        if !self.hosts.contains_key(&key) {
            let registration = self.directory.registry.registration(&key).map_err(|e| {
                AgentStartError::Unavailable {
                    reason: format!("{e:?}"),
                    hint: None,
                }
            })?;
            let mut host = registration.factory.host();
            host.set_permission_consumer(self.permission_consumer.clone());
            host.set_logger(self.logger.clone());
            host.set_event_ready_wake(self.wake.clone());
            self.hosts.insert(key.clone(), host);
        }
        if request.storage_root.is_none() {
            request.storage_root = Some(
                self.directory
                    .session_root(&request.session, &request.workspace)
                    .map_err(|e| AgentStartError::InvalidResume {
                        detail: e.to_string(),
                    })?,
            );
        }
        if let Some(native) = self.directory.native_identity(&request.session) {
            self.directory
                .catalog(&request.session)
                .and_then(|catalog| catalog.validate_identity(&native))
                .map_err(|e| AgentStartError::InvalidResume {
                    detail: e.to_string(),
                })?;
            if request
                .resume
                .as_ref()
                .is_some_and(|locator| locator != &native.locator)
            {
                return Err(AgentStartError::InvalidResume {
                    detail: "Native locator conflicts with session binding".into(),
                });
            }
            request.resume = Some(native.locator);
        }
        let id = request.session.clone();
        let host = self.hosts.get_mut(&key).unwrap();
        if let Some(identity) = self.identities.remove(&request.session) {
            host.bind_session_identity(&request.session, identity);
        }
        let started = host.start(request)?;
        if let Err(error) =
            self.directory
                .confirm_native(&id, &key, started.native.clone(), revision)
        {
            let _ = host.stop(&id, Duration::from_secs(1));
            return Err(AgentStartError::InvalidResume {
                detail: error.to_string(),
            });
        }
        Ok(started)
    }
    fn send(
        &mut self,
        id: &SessionId,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?.send(id, intent)
    }
    fn extension_response_typed(
        &mut self,
        id: &SessionId,
        reply: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        self.selected(id)?.extension_response_typed(id, reply)
    }
    fn stop(&mut self, id: &SessionId, timeout: Duration) -> AgentStopOutcome {
        match self.selected(id) {
            Ok(host) => host.stop(id, timeout),
            Err(_) => AgentStopOutcome::NotRunning {
                session_id: id.clone(),
            },
        }
    }
    fn poll(&mut self) -> Vec<AgentEnvelope> {
        self.hosts
            .values_mut()
            .flat_map(|host| host.poll())
            .collect()
    }
    fn queue_custody(&mut self) -> Option<&mut dyn QueueCustody> {
        Some(self)
    }
    fn subagents(&mut self) -> Option<&mut dyn SubagentObserver> {
        Some(self)
    }
}
impl QueueCustody for DirectoryHost {
    fn dispatch_policy(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> octarium_agent_protocol::QueueDispatchPolicy {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .map_or(
                octarium_agent_protocol::QueueDispatchPolicy::HostManaged,
                |port| port.dispatch_policy(id, generation),
            )
    }
    fn hold_dispatch(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<octarium_agent_protocol::QueueDispatchHold> {
        self.selected(id)
            .ok()?
            .queue_custody()?
            .hold_dispatch(id, generation)
    }
    fn dispatch_gate(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<octarium_agent_protocol::QueueDispatchGate> {
        self.selected(id)
            .ok()?
            .queue_custody()?
            .dispatch_gate(id, generation)
    }
    fn replay(
        &mut self,
        id: &SessionId,
        generation: u64,
        original: &Receipt,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .queue_custody()
            .ok_or(AgentCommandError::InvalidCommand)?
            .replay(id, generation, original, intent)
    }
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .is_some_and(|port| port.reserve(id, generation))
    }
    fn drained(&mut self, id: &SessionId, generation: u64) -> bool {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .is_some_and(|port| port.drained(id, generation))
    }
    fn release(&mut self, id: &SessionId, generation: u64) {
        if let Some(port) = self.selected(id).ok().and_then(|host| host.queue_custody()) {
            port.release(id, generation);
        }
    }
}
impl SubagentObserver for DirectoryHost {
    fn validate(
        &mut self,
        id: &SessionId,
        action: &SubagentAction,
    ) -> Result<(), AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .validate(id, action)
    }
    fn discover(&mut self, id: &SessionId) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .discover(id)
    }
    fn refresh(&mut self, id: &SessionId) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .refresh(id)
    }
    fn inspect(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .inspect(id, request)
    }
    fn steer(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .steer(id, request)
    }
}
