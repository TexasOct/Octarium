//! Single-job parser reply control for deterministic retained-owner tests only.
use super::{ScopeDocument, mpsc};
use std::{
    future::{Future, poll_fn},
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Waker},
};

type Reply = Result<Option<Arc<ScopeDocument>>, String>;
pub(super) type ReplyFuture = std::pin::Pin<Box<dyn Future<Output = Reply>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReplyJob {
    pub owner: PathBuf,
    pub incarnation: u64,
    pub revision: u64,
    pub syntax_revision: u64,
    pub source: String,
}

#[derive(Default)]
struct Mailbox {
    receiver: Option<mpsc::Receiver<Reply>>,
    result: Option<Reply>,
    waiter: Option<Waker>,
    resolved: bool,
}

impl Mailbox {
    fn receive(&mut self) {
        if self.result.is_some() || self.resolved {
            return;
        }
        let Some(receiver) = &self.receiver else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                self.result = Some(result);
                self.receiver = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.result = Some(Err("Syntax parser worker disconnected".into()));
                self.receiver = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
}

#[derive(Default)]
struct Shared {
    job: Mutex<Option<ReplyJob>>,
    ready: AtomicBool,
    posted: AtomicBool,
    mailbox: Mutex<Mailbox>,
}

// A pending future must not form Shared -> Waker -> Future -> Shared cycles.
// Cancellation drops the actual receiver and waiter instead of inventing a reply.
struct AwaitCleanup(Weak<Shared>);
impl Drop for AwaitCleanup {
    fn drop(&mut self) {
        if let Some(shared) = self.0.upgrade() {
            let mut mailbox = shared.mailbox.lock().unwrap();
            mailbox.waiter = None;
            mailbox.receiver = None;
            mailbox.result = None;
        }
    }
}

/// Owns the only release sender. Drop/disconnect unblocks the parser on panic.
pub(crate) struct ReplyGate {
    release: Option<mpsc::Sender<()>>,
    shared: Arc<Shared>,
}

pub(super) struct PendingGate {
    pub expected: ReplyJob,
    release: mpsc::Receiver<()>,
    shared: Arc<Shared>,
}

impl ReplyGate {
    pub(super) fn new(expected: ReplyJob) -> (Self, PendingGate) {
        let (sender, receiver) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        (
            Self {
                release: Some(sender),
                shared: shared.clone(),
            },
            PendingGate {
                expected,
                release: receiver,
                shared,
            },
        )
    }

