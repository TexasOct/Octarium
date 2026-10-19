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
mod persistence_deadline_tests {
    use super::{CloseFlushOutcome, finalize_close_writers, spawn_writer_retirement};
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    struct RetirementWindow;

    impl gpui_kit::Render for RetirementWindow {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            gpui_kit::div()
        }
    }

    #[gpui_kit::test]
    fn detached_cleanup_joins_both_real_threads_after_window_and_delivery_disappear(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        for drop_delivery in [false, true] {
            let (root, visual) = cx.add_window_view(|_, _| RetirementWindow);
            let weak = root.downgrade();
            let executor = visual.background_executor.clone();
            let mut releases = Vec::new();
            let mut workers = Vec::new();
            for _ in 0..2 {
                let (release, held) = mpsc::channel();
                let (reply, acknowledgement) = mpsc::channel();
                workers.push(Some(std::thread::spawn(move || {
                    reply.send(()).unwrap();
                    held.recv().unwrap();
                })));
                acknowledgement
                    .recv_timeout(Duration::from_secs(1))
                    .unwrap();
                releases.push(release);
            }
            let (joined, proof) = mpsc::channel();
            let mut joined = Some(joined);
            let outcome = spawn_writer_retirement(executor.clone(), move || {
                for worker in &mut workers {
                    if worker
                        .as_ref()
                        .is_some_and(std::thread::JoinHandle::is_finished)
                    {
                        worker.take().unwrap().join().unwrap();
                    }
                }
                let retired = workers.iter().all(Option::is_none);
                if retired && let Some(joined) = joined.take() {
                    joined.send(()).unwrap();
                }
                (
                    Some(CloseFlushOutcome::Failed {
                        reason: "original deadline expired".into(),
                    }),
                    retired,
                )
            });
            // Removal follows the same policy as a failed native close. Its
            // weak delivery target is gone while both actual threads remain held.
            visual.update(|window, _| window.remove_window());
            drop(root);
            visual.run_until_parked();
            assert!(weak.upgrade().is_none());
            if !drop_delivery {
                assert_eq!(
                    outcome.try_recv().unwrap(),
                    CloseFlushOutcome::Failed {
                        reason: "original deadline expired".into()
                    }
                );
                assert!(
                    matches!(outcome.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
                    "terminal delivery closes after exactly one outcome while cleanup remains owned"
                );
            }
            drop(outcome);
            assert!(matches!(proof.try_recv(), Err(mpsc::TryRecvError::Empty)));
            // The application's remaining executor owner runs cleanup. No
            // view task or returned Task handle owns either original thread.
            drop(executor);
            for release in releases {
                release.send(()).unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                visual
                    .background_executor
                    .advance_clock(Duration::from_millis(2));
                visual.run_until_parked();
                if proof.try_recv().is_ok() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "detached task did not physically join both originals"
                );
                std::thread::yield_now();
            }
        }
    }

    #[test]
    fn two_blocked_writers_share_one_total_deadline_and_report_both_failures() {
        let (_sender, receiver) = mpsc::channel::<()>();
        let first_deadline = Cell::new(None);
        let started = Instant::now();
        let result = finalize_close_writers(
            Duration::from_millis(40),
            |deadline| {
                first_deadline.set(Some(deadline));
                assert!(
                    receiver
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_err()
                );
                Err("client timed out".into())
            },
            |deadline| {
                assert_eq!(Some(deadline), first_deadline.get());
                assert_eq!(
                    deadline.saturating_duration_since(Instant::now()),
                    Duration::ZERO
                );
                assert!(
                    receiver
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_err()
                );
                CloseFlushOutcome::Failed {
                    reason: "metadata timed out".into(),
                }
            },
        );
        assert_eq!(
            result,
            CloseFlushOutcome::Failed {
                reason: "client timed out; metadata timed out".into()
            }
        );
        assert!(started.elapsed() < Duration::from_millis(200));
    }
}
