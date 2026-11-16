//! Bounded S1 fresh-observation canary. NSH does not expose command-application
//! watermarks; post-request matching feedback is NOT an applied-command ACK.
use std::time::Duration;

const SETTLE: Duration = Duration::from_millis(250);
const STEP_TIMEOUT: Duration = Duration::from_secs(15);
const RUN_TIMEOUT: Duration = Duration::from_secs(600);
const STEPS_PER_LEG: usize = 8;
const WARMUPS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub(super) struct Geometry {
    pub offset: f32,
    pub content: f32,
    pub viewport: f32,
    pub width: f32,
}

impl Geometry {
    fn valid(self) -> bool {
        [self.offset, self.content, self.viewport, self.width]
            .into_iter()
            .all(f32::is_finite)
            && self.content > 0.0
            && self.viewport > 0.0
            && self.width > 0.0
    }

    fn max_offset(self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }

    fn same_size(self, other: Self) -> bool {
        (self.content - other.content).abs() <= 1.0
            && (self.viewport - other.viewport).abs() <= 1.0
            && (self.width - other.width).abs() <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Wait,
    Scroll(f32),
    Cycle { index: usize, warmup: bool },
    Complete,
    Fail(&'static str),
}

pub(super) struct Driver {
    cycles: usize,
    latest: Option<Geometry>,
    fixed: Option<Geometry>,
    layout: Option<Geometry>,
    fixed_layout: Option<Geometry>,
    layout_changed_at: Duration,
    changed_at: Duration,
    received: u64,
    pending: Option<(f32, u64, Duration)>,
    corrections: usize,
    step: usize,
    cycle: usize,
    after_sample: bool,
    done: bool,
    pub commands: u64,
    pub matched_observations: u64,
}

impl Driver {
    pub fn new(cycles: usize) -> Self {
        Self {
            cycles,
            latest: None,
            fixed: None,
            layout: None,
            fixed_layout: None,
            layout_changed_at: Duration::ZERO,
            changed_at: Duration::ZERO,
            received: 0,
            pending: None,
            corrections: 0,
            step: 0,
            cycle: 0,
            after_sample: false,
            done: false,
            commands: 0,
            matched_observations: 0,
        }
    }

    /// Engine commit geometry is distinct from native feedback. It invalidates
    /// settling/frozen layout, but never increments the native feedback sequence.
    pub fn observe_layout(&mut self, geometry: Geometry, now: Duration) {
        if self.done {
            return;
        }
        if self.layout != Some(geometry) {
            self.layout_changed_at = now;
        }
        self.layout = Some(geometry);
        if self.latest.is_none() && geometry.valid() {
            self.latest = Some(geometry);
            self.changed_at = now;
        }
    }

    pub fn geometry(&self) -> Option<Geometry> {
        self.latest
    }

    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({
            "latest": self.latest, "fixed": self.fixed, "received": self.received,
            "layout": self.layout, "fixed_layout": self.fixed_layout,
            "pending": self.pending.map(|(target, before, _)| (target, before)),
            "step": self.step, "cycle": self.cycle,
        })
    }

    pub fn observe(&mut self, geometry: Geometry, now: Duration) {
        if self.done {
            return;
        }
        self.received += 1;
        if self.latest != Some(geometry) {
            self.changed_at = now;
        }
        self.latest = Some(geometry);
    }

    pub fn tick(&mut self, now: Duration) -> Action {
        if self.done {
            return Action::Wait;
        }
        if now >= RUN_TIMEOUT {
            return self.fail("run deadline exceeded");
        }
        let Some(latest) = self.latest else {
            return if now >= STEP_TIMEOUT {
                self.fail("no native scroll geometry")
            } else {
                Action::Wait
            };
        };
        if !latest.valid() {
            return self.fail("invalid native scroll geometry");
        }
        if self.layout.is_some_and(|layout| !layout.valid()) {
            return self.fail("invalid engine layout geometry");
        }
        if self.cycle >= WARMUPS {
            if let (Some(fixed), Some(layout)) = (self.fixed_layout, self.layout) {
                if !fixed.same_size(layout) {
                    return self.fail("measured engine layout geometry changed");
                }
            } else {
                self.fixed_layout = self.layout;
            }
        }
        // watch_scroll can initially expose the engine's provisional layout.
        // Ask the native scroll for its actual geometry before freezing sizes.
        if self.received == 0 {
            if let Some((_, _, sent)) = self.pending {
                return if now.saturating_sub(sent) >= STEP_TIMEOUT {
                    self.fail("matching native scroll observation timed out")
                } else {
                    Action::Wait
                };
            }
            self.pending = Some((0.0, 0, now));
            self.commands += 1;
            return Action::Scroll(0.0);
        }
        if let Some(fixed) = self.fixed {
            if latest.max_offset() <= 1.0
                || self.layout.is_some_and(|layout| layout.max_offset() <= 1.0)
            {
                return self.fail("fixture has no positive scroll range");
            }
            let viewport_changed = (fixed.viewport - latest.viewport).abs() > 1.0
                || (fixed.width - latest.width).abs() > 1.0;
            if viewport_changed || (self.cycle >= WARMUPS && !fixed.same_size(latest)) {
                return self.fail("fixed fixture geometry changed (resize or pending layout)");
            }
            // Native text sizing can refine the engine's initial estimates as
            // the warm-up traverses the content. Only measured cycles freeze it.
            if self.cycle < WARMUPS {
                self.fixed = Some(latest);
            }
        } else {
            if now.saturating_sub(self.changed_at.max(self.layout_changed_at)) < SETTLE {
                return Action::Wait;
            }
            if latest.max_offset() <= 1.0 {
                return self.fail("fixture has no positive scroll range");
            }
            self.fixed = Some(latest);
        }
        if let Some((target, before, sent)) = self.pending {
            if now.saturating_sub(sent) >= STEP_TIMEOUT {
                return self.fail("matching native scroll observation timed out");
            }
            if now.saturating_sub(self.changed_at.max(self.layout_changed_at).max(sent)) < SETTLE {
                return Action::Wait;
            }
            if self.received <= before {
                return Action::Wait;
            }
            let reachable_target = target.min(latest.max_offset());
            if (latest.offset - reachable_target).abs() > 1.0 {
                // Native text can refine heights/compensate offsets during the
                // warm-up. Retry the current fraction, bounded per step and run.
                if self.cycle < WARMUPS && self.corrections < 4 {
                    self.corrections += 1;
                    let target = self.target(latest);
                    self.pending = Some((target, self.received, now));
                    self.commands += 1;
                    return Action::Scroll(target);
                }
                return Action::Wait;
            }
            self.pending = None;
            self.corrections = 0;
            self.matched_observations += 1;
            self.step += 1;
            if self.step > STEPS_PER_LEG * 2 {
                self.after_sample = true;
                return Action::Cycle {
                    index: self.cycle,
                    warmup: self.cycle < WARMUPS,
                };
            }
        }
        if self.after_sample {
            // A new native/layout observation after the sample invalidates the
            // stable window, including between the last Cycle and Complete.
            if now.saturating_sub(self.changed_at.max(self.layout_changed_at)) < SETTLE {
                return Action::Wait;
            }
            if latest.offset.abs() > 1.0
                || self.layout.is_some_and(|layout| layout.offset.abs() > 1.0)
            {
                return self.fail("cycle did not remain at the final top target");
            }
            self.after_sample = false;
            self.cycle += 1;
            self.step = 0;
            if self.cycle >= self.cycles + WARMUPS {
                self.done = true;
                return Action::Complete;
            }
        }
        let target = self.target(latest);
        self.pending = Some((target, self.received, now));
        self.commands += 1;
        Action::Scroll(target)
    }

    fn target(&self, geometry: Geometry) -> f32 {
        let fraction = if self.step <= STEPS_PER_LEG {
            self.step as f32 / STEPS_PER_LEG as f32
        } else {
            (STEPS_PER_LEG * 2 - self.step) as f32 / STEPS_PER_LEG as f32
        };
        geometry.max_offset() * fraction
    }

    fn fail(&mut self, reason: &'static str) -> Action {
        self.done = true;
        Action::Fail(reason)
    }
}

#[cfg(test)]
mod tests;