    pub(crate) fn job(&self) -> Option<ReplyJob> {
        self.shared.job.lock().unwrap().clone()
    }
    pub(crate) fn ready(&self) -> bool {
        self.shared.ready.load(Ordering::Acquire)
    }
    pub(crate) fn posted(&self) -> bool {
        self.shared.posted.load(Ordering::Acquire)
    }
    pub(crate) fn resolved(&self) -> bool {
        self.shared.mailbox.lock().unwrap().resolved
    }
    pub(crate) fn release(&mut self) {
        if let Some(sender) = self.release.take() {
            let _ = sender.send(());
        }
    }
    /// Forward only an actual posted result, from the fixture scheduler thread.
    pub(crate) fn deliver_reply(&self) {
        let waiter = {
            let mut mailbox = self.shared.mailbox.lock().unwrap();
            mailbox.receive();
            if mailbox.result.is_some() {
                mailbox.waiter.take()
            } else {
                None
            }
        };
        if let Some(waiter) = waiter {
            waiter.wake();
        }
    }
}

impl PendingGate {
    pub(super) fn matches(&self, job: &ReplyJob) -> bool {
        job.owner == self.expected.owner
            && job.incarnation == self.expected.incarnation
            && job.revision > self.expected.revision
            && job.syntax_revision == self.expected.syntax_revision
            && job.source == self.expected.source
    }
    pub(super) fn await_reply(
        &self,
        job: ReplyJob,
        receiver: mpsc::Receiver<Reply>,
    ) -> impl Future<Output = Reply> + 'static {
        *self.shared.job.lock().unwrap() = Some(job);
        self.shared.mailbox.lock().unwrap().receiver = Some(receiver);
        let cleanup = AwaitCleanup(Arc::downgrade(&self.shared));
        poll_fn(move |cx| {
            let Some(shared) = cleanup.0.upgrade() else {
                return Poll::Ready(Err("Syntax parser worker disconnected".into()));
            };
            let mut mailbox = shared.mailbox.lock().unwrap();
            mailbox.receive();
            if let Some(result) = mailbox.result.take() {
                mailbox.resolved = true;
                mailbox.waiter = None;
                Poll::Ready(result)
            } else {
                mailbox.waiter = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }
    /// Only the parser OS thread calls this, after successful parsing and locks.
    pub(super) fn hold_success(&self, result: &Reply) {
        if matches!(result, Ok(Some(_))) {
            self.shared.ready.store(true, Ordering::Release);
            let _ = self.release.recv();
        }
    }
    pub(super) fn mark_posted(&self) {
        self.shared.posted.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{task::Context, time::Duration};

    fn job() -> ReplyJob {
        ReplyJob {
            owner: "/test/file.rs".into(),
            incarnation: 1,
            revision: 1,
            syntax_revision: 1,
            source: "fn main() {}\n".into(),
        }
    }

    #[test]
    fn cancelled_await_drops_real_receiver_and_waiter_without_reference_cycle() {
        let (mut control, pending) = ReplyGate::new(job());
        assert!(control.job().is_none());
        assert!(!control.ready());
        assert!(!control.posted());
        control.release();
        let shared = Arc::downgrade(&control.shared);
        let (sender, receiver) = mpsc::channel();
        let mut future = Box::pin(pending.await_reply(job(), receiver));
        let waker = Waker::noop();
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(waker))
                .is_pending()
        );
        assert!(control.shared.mailbox.lock().unwrap().waiter.is_some());
        drop(future);
        let mailbox = control.shared.mailbox.lock().unwrap();
        assert!(mailbox.receiver.is_none() && mailbox.waiter.is_none());
        drop(mailbox);
        drop(sender);
        drop(control);
        drop(pending);
        assert!(shared.upgrade().is_none());
    }

    #[test]
    fn actual_reply_channel_disconnect_resolves_original_error_and_cleans_waiter() {
        let (control, pending) = ReplyGate::new(job());
        let (sender, receiver) = mpsc::channel();
        let mut future = Box::pin(pending.await_reply(job(), receiver));
        let waker = Waker::noop();
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(waker))
                .is_pending()
        );
        drop(sender);
        control.deliver_reply();
        let Poll::Ready(Err(error)) = future.as_mut().poll(&mut Context::from_waker(waker)) else {
            panic!("actual disconnected reply must terminate");
        };
        assert_eq!(error, "Syntax parser worker disconnected");
        assert!(control.resolved());
        let mailbox = control.shared.mailbox.lock().unwrap();
        assert!(mailbox.receiver.is_none() && mailbox.waiter.is_none());
    }

    #[test]
    fn dropping_unique_release_control_unblocks_thread_after_actual_successful_parse() {
        let (control, pending) = ReplyGate::new(job());
        let (parsed, received) = mpsc::channel();
        let (finished, completion) = mpsc::channel();
        std::thread::spawn(move || {
            let registry = minipi_syntax::ResourceRegistry::bundled().unwrap();
            let parsed_document = minipi_syntax::parsing::parse(
                gpui_kit::base::input::Rope::from("fn main() {}\n"),
                "source.rust".into(),
                registry.snapshot(),
                None,
                || true,
            )
            .unwrap()
            .unwrap();
            let result = Ok(Some(parsed_document.display.clone()));
            parsed.send(()).unwrap();
            pending.hold_success(&result);
            finished.send(()).unwrap();
        });
        received.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(control); // Sender disconnect, even if it precedes the wait syscall.
        completion.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}
