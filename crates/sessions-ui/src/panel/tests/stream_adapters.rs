//! Legacy backend fixtures enter stream tests through host-side adapters only.
use crate::panel::presentation::{DisplayRow, Presentation};
use crate::sessions::SessionResource;
use crate::transcript_input::{TranscriptRead, TranscriptRevision};

impl<'a> TranscriptRead<'a> {
    pub(crate) fn from_legacy(resource: &'a SessionResource) -> Self {
        let conversation = resource.conversation();
        let revision = resource.transcript_revision();
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: TranscriptRevision::Canonical(revision.sources),
            stream: TranscriptRevision::Canonical(revision.stream),
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
            work_started_at: conversation.work_started_at,
        }
    }
}

impl Presentation {
    /// Refresh cached payloads, then form only the pairs permitted by viewport
    /// policy. Existing invalid pairs always disappear on this pass.
    pub(in crate::panel) fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.update_read(TranscriptRead::from_legacy(resource), may_form)
    }
}
