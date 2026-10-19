use std::time::{Duration, Instant};

/// Test-only per-session observations and timing samples. Active renders are
/// read through the retained resource's metric in both build modes.
#[derive(Debug, Default)]
pub struct PerformanceCounters {
    pub notifications: std::cell::Cell<usize>,
    pub active_renders: std::cell::Cell<usize>,
    pub inactive_renders: std::cell::Cell<usize>,
    pub scroller_updates: std::cell::Cell<usize>,
    pub row_projections: std::cell::Cell<usize>,
    pub render_durations: std::cell::RefCell<Vec<Duration>>,
    pub row_durations: std::cell::RefCell<Vec<Duration>>,
}

pub struct RenderSample {
    counters: std::rc::Rc<PerformanceCounters>,
    started: Instant,
}

impl RenderSample {
    pub fn new(counters: std::rc::Rc<PerformanceCounters>) -> Self {
        Self {
            counters,
            started: Instant::now(),
        }
    }
}

impl Drop for RenderSample {
    fn drop(&mut self) {
        self.counters
            .render_durations
            .borrow_mut()
            .push(self.started.elapsed());
    }
}
