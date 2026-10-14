//! Observational inspection admission, independent of composer delivery.
use super::{
    AppContext, ClosePhase, CommandFeedback, Instant, RuntimeStatus, SessionController, SessionId,
    SessionRuntime, Value, json,
};
use crate::pi::protocol::subagents::{
    has_inspection_command, inspection_command, new_inspection_request,
};
#[cfg(test)]
use minipi_domain::session::subagents::SubagentInspectRequest;
use minipi_domain::session::subagents::observation::{ObservationNode, ObservationTarget};
use minipi_domain::session::subagents::{
    SubagentInspectionRequest, SubagentInspectionTarget, SubagentNode, SubagentNodeKind,
};

/// Inject this weak-controller callback into the retained surface.
pub(in crate::ui) type SubagentInspectionSink = std::rc::Rc<
    dyn Fn(
        &SessionId,
        &SubagentInspectionTarget,
        usize,
        &mut gpui_kit::App,
    ) -> Result<SubagentInspectionRequest, CommandFeedback>,
>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui) enum InspectionDispatchState {
    Discovering,
    Sent,
    Unavailable(CommandFeedback),
}
pub(super) struct PendingInspection {
    pub(super) request: SubagentInspectionRequest,
    generation: u64,
    discovery_id: String,
    deadline: Instant,
    pub(super) state: InspectionDispatchState,
}

