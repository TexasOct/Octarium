//! UI compatibility path for the retained session state. Production behavior
//! lives in `minipi_backend::sessions`; only test render counters stay here.

pub(crate) use crate::sessions::{
    ClosePhase, CloseRequest, ComposerMode, RoutedEvent, StopDirective, WorkspaceSwitchCommit,
    WorkspaceSwitchError, WorkspaceSwitchPrepare,
};

use crate::domain::SessionSummary;
use std::ops::{Deref, DerefMut};

mod read;
pub(in crate::ui::sessions) use read::TranscriptRead;
mod observation;
pub(in crate::ui::sessions) use observation::TypedObservation;

#[derive(Debug)]
pub(crate) struct SessionResource {
    state: crate::sessions::SessionResource,
    typed_observation: Option<TypedObservation>,
    typed_close_phase: Option<ClosePhase>,
    #[cfg(test)]
    performance: std::rc::Rc<crate::ui::test_support::performance::PerformanceCounters>,
}

impl SessionResource {
    pub(in crate::ui::sessions) fn transcript_read(&self) -> TranscriptRead<'_> {
        TranscriptRead::from_legacy(&self.state)
    }

    pub(crate) fn new(summary: SessionSummary) -> Self {
        Self {
            state: crate::sessions::SessionResource::new(summary),
            typed_observation: None,
            typed_close_phase: None,
            #[cfg(test)]
            performance: std::rc::Rc::default(),
        }
    }

    pub(crate) fn close_phase(&self) -> ClosePhase {
        self.typed_close_phase
            .unwrap_or_else(|| self.state.close_phase())
    }

    /// Local close presentation; this schedules no execution or release.
    pub(in crate::ui::sessions) fn present_backend_close(&mut self, phase: ClosePhase) {
        self.typed_close_phase = Some(phase);
    }

    #[cfg(test)]
    pub(crate) fn performance(
        &self,
    ) -> std::rc::Rc<crate::ui::test_support::performance::PerformanceCounters> {
        self.performance.clone()
    }
}

impl Deref for SessionResource {
    type Target = crate::sessions::SessionResource;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

impl DerefMut for SessionResource {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.state
    }
}

#[cfg(test)]
pub(in crate::ui) use crate::ui::test_support::performance::RenderSample;
