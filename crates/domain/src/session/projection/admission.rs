//! Opt-in atomic admission for current and suspended sparse previews.
//!
//! This is a domain foundation only. Legacy [`ConversationState::apply`] keeps
//! its historical bounded suspended-preview eviction; [`ConversationState::try_apply`]
//! rejects an event before mutating visible state when the explicit budget
//! would be exceeded. [`ConversationState::check_preview_admission`] exposes the
//! same read-only preflight so a caller can admit before entering its own
//! mutation path.

use crate::session::{
    event::SessionEvent,
    message::ContentBlock,
    projection::{ConversationState, StreamingMessage},
};

/// Explicit conservative ceiling for total current plus suspended previews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewBudget {
    pub max_previews: usize,
    pub max_payload_bytes: usize,
}

impl Default for PreviewBudget {
    fn default() -> Self {
        Self {
            max_previews: 128,
            max_payload_bytes: 8 * 1024 * 1024,
        }
    }
}

/// Measured sparse preview payload; not full event, timeline or process memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreviewUsage {
    pub previews: usize,
    pub payload_bytes: usize,
}

/// Rejected admission carrying the unmodified event and the observed demand.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewAdmissionError {
    pub event: SessionEvent,
    pub required: PreviewUsage,
    pub budget: PreviewBudget,
}

impl ConversationState {
    /// Count every current and suspended sparse draft, including empty, hidden
    /// and anonymous previews. Only block payloads are measured.
    pub fn preview_usage(&self) -> PreviewUsage {
        self.suspended_streams
            .iter()
            .chain(self.streaming.iter())
            .fold(PreviewUsage::default(), |mut usage, draft| {
                usage.previews = usage.previews.saturating_add(1);
                usage.payload_bytes = usage
                    .payload_bytes
                    .saturating_add(preview_payload_bytes(draft));
                usage
            })
    }

    /// Check whether `event` would fit `budget` without mutating this state.
    ///
    /// `MessageStart`/`MessageUpdate` are measured against a private scratch
    /// state; other events cannot grow the preview set and always return `Ok`,
    /// even when current previews already exceed `budget`, so a `MessageEnd`
    /// can release pressure. A `MessageUpdate::Batch` is measured as one unit.
    /// The scratch preflight repeats preview merge/accounting work and may
    /// allocate an incoming payload; this is not zero-copy or end-to-end
    /// bounded intake.
    pub fn check_preview_admission(
        &self,
        event: &SessionEvent,
        budget: PreviewBudget,
    ) -> Result<(), PreviewUsage> {
        if !matches!(
            event,
            SessionEvent::MessageStart { .. } | SessionEvent::MessageUpdate { .. }
        ) {
            return Ok(());
        }
        let required = self.preview_usage_after(event);
        if required.previews > budget.max_previews
            || required.payload_bytes > budget.max_payload_bytes
        {
            return Err(required);
        }
        Ok(())
    }

    /// Apply an event only when the resulting previews fit `budget`.
    ///
    /// The event is preflighted with [`Self::check_preview_admission`], so a
    /// rejected event leaves bodies, phase, sequences, cursor and timeline
    /// untouched. A `MessageUpdate::Batch` is admitted or rejected as one unit.
    /// Other events apply directly without preview eviction so a `MessageEnd`
    /// can release pressure.
    #[allow(
        clippy::result_large_err,
        reason = "Admission refusal returns the owned original event unchanged"
    )]
    pub fn try_apply(
        &mut self,
        event: SessionEvent,
        budget: PreviewBudget,
    ) -> Result<(), PreviewAdmissionError> {
        if let Err(required) = self.check_preview_admission(&event, budget) {
            return Err(PreviewAdmissionError {
                event,
                required,
                budget,
            });
        }
        self.apply_with_preview_retention(event, true);
        Ok(())
    }

    fn preview_usage_after(&self, event: &SessionEvent) -> PreviewUsage {
        let mut scratch = Self {
            streaming: self.streaming.clone(),
            suspended_streams: self.suspended_streams.clone(),
            streaming_hidden: self.streaming_hidden,
            next_observation_sequence: self.next_observation_sequence,
            ..Self::default()
        };
        scratch.apply_with_preview_retention(event.clone(), true);
        scratch.preview_usage()
    }
}

fn preview_payload_bytes(draft: &StreamingMessage) -> usize {
    draft
        .blocks
        .values()
        .map(ContentBlock::payload_bytes)
        .fold(0, usize::saturating_add)
}

#[cfg(test)]
mod tests;
