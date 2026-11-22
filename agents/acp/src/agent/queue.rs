//! Known-unsent input custody. This is not the runtime's output-event queue.
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

use octarium_agent_protocol::{
    AgentCommandError, AgentWake, QueueDispatchGate, QueueDispatchHold, Receipt,
};
use octarium_domain::{
    SessionId,
    session::{PromptImage, queue::QueuePauseReason},
};

pub(super) const INPUTS: usize = 16;
const BYTES: usize = 8 * 1024 * 1024;

pub(super) struct Pending {
    pub receipt: Receipt,
    pub text: String,
    pub images: Vec<PromptImage>,
    pub revision: u64,
    pub bytes: usize,
}

/// A cleared occurrence retains bounded payload identity and provenance while
/// Backend rebuilds the queue; it must identify the exact original receipt.
struct Cleared {
    receipt: Receipt,
    revision: u64,
    text: String,
    images: Vec<PromptImage>,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct Inputs {
    pending: VecDeque<Pending>,
    cleared: Vec<Cleared>,
    cleared_epoch: u64,
    epoch: Arc<AtomicU64>,
    bytes: usize,
    pub gate: QueueDispatchGate,
    holds: Arc<AtomicUsize>,
    wake: Option<AgentWake>,
    pub pause: Option<QueuePauseReason>,
}

impl Inputs {
    pub fn set_wake(&mut self, wake: Option<AgentWake>) {
        self.gate.set_wake(wake.clone());
        self.wake = wake;
    }

    pub fn hold(&self) -> QueueDispatchHold {
        self.holds.fetch_add(1, Ordering::AcqRel);
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let epoch = self.epoch.clone();
        let holds = self.holds.clone();
        let wake = self.wake.clone();
        QueueDispatchHold::new(move || {
            if holds.fetch_sub(1, Ordering::AcqRel) == 1 {
                epoch.fetch_add(1, Ordering::AcqRel);
            }
            if let Some(wake) = wake {
                wake();
            }
        })
    }

    pub fn announce(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    pub fn held(&self) -> bool {
        self.holds.load(Ordering::Acquire) != 0
    }
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn head(&self) -> Option<&Pending> {
        self.pending.front()
    }
    pub fn entries(&self) -> impl Iterator<Item = &Pending> {
        self.pending.iter()
    }
    pub fn captions(&self) -> Vec<String> {
        self.pending.iter().map(|p| p.text.clone()).collect()
    }

    pub fn push(
        &mut self,
        pending: Pending,
        original: Option<&Receipt>,
        session: &SessionId,
    ) -> Result<(), AgentCommandError> {
        if self.cleared_epoch != self.epoch.load(Ordering::Acquire) {
            self.cleared.clear();
        }
        let retained = self
            .cleared
            .iter()
            .filter(|p| Some(&p.receipt) != original)
            .fold(self.bytes, |bytes, p| bytes.saturating_add(p.bytes));
        if self.pending.len() >= INPUTS || retained.saturating_add(pending.bytes) > BYTES {
            return Err(AgentCommandError::Backpressure {
                session_id: session.clone(),
                capacity: INPUTS,
            });
        }
        if let Some(original) = original {
            self.cleared.retain(|p| &p.receipt != original);
        }
        self.bytes += pending.bytes;
        self.pending.push_back(pending);
        Ok(())
    }

    /// Only an accepted dispatch may remove the head. Refusal retains all bytes.
    pub fn dispatched(&mut self) -> Pending {
        let pending = self.pending.pop_front().expect("committed queue head");
        self.bytes -= pending.bytes;
        pending
    }

    pub fn clear(&mut self) -> Vec<String> {
        // One active Backend transaction holds dispatch across clear and replay.
        // A second clear replaces provenance only after the prior phase settles.
        self.cleared_epoch = self.epoch.load(Ordering::Acquire);
        self.cleared = self
            .pending
            .iter()
            .map(|p| Cleared {
                receipt: p.receipt.clone(),
                revision: p.revision,
                text: p.text.clone(),
                images: p.images.clone(),
                bytes: p.bytes,
            })
            .collect();
        self.bytes = 0;
        self.pending.drain(..).map(|p| p.text).collect()
    }

    pub fn replay_revision(
        &self,
        receipt: &Receipt,
        text: &str,
        images: &[PromptImage],
    ) -> Option<u64> {
        if self.cleared_epoch != self.epoch.load(Ordering::Acquire) {
            return None;
        }
        self.cleared
            .iter()
            .find(|p| &p.receipt == receipt && p.text.trim() == text.trim() && p.images == images)
            .map(|p| p.revision)
    }

    /// Explicit resume is the only operation allowed to rebind known-unsent
    /// items to a newly confirmed selection. It never retries an active prompt.
    pub fn resume(&mut self, revision: u64) {
        for pending in &mut self.pending {
            pending.revision = revision;
        }
        self.pause = None;
    }
}
