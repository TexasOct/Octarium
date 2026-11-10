//! Bounded adoption of genuine Backend observations; no runtime worker ownership.
use super::{DrainResult, Duration, EVENT_BUDGET, Instant, SessionController};
use crate::host::SessionHost;

impl<H: SessionHost + 'static> SessionController<H> {
    pub(crate) fn drain(&mut self) -> DrainResult {
        self.drain_with_budget(EVENT_BUDGET, Instant::now)
    }
    pub(super) fn drain_with_budget(
        &mut self,
        budget: Duration,
        now: impl Fn() -> Instant,
    ) -> DrainResult {
        #[cfg(test)]
        let measured = Instant::now();
        let draft_changed = self.drive_draft_persistence(now());
        let mut result = self.drain_backend(budget, &now);
        result.needs_frame |= draft_changed | self.drive_draft_persistence(now());
        // A retained observation may replace the lease a terminal close owns.
        // Adopt bounded lookahead before deciding whether to remove its panel.
        if result.deferred == 0 {
            result.needs_frame |= self.finalize_backend_closes();
        }
        result.next_retry = result
            .next_retry
            .into_iter()
            .chain(self.draft_retry())
            .min();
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
