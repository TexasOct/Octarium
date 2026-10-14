use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::Instant;

use super::coordinator::{ClientPreferenceFinalizeOutcome, PersistenceFinalizeOutcome};

/// Owns the original writer independently of its shutdown acknowledgement.
/// Callers retain this state through terminal delivery and late cleanup.
pub(super) struct WriterRetirement {
    worker: Option<JoinHandle<()>>,
    reply: Option<Receiver<Result<u64, String>>>,
    acknowledged: Option<Result<u64, String>>,
    outcome: Option<PersistenceFinalizeOutcome>,
    deadline: Instant,
    revision: u64,
    name: &'static str,
}

impl WriterRetirement {
    pub(super) fn new(
        worker: Option<JoinHandle<()>>,
        reply: Option<Receiver<Result<u64, String>>>,
        acknowledged: Option<Result<u64, String>>,
        deadline: Instant,
        revision: u64,
        name: &'static str,
    ) -> Self {
        let outcome = acknowledged
            .as_ref()
            .and_then(|result| result.as_ref().err())
            .map(|error| PersistenceFinalizeOutcome::Failed {
                error: error.clone(),
            });
        Self {
            worker,
            reply,
            acknowledged,
            outcome,
            deadline,
            revision,
            name,
        }
    }

    pub(super) fn poll(&mut self) -> Option<PersistenceFinalizeOutcome> {
        // Expiry is checked even when a receipt is already available. A late
        // physical join is cleanup, never evidence of timely persistence.
        if self.outcome.is_none() && Instant::now() >= self.deadline {
            self.outcome = Some(PersistenceFinalizeOutcome::TimedOut);
        }
        if self.acknowledged.is_none() {
            self.acknowledged = match self.reply.as_ref().map(Receiver::try_recv) {
                Some(Ok(result)) => Some(result),
                Some(Err(TryRecvError::Empty)) => None,
                Some(Err(TryRecvError::Disconnected)) => Some(Err(format!(
                    "{} worker stopped without reporting shutdown",
                    self.name
                ))),
                None => Some(Err(format!("{} worker is unavailable", self.name))),
            };
            if self.acknowledged.is_some() {
                self.reply = None;
            }
        }
        if self.outcome.is_none() {
            match &self.acknowledged {
                Some(Err(error)) => {
                    self.outcome = Some(PersistenceFinalizeOutcome::Failed {
                        error: error.clone(),
                    })
                }
                Some(Ok(revision)) if *revision != self.revision => {
                    self.outcome = Some(PersistenceFinalizeOutcome::Failed {
                        error: format!(
                            "{} shutdown revision disagrees with admitted patches",
                            self.name
                        ),
                    });
                }
                _ => {}
            }
        }
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            let joined = self.worker.take().expect("finished original writer").join();
            if self.outcome.is_none() {
                self.outcome = if joined.is_err() {
                    Some(PersistenceFinalizeOutcome::Failed {
                        error: format!("{} worker panicked during shutdown", self.name),
                    })
                } else if Instant::now() >= self.deadline {
                    Some(PersistenceFinalizeOutcome::TimedOut)
                } else {
                    None
                };
            }
        }
        if self.outcome.is_none()
            && self.retirement_complete()
            && let Some(Ok(revision)) = self.acknowledged
        {
            self.outcome = Some(PersistenceFinalizeOutcome::Persisted { revision });
        }
        self.outcome.clone()
    }

    pub(super) fn retirement_complete(&self) -> bool {
        self.worker.is_none()
    }
}

/// Nonblocking finalization and physical retirement of the original metadata writer.
/// A terminal failure remains immutable; retain this owner until retirement completes.
pub struct PersistenceFinalization(pub(super) WriterRetirement);

impl PersistenceFinalization {
    pub fn poll(&mut self) -> Option<PersistenceFinalizeOutcome> {
        self.0.poll()
    }
    pub fn retirement_complete(&self) -> bool {
        self.0.retirement_complete()
    }
}

/// Nonblocking finalization and physical retirement of the original client writer.
/// Polling after a timeout collects cleanup without changing the terminal outcome.
pub struct ClientPreferenceFinalization(pub(super) WriterRetirement);

impl ClientPreferenceFinalization {
    pub fn poll(&mut self) -> Option<ClientPreferenceFinalizeOutcome> {
        self.0.poll().map(|outcome| match outcome {
            PersistenceFinalizeOutcome::Persisted { revision } => {
                ClientPreferenceFinalizeOutcome::Persisted { revision }
            }
            PersistenceFinalizeOutcome::Failed { error } => {
                ClientPreferenceFinalizeOutcome::Failed { error }
            }
            PersistenceFinalizeOutcome::TimedOut => ClientPreferenceFinalizeOutcome::TimedOut,
        })
    }
    pub fn retirement_complete(&self) -> bool {
        self.0.retirement_complete()
    }
}

#[cfg(test)]
mod tests;
