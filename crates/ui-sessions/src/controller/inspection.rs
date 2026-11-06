//! Retained inspection presentation over Backend-owned admission and discovery.
use octarium_domain::session::subagents::{
    SubagentInspectionRequest, SubagentInspectionTarget,
    observation::{ObservationNode, ObservationTarget},
};

use super::{AppContext, ClosePhase, CommandFeedback, Instant, SessionController, SessionId};

pub type SubagentInspectionSink = std::rc::Rc<
    dyn Fn(
        &SessionId,
        &SubagentInspectionTarget,
        usize,
        &mut gpui_kit::App,
    ) -> Result<SubagentInspectionRequest, CommandFeedback>,
>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InspectionDispatchState {
    Discovering,
    Sent,
    Unavailable(CommandFeedback),
}
pub(super) struct PendingInspection {
    pub(super) request: SubagentInspectionRequest,
    generation: u64,
    admitted_at: Instant,
    pub(super) state: InspectionDispatchState,
}

impl SessionController {
    pub(crate) fn inspection_sink(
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

    pub(crate) fn begin_subagent_inspection<C: AppContext>(
        &mut self,
        id: &SessionId,
        target: &SubagentInspectionTarget,
        lines: usize,
        cx: &mut C,
    ) -> Result<SubagentInspectionRequest, CommandFeedback> {
        self.backend_authority
            .as_ref()
            .ok_or(CommandFeedback::Disconnected)?;
        let resource = self.resource(id).ok_or(CommandFeedback::NotOpen)?;
        let generation = resource.read_with(cx, |resource, _| {
            if !matches!(resource.close_phase(), ClosePhase::Open) {
                return Err(CommandFeedback::Stopping);
            }
            resource
                .runtime_generation()
                .ok_or(CommandFeedback::NotRunning)
        })?;
        self.query_target(id, target, cx)?;
        let request = self
            .typed_backend_handle()
            .ok_or(CommandFeedback::Disconnected)?
            .new_subagent_inspection_for(&self.backend_key(id)?, target.clone(), lines)
            .map_err(|_| CommandFeedback::InvalidCommand)?;
        if self.inspections.len() >= 256
            && let Some(key) = self
                .inspections
                .iter()
                .filter(|(_, pending)| pending.state != InspectionDispatchState::Discovering)
                .min_by_key(|(_, pending)| pending.admitted_at)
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
        self.dispatch_backend_inspection(id, request.clone())?;
        self.inspections.insert(
            (id.clone(), request.request_id().to_owned()),
            PendingInspection {
                request: request.clone(),
                generation,
                admitted_at: Instant::now(),
                state: InspectionDispatchState::Discovering,
            },
        );
        Ok(request)
    }

    pub(crate) fn inspection_dispatch(
        &self,
        id: &SessionId,
        request_id: &str,
    ) -> Option<&InspectionDispatchState> {
        self.inspections
            .get(&(id.clone(), request_id.to_owned()))
            .map(|pending| &pending.state)
    }

    pub(crate) fn cancel_inspection(&mut self, id: &SessionId, request_id: &str) {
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

    /// Snapshot adoption retires presentation for a released/replaced runtime.
    /// The Backend settles the original operation; this does not cancel work.
    pub(super) fn retain_inspection_generation(&mut self, id: &SessionId, generation: Option<u64>) {
        self.inspections
            .retain(|(owner, _), pending| owner != id || Some(pending.generation) == generation);
    }

    fn invalidate_inspection_request(&mut self, id: &SessionId, request_id: &str) {
        if let Some(pending) = self
            .inspections
            .remove(&(id.clone(), request_id.to_owned()))
        {
            self.cancel_backend_inspection(
                id,
                pending.generation,
                pending.request.request_id().to_owned(),
            );
        }
    }

    fn query_target<C: AppContext>(
        &self,
        id: &SessionId,
        target: &SubagentInspectionTarget,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        match target {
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
                let observed = &resource
                    .snapshot()
                    .ok_or(CommandFeedback::NotRunning)?
                    .conversation
                    .subagent_observation;
                if !observed.connected
                    || !observed.snapshot.as_ref().is_some_and(|snapshot| {
                        snapshot.epoch == target.epoch
                            // The Backend admitted this native owner under the
                            // logical resource; these IDs need not be equal.
                            && snapshot.owner_session_uuid == target.identity.owner_session_uuid
                            && contains(&snapshot.roots, target)
                    })
                {
                    return Err(CommandFeedback::InvalidCommand);
                }
                Ok(())
            })
    }
}
