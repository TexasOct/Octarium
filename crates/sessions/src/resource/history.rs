//! History observation obligations owned by a retained session resource.

use octarium_domain::{RuntimeState, TimelineItem};

use super::{ClosePhase, HistorySource, RetainedOwner, SessionResource};

impl SessionResource {
    /// Whether an ended live message obliges one fenced history observation.
    ///
    /// The caller has already routed the terminal stream event for `generation`.
    /// This states only the retained-resource facts: runtime lease, retirement
    /// and extension lifecycle checks stay with the execution owner. A live
    /// [`TimelineItem::Message`] is the body Pi delivered through `MessageEnd`;
    /// history rows alone are canonical custody and prove no new ended body.
    pub fn ended_message_history_obligation(&self, generation: u64) -> bool {
        self.runtime_generation() == Some(generation)
            && matches!(self.close_phase(), ClosePhase::Open)
            && !self.workspace_switch_prepared()
            && !matches!(self.runtime_state(), RuntimeState::Crashed { .. })
            && self
                .conversation()
                .timeline
                .iter()
                .any(|item| matches!(item, TimelineItem::Message(_)))
    }

    /// Whether a captured read scope still identifies this resource's current
    /// history source. Execution leases and retirement remain the runtime
    /// owner's checks; this states only the retained-resource facts.
    pub fn read_scope_is_current(
        &self,
        generation: u64,
        owner: &RetainedOwner,
        source: &HistorySource,
    ) -> bool {
        self.runtime_generation() == Some(generation)
            && matches!(self.close_phase(), ClosePhase::Open)
            && !matches!(self.runtime_state(), RuntimeState::Crashed { .. })
            && !self.workspace_switch_prepared()
            && owner.same_owner(&self.retained_owner())
            && source.same_source(&self.history_source())
    }
}
