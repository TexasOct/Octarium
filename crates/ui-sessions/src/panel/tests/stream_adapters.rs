//! Legacy backend fixtures enter stream tests through host-side adapters only.
use crate::panel::presentation::{DisplayRow, Presentation};
use crate::sessions::SessionResource;
use crate::transcript_input::{TranscriptRead, TranscriptRevision};

pub(crate) trait LegacyTranscriptRead<'a> {
    fn from_legacy(resource: &'a SessionResource) -> Self;
}
impl<'a> LegacyTranscriptRead<'a> for TranscriptRead<'a> {
    fn from_legacy(resource: &'a SessionResource) -> Self {
        let conversation = resource.conversation();
        let revision = resource.transcript_revision();
        Self::new(
            &conversation.timeline,
            conversation.streaming.as_ref(),
            conversation.streaming_hidden,
            &conversation.phase,
            &conversation.activities,
            TranscriptRevision::Canonical(revision.sources),
            TranscriptRevision::Canonical(revision.stream),
            revision.active.as_ref(),
            revision.retained.as_ref(),
            &revision.completed,
            conversation.work_started_at,
        )
    }
}

pub(crate) trait LegacyPresentation {
    fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool;
}
impl LegacyPresentation for Presentation {
    /// Refresh cached payloads, then form only the pairs permitted by viewport
    /// policy. Existing invalid pairs always disappear on this pass.
    fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.update_read(TranscriptRead::from_legacy(resource), may_form)
    }
}
