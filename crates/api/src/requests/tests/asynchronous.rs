//! Event-driven observation of the original immutable completion.
use std::{
    future::Future as _,
    task::{Context, Poll, Wake as TaskWake, Waker},
};

use super::*;

#[derive(Default)]
struct Signal(AtomicUsize);
impl TaskWake for Signal {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn completion_future_registers_once_and_wakes_the_current_task() {
    let (handle, completion) = request();
    let first = Arc::new(Signal::default());
    let second = Arc::new(Signal::default());
    let first_waker = Waker::from(first.clone());
    let second_waker = Waker::from(second.clone());
    let mut future = std::pin::pin!(handle.completed());
    assert!(
        future
            .as_mut()
            .poll(&mut Context::from_waker(&first_waker))
            .is_pending()
    );
    assert!(
        future
            .as_mut()
            .poll(&mut Context::from_waker(&second_waker))
            .is_pending()
    );
    assert_eq!(handle.shared.state.lock().unwrap().wakes.len(), 1);
    completion.begin_execution().unwrap();
    completion.complete(Ok(7)).unwrap();
    assert_eq!(first.0.load(Ordering::SeqCst), 0);
    assert_eq!(second.0.load(Ordering::SeqCst), 1);
    assert!(matches!(
        future
            .as_mut()
            .poll(&mut Context::from_waker(&second_waker)),
        Poll::Ready(Ok(7))
    ));
}

#[test]
fn dropping_async_observer_never_cancels_the_original_operation_or_retains_its_task() {
    let (handle, completion) = request();
    let signal = Arc::new(Signal::default());
    let waker = Waker::from(signal.clone());
    {
        let mut future = std::pin::pin!(handle.completed());
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
    }
    assert_eq!(
        Arc::strong_count(&signal),
        2,
        "only the test and its waker retain the task"
    );
    assert!(completion.begin_execution().unwrap());
    completion.complete(Ok(9)).unwrap();
    assert_eq!(signal.0.load(Ordering::SeqCst), 0);
    let mut future = std::pin::pin!(handle.completed());
    assert!(matches!(
        future.as_mut().poll(&mut Context::from_waker(&waker)),
        Poll::Ready(Ok(9))
    ));
}
