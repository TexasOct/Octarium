//! Bounded adoption of genuine Backend observations; no runtime worker ownership.
use super::{AppContext, DrainResult, Duration, EVENT_BUDGET, Instant, SessionController};

impl SessionController {
    pub(crate) fn drain<C: AppContext>(&mut self, cx: &mut C) -> DrainResult {
        self.drain_with_budget(EVENT_BUDGET, Instant::now, cx)
    }
    pub(super) fn drain_with_budget<C: AppContext>(
        &mut self,
        budget: Duration,
        now: impl Fn() -> Instant,
        cx: &mut C,
    ) -> DrainResult {
        #[cfg(test)]
        let measured = Instant::now();
        let result = self.drain_backend(budget, now, cx);
        #[cfg(test)]
        {
            self.performance
                .batches
                .push((result.processed, measured.elapsed()));
            self.performance.peak_queue = self
                .performance
                .peak_queue
                .max(result.deferred + result.processed);
        }
        result
    }
}
