//! Immutable observed facts for the shared subagent presentation owner.
//! This projection grants no inspection, steering or runtime authority.
use std::sync::Arc;

use octarium_api::snapshots::SessionSnapshot;
use octarium_domain::session::subagents::{SubagentSnapshot, observation::ObservationSnapshot};

#[derive(Clone, Default, PartialEq)]
pub(crate) struct SubagentsView {
    pub(crate) inventory: Option<Arc<SubagentSnapshot>>,
    pub(crate) observed: Option<Arc<ObservationSnapshot>>,
    pub(crate) connected: bool,
    pub(crate) inspection: super::child_inspection::InspectionView,
    pub(crate) saved: Vec<SavedEvidence>,
    pub(crate) protocol_error: Option<String>,
    pub(crate) history_error: Option<String>,
    pub(crate) status_uncertain: bool,
}

#[derive(Clone, PartialEq)]
pub(crate) struct SavedEvidence {
    pub(crate) identity: octarium_domain::session::subagents::observation::ObservationIdentity,
    pub(crate) task: Option<String>,
    pub(crate) output: Option<String>,
    pub(crate) truncated: bool,
}

pub(crate) fn project(snapshot: &SessionSnapshot) -> SubagentsView {
    let conversation = &snapshot.conversation;
    let observation = &conversation.subagent_observation;
    SubagentsView {
        inventory: conversation.subagents.clone().map(Arc::new),
        observed: observation.snapshot.clone().map(Arc::new),
        connected: observation.connected,
        inspection: Default::default(),
        saved: observation
            .saved_details
            .iter()
            .map(|detail| SavedEvidence {
                identity: detail.identity.clone(),
                task: detail.task.clone(),
                output: detail.final_output.clone(),
                truncated: detail.task_truncated || detail.output_truncated,
            })
            .collect(),
        protocol_error: conversation.subagent_protocol_error.clone(),
        history_error: observation.history_error.clone(),
        status_uncertain: conversation.subagent_status_uncertain,
    }
}
