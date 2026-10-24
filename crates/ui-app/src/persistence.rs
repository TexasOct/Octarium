//! Application-owned paired writer delivery and physical retirement.
use std::time::{Duration, Instant};

pub const CLOSE_FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WriterOutcome {
    Persisted { revision: u64 },
    Failed { error: String },
    TimedOut,
}

/// Desktop adapts the original finalizer; polling must retain terminal failure
/// while continuing to join its original worker.
pub trait WriterFinalization: Send + 'static {
    fn poll(&mut self) -> Option<WriterOutcome>;
    fn retirement_complete(&self) -> bool;
}

pub trait CloseWriter: Send + 'static {
    type Finalization: WriterFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization;
}

/// Consumes the original native writer pair. Terminal delivery and detached
/// physical retirement follow retire_close_writers with this exact deadline.
pub trait PairedCloseWriters: Send + 'static {
    fn retire_until(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: Instant,
    ) -> std::sync::mpsc::Receiver<CloseFlushOutcome>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CloseFlushOutcome {
    Persisted { revision: u64 },
    Failed { reason: String },
}

fn result(outcome: WriterOutcome, name: &str) -> Result<u64, String> {
    match outcome {
        WriterOutcome::Persisted { revision } => Ok(revision),
        WriterOutcome::Failed { error } => Err(error),
        WriterOutcome::TimedOut => Err(format!(
            "timed out after {} seconds waiting for {name} shutdown",
            CLOSE_FLUSH_TIMEOUT.as_secs()
        )),
    }
}

fn combine(preference: Result<(), String>, metadata: CloseFlushOutcome) -> CloseFlushOutcome {
    match preference {
        Ok(()) => metadata,
        Err(mut reason) => {
            if let CloseFlushOutcome::Failed {
                reason: metadata_reason,
            } = metadata
            {
                reason.push_str("; ");
                reason.push_str(&metadata_reason);
            }
            CloseFlushOutcome::Failed { reason }
        }
    }
}

/// Both consuming transfers receive the same captured absolute deadline.
pub fn retire_close_writers<P: CloseWriter, M: CloseWriter>(
    executor: gpui_kit::BackgroundExecutor,
    preferences: Option<P>,
    metadata: M,
    deadline: Instant,
) -> std::sync::mpsc::Receiver<CloseFlushOutcome> {
    let mut preferences = preferences.map(|writer| writer.begin_finalization(deadline));
    let mut metadata = metadata.begin_finalization(deadline);
    spawn_writer_retirement(executor, move || {
        let preference = match preferences.as_mut() {
            Some(writer) => writer
                .poll()
                .map(|outcome| result(outcome, "client preference").map(|_| ())),
            None => Some(Ok(())),
        };
        let snapshot = metadata
            .poll()
            .map(|outcome| match result(outcome, "GUI metadata") {
                Ok(revision) => CloseFlushOutcome::Persisted { revision },
                Err(reason) => CloseFlushOutcome::Failed { reason },
            });
        let outcome = preference
            .zip(snapshot)
            .map(|(preference, snapshot)| combine(preference, snapshot));
        let retired = metadata.retirement_complete()
            && preferences
                .as_ref()
                .is_none_or(WriterFinalization::retirement_complete);
        (outcome, retired)
    })
}

fn spawn_writer_retirement(
    executor: gpui_kit::BackgroundExecutor,
    mut poll: impl FnMut() -> (Option<CloseFlushOutcome>, bool) + Send + 'static,
) -> std::sync::mpsc::Receiver<CloseFlushOutcome> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let owned_executor = executor.clone();
    executor
        .spawn(async move {
            let mut delivery = Some(sender);
            loop {
                let (outcome, retired) = poll();
                if let Some(outcome) = outcome
                    && let Some(sender) = delivery.take()
                {
                    let _ = sender.send(outcome);
                }
                if retired && delivery.is_none() {
                    break;
                }
                owned_executor.timer(Duration::from_millis(2)).await;
            }
        })
        .detach();
    receiver
}

#[cfg(test)]
fn finalize_close_writers(
    timeout: Duration,
    preferences: impl FnOnce(Instant) -> Result<(), String>,
    metadata: impl FnOnce(Instant) -> CloseFlushOutcome,
) -> CloseFlushOutcome {
    let deadline = Instant::now() + timeout;
    let preference_result = preferences(deadline);
    combine(preference_result, metadata(deadline))
}

#[cfg(test)]
mod tests;
