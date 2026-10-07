//! UI compatibility path for the retained session state. Production behavior
//! lives in `crate::sessions::resource`; only test render counters stay here.

pub(crate) use crate::sessions::resource::{
    ClosePhase, CloseRequest, ComposerMode, RoutedEvent, StopDirective, WorkspaceSwitchCommit,
    WorkspaceSwitchError, WorkspaceSwitchPrepare,
};
#[cfg(test)]
pub(crate) use crate::sessions::resource::{
    CloseProgress, CloseStateError, DEFAULT_STOP_GRACE, EventRejection, RuntimeAttachError,
    ScrollAnchor,
};

use crate::domain::SessionSummary;
use std::ops::{Deref, DerefMut};

#[derive(Debug)]
pub(crate) struct SessionResource {
    state: crate::sessions::resource::SessionResource,
    #[cfg(test)]
    performance: std::rc::Rc<crate::ui::test_support::performance::PerformanceCounters>,
}

impl SessionResource {
    pub(crate) fn new(summary: SessionSummary) -> Self {
        Self {
            state: crate::sessions::resource::SessionResource::new(summary),
            #[cfg(test)]
            performance: std::rc::Rc::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn performance(
        &self,
    ) -> std::rc::Rc<crate::ui::test_support::performance::PerformanceCounters> {
        self.performance.clone()
    }

    #[cfg(test)]
    pub(crate) fn with_stop_grace(mut self, grace: std::time::Duration) -> Self {
        self.state = self.state.with_stop_grace(grace);
        self
    }
}

impl Deref for SessionResource {
    type Target = crate::sessions::resource::SessionResource;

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

#[cfg(test)]
mod tests;
