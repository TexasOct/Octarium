use std::time::{Duration, Instant};

/// Test-only per-session observations. Production builds contain neither the
/// counters nor the sampling allocations.
#[cfg(test)]
#[derive(Debug, Default)]
pub(in crate::ui) struct PerformanceCounters {
    pub notifications: std::cell::Cell<usize>,
    pub active_renders: std::cell::Cell<usize>,
    pub inactive_renders: std::cell::Cell<usize>,
    pub scroller_updates: std::cell::Cell<usize>,
    pub row_projections: std::cell::Cell<usize>,
    pub render_durations: std::cell::RefCell<Vec<Duration>>,
    pub row_durations: std::cell::RefCell<Vec<Duration>>,
}

#[cfg(test)]
pub(in crate::ui) struct RenderSample {
    counters: std::rc::Rc<PerformanceCounters>,
    started: Instant,
}

#[cfg(test)]
impl RenderSample {
    pub(in crate::ui) fn new(counters: std::rc::Rc<PerformanceCounters>) -> Self {
        Self {
            counters,
            started: Instant::now(),
        }
    }
}

#[cfg(test)]
impl Drop for RenderSample {
    fn drop(&mut self) {
        self.counters
            .render_durations
            .borrow_mut()
            .push(self.started.elapsed());
    }
}