impl<R: SessionRuntime + 'static> SessionController<R> {
    pub(in crate::ui) fn inspection_sink(
        controller: std::rc::Weak<std::cell::RefCell<Self>>,
    ) -> SubagentInspectionSink {
        std::rc::Rc::new(move |id, target, lines, cx| {
            let controller = controller.upgrade().ok_or(CommandFeedback::NotOpen)?;
            controller
                .try_borrow_mut()
                .map_err(|_| CommandFeedback::Busy)?
                .begin_subagent_inspection(id, target, lines, cx)
        })
    }
    /// Begin fresh capability discovery for an already-attached runtime.
    /// Returned request identity is the inspector's correlation token, not the RPC receipt.
    #[cfg(test)]
    pub(in crate::ui) fn inspect_subagent<C: AppContext>(
        &mut self,
        id: &SessionId,
        async_id: &str,
        child_id: Option<&str>,
        lines: usize,
        cx: &mut C,
    ) -> Result<SubagentInspectRequest, CommandFeedback> {
        let target = SubagentInspectionTarget::Legacy {
            async_id: async_id.into(),
            child_id: child_id.map(str::to_owned),
        };
        match self.begin_subagent_inspection(id, &target, lines, cx)? {
            SubagentInspectionRequest::Legacy(request) => Ok(request),
            _ => unreachable!("legacy target constructs a legacy request"),
        }
    }
    pub(in crate::ui) fn begin_subagent_inspection<C: AppContext>(
        &mut self,
        id: &SessionId,
        target: &SubagentInspectionTarget,
        lines: usize,
        cx: &mut C,
    ) -> Result<SubagentInspectionRequest, CommandFeedback> {
        let generation = if self.backend_authority.is_some() {
            let resource = self.resource(id).ok_or(CommandFeedback::NotOpen)?;
            resource.read_with(cx, |resource, _| {
                if !matches!(resource.close_phase(), ClosePhase::Open) {
                    return Err(CommandFeedback::Stopping);
                }
                resource
                    .runtime_generation()
                    .ok_or(CommandFeedback::NotRunning)
            })?
        } else {
            self.inspection_generation(id, cx)?
        };
        self.query_target(id, target, cx)?;
        let request = match target {
            SubagentInspectionTarget::Legacy { async_id, child_id } => {
                SubagentInspectionRequest::Legacy(
                    new_inspection_request(async_id.clone(), child_id.clone(), lines)
                        .map_err(|_| CommandFeedback::InvalidCommand)?,
                )
            }
            SubagentInspectionTarget::Observation(target) => {
                SubagentInspectionRequest::Observation(
                    crate::pi::protocol::subagents::observation::new_inspection_request(
                        target.clone(),
                        lines,
                    )
                    .map_err(|_| CommandFeedback::InvalidCommand)?,
                )
            }
        };
        if self.inspections.len() >= 256
            && let Some(key) = self
                .inspections
                .iter()
                .filter(|(_, pending)| pending.state != InspectionDispatchState::Discovering)
                .min_by_key(|(_, pending)| pending.deadline)
                .map(|(key, _)| key.clone())
        {
            self.inspections.remove(&key);
        }
        if self.inspections.len() >= 256
            || self
                .inspections
                .iter()
                .filter(|((owner, _), pending)| {
                    owner == id && pending.state == InspectionDispatchState::Discovering
                })
                .count()
                >= 4
        {
            return Err(CommandFeedback::Backpressure);
        }
        let discovery_id = if self.backend_authority.is_some() {
            self.dispatch_backend_inspection(id, request.clone())?
        } else {
            self.send(id, json!({"type":"get_commands"}))?
        };
        self.inspections.insert(
            (id.clone(), request.request_id().to_owned()),
            PendingInspection {
                request: request.clone(),
                generation,
                discovery_id,
                deadline: Instant::now() + std::time::Duration::from_secs(10),
                state: InspectionDispatchState::Discovering,
            },
        );
        Ok(request)
    }

    pub(in crate::ui) fn inspection_dispatch(
        &self,
        id: &SessionId,
        request_id: &str,
    ) -> Option<&InspectionDispatchState> {
        self.inspections
            .get(&(id.clone(), request_id.to_owned()))
            .map(|pending| &pending.state)
    }
    /// Close/selection change cancels discovery; already-delivered replies remain bounded observations.
    pub(in crate::ui) fn cancel_inspection(&mut self, id: &SessionId, request_id: &str) {
        self.invalidate_inspection_request(id, request_id);
    }
    pub(super) fn invalidate_inspection(&mut self, id: &SessionId) {
        let requests = self
            .inspections
            .keys()
            .filter(|(owner, _)| owner == id)
            .map(|(_, request)| request.clone())
            .collect::<Vec<_>>();
        for request in requests {
            self.invalidate_inspection_request(id, &request);
        }
    }
    fn invalidate_inspection_request(&mut self, id: &SessionId, request_id: &str) {
        if let Some(pending) = self
            .inspections
            .remove(&(id.clone(), request_id.to_owned()))
        {
            if self.backend_authority.is_some() {
                if pending.state == InspectionDispatchState::Discovering {
                    self.cancel_backend_inspection(
                        id,
                        pending.generation,
                        pending.request.request_id().to_owned(),
                    );
                }
            } else if let Some(owned) = self.sessions.get_mut(id) {
                owned.host.pending.remove(&pending.discovery_id);
            }
        }
    }
    fn inspection_generation<C: AppContext>(
        &self,
        id: &SessionId,
        cx: &mut C,
    ) -> Result<u64, CommandFeedback> {
        let owned = self.sessions.get(id).ok_or(CommandFeedback::NotOpen)?;
        if owned.host.quarantined.is_some()
            || owned.host.idle_release_generation.is_some()
            || self.retiring_starts.contains_key(id)
        {
            return Err(CommandFeedback::Stopping);
        }
        if owned.host.start_token.is_some() {
            return Err(CommandFeedback::Starting);
        }
        // Pi handles prompt RPCs concurrently. An earlier reload may still be
        // changing registration even when get_commands returns successfully.
        // Keep uncertain/expired receipts as barriers until their actual reply
        // or runtime retirement; fresh discovery is required after completion.
        if owned.host.pending.values().any(|pending| {
            matches!(
                pending.kind.as_str(),
                "prompt" | "reload" | "new_session" | "switch_session"
            )
        }) {
            return Err(CommandFeedback::Busy);
        }
        let generation = owned.resource.read_with(cx, |resource, _| {
            if !matches!(resource.close_phase(), ClosePhase::Open)
                || resource.workspace_switch_prepared()
            {
                return Err(CommandFeedback::Stopping);
            }
            match resource.runtime_state() {
                super::RuntimeState::Starting => return Err(CommandFeedback::Starting),
                super::RuntimeState::Stopping => return Err(CommandFeedback::Stopping),
                super::RuntimeState::Dormant | super::RuntimeState::Crashed { .. } => {
                    return Err(CommandFeedback::NotRunning);
                }
                _ => {}
            }
            resource
                .runtime_generation()
                .ok_or(CommandFeedback::NotRunning)
        })?;
        match self.lock_ui()?.status(id) {
            RuntimeStatus::Running { generation: live } if live == generation => Ok(generation),
            RuntimeStatus::NotRunning => Err(CommandFeedback::NotRunning),
            _ => Err(CommandFeedback::Stopping),
        }
    }
    fn query_target<C: AppContext>(
        &self,
        id: &SessionId,
        target: &SubagentInspectionTarget,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        match target {
            SubagentInspectionTarget::Legacy { async_id, child_id } => {
                self.inspection_target(id, async_id, child_id.as_deref(), cx)
            }
            SubagentInspectionTarget::Observation(target) => {
                self.observation_target(id, target, cx)
            }
        }
    }
    fn observation_target<C: AppContext>(
        &self,
        id: &SessionId,
        target: &ObservationTarget,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        fn contains(nodes: &[ObservationNode], target: &ObservationTarget) -> bool {
            nodes
                .iter()
                .any(|node| node.identity == target.identity || contains(&node.children, target))
        }
        self.resource(id)
            .ok_or(CommandFeedback::NotOpen)?
            .read_with(cx, |resource, _| {
                let observed = &resource.conversation().subagent_observation;
                if !observed.connected
                    || target.identity.owner_session_uuid != id.0
                    || !observed.snapshot.as_ref().is_some_and(|snapshot| {
                        snapshot.epoch == target.epoch
                            && snapshot.owner_session_uuid == id.0
                            && contains(&snapshot.roots, target)
                    })
                {
                    return Err(CommandFeedback::InvalidCommand);
                }
                Ok(())
            })
    }
    fn inspection_target<C: AppContext>(
        &self,
        id: &SessionId,
        async_id: &str,
        child_id: Option<&str>,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        fn find<'a>(nodes: &'a [SubagentNode], id: &str) -> Option<&'a SubagentNode> {
            nodes.iter().find_map(|node| {
                if node.id == id {
                    Some(node)
                } else {
                    find(&node.children, id)
                }
            })
        }
        let owned = self.sessions.get(id).ok_or(CommandFeedback::NotOpen)?;
        owned.resource.read_with(cx, |resource, _| {
            let snapshot = resource
                .conversation()
                .subagents
                .as_ref()
                .ok_or(CommandFeedback::InvalidCommand)?;
            let run = snapshot
                .runs
                .iter()
                .find(|run| run.id == async_id)
                .ok_or(CommandFeedback::InvalidCommand)?;
            let node = match child_id {
                Some(id) => find(&run.children, id).ok_or(CommandFeedback::InvalidCommand)?,
                None => run,
            };
            if node.kind == SubagentNodeKind::HostStep {
                Err(CommandFeedback::InvalidCommand)
            } else {
                Ok(())
            }
        })
    }
    pub(super) fn project_inspection_discovery<C: AppContext>(
        &mut self,
        id: &SessionId,
        response: &super::RpcResponse,
        cx: &mut C,
    ) -> bool {
        let Some(key) = self.inspections.iter().find_map(|(key, pending)| {
            (&key.0 == id && response.id.as_deref() == Some(pending.discovery_id.as_str()))
                .then(|| key.clone())
        }) else {
            return false;
        };
        let pending = &self.inspections[&key];
        if response.id.as_deref() != Some(pending.discovery_id.as_str()) {
            return false;
        }
        let generation = pending.generation;
        let request = pending.request.clone();
        let expired = Instant::now() >= pending.deadline;
        let result = (|| {
            if expired || !response.success || response.command.as_deref() != Some("get_commands") {
                return Err(CommandFeedback::InvalidCommand);
            }
            if self.inspection_generation(id, cx)? != generation {
                return Err(CommandFeedback::Stopping);
            }
            self.query_target(id, &request.target(), cx)?;
            let data = response.data.as_ref().unwrap_or(&Value::Null);
            let available = match &request {
                SubagentInspectionRequest::Legacy(_) => has_inspection_command(data),
                SubagentInspectionRequest::Observation(_) => {
                    crate::pi::protocol::subagents::observation::has_inspection_command(data)
                }
            };
            if !available.map_err(|_| CommandFeedback::InvalidCommand)? {
                return Err(CommandFeedback::InvalidCommand);
            }
            let command = match &request {
                SubagentInspectionRequest::Legacy(request) => inspection_command(request),
                SubagentInspectionRequest::Observation(request) => {
                    crate::pi::protocol::subagents::observation::inspection_command(request)
                }
            }
            .map_err(|_| CommandFeedback::InvalidCommand)?;
            // Hold the supervisor guard from generation check through bounded transport admission.
            let receipt = {
                let mut runtime = self.lock_ui()?;
                if runtime.status(id) != (RuntimeStatus::Running { generation }) {
                    return Err(CommandFeedback::Stopping);
                }
                runtime
                    .send_command(id, command)
                    .map_err(CommandFeedback::from)?
            };
            self.sessions
                .get_mut(id)
                .ok_or(CommandFeedback::NotOpen)?
                .host
                .accepted(receipt, "subagent-command".into(), false);
            Ok(())
        })();
        if let Some(pending) = self.inspections.get_mut(&key) {
            pending.state = match result {
                Ok(()) => InspectionDispatchState::Sent,
                Err(error) => InspectionDispatchState::Unavailable(error),
            };
        }
        if let Some(resource) = self.resource(id) {
            resource.update(cx, |_, cx| cx.notify());
        }
        true
    }

    pub(super) fn tick_inspections<C: AppContext>(&mut self, now: Instant, cx: &mut C) {
        for ((id, _), pending) in &mut self.inspections {
            if pending.state == InspectionDispatchState::Discovering && now >= pending.deadline {
                pending.state =
                    InspectionDispatchState::Unavailable(CommandFeedback::InvalidCommand);
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.pending.remove(&pending.discovery_id);
                    owned.resource.update(cx, |_, cx| cx.notify());
                }
            }
        }
    }
}
