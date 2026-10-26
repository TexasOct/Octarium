use std::{task::Context, time::Duration};

use super::*;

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
        let registry = crate::ResourceRegistry::bundled().unwrap();
        let parsed_document = crate::parsing::parse(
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
