use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, TryRecvError, TrySendError},
    },
    time::{Duration, Instant},
};

use super::EventQueue;

#[test]
fn delivers_in_order_and_reports_full_and_empty() {
    let queue = EventQueue::new(2);
    assert!(queue.try_send(1).is_ok());
    assert!(queue.try_send(2).is_ok());
    assert!(matches!(queue.try_send(3), Err(TrySendError::Full(3))));
    assert_eq!(queue.try_recv(), Ok(1));
    assert_eq!(queue.try_recv(), Ok(2));
    assert_eq!(queue.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn blocked_producer_is_released_by_a_pop_without_a_retry_interval() {
    let queue = Arc::new(EventQueue::new(1));
    queue.try_send(1).expect("first item fits");
    let (done_tx, done_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer = std::thread::spawn(move || {
        let accepted = producer_queue.send_blocking(2, |_| false).is_ok();
        done_tx.send(accepted).expect("test observer");
    });

    // Full queue parks the producer instead of letting it spin.
    std::thread::sleep(Duration::from_millis(30));
    assert!(
        done_rx.try_recv().is_err(),
        "a producer must wait while the queue is full"
    );

    assert_eq!(queue.try_recv(), Ok(1));
    let popped_at = Instant::now();
    assert!(done_rx.recv_timeout(Duration::from_secs(1)).unwrap());
    // Bound test completion without imposing an OS scheduling latency target.
    assert!(
        popped_at.elapsed() < Duration::from_secs(1),
        "producer release took {:?}",
        popped_at.elapsed()
    );
    producer.join().unwrap();
    assert_eq!(queue.try_recv(), Ok(2));
}

#[test]
fn blocked_producer_abandons_when_reaped_and_woken() {
    let queue = Arc::new(EventQueue::new(1));
    queue.try_send(1).expect("first item fits");
    let reaped = Arc::new(AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer_reaped = Arc::clone(&reaped);
    let producer = std::thread::spawn(move || {
        let abandoned = producer_queue
            .send_blocking(2, |_| producer_reaped.load(Ordering::Acquire))
            .is_err();
        done_tx.send(abandoned).expect("test observer");
    });

    std::thread::sleep(Duration::from_millis(20));
    assert!(done_rx.try_recv().is_err());
    // Reaping alone is not enough: the waiter must also be released, which is
    // what the process worker does before its reader observes the flag.
    reaped.store(true, Ordering::Release);
    queue.wake_producers();
    assert!(
        done_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        "a reaped generation must abandon its undeliverable tail"
    );
    producer.join().unwrap();
    assert_eq!(queue.try_recv(), Ok(1), "the queued item stays queued");
}

#[test]
fn reap_notification_cannot_pass_an_in_progress_abort_check() {
    let queue = Arc::new(EventQueue::new(1));
    queue.try_send(1).unwrap();
    let reaped = Arc::new(AtomicBool::new(false));
    let (checked_tx, checked_rx) = mpsc::channel();
    let (continue_tx, continue_rx) = mpsc::channel();
    let (sent_tx, sent_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer_reaped = Arc::clone(&reaped);
    let producer = std::thread::spawn(move || {
        let mut first = true;
        let result = producer_queue.send_blocking(2, |_| {
            let observed = producer_reaped.load(Ordering::Acquire);
            if first {
                first = false;
                checked_tx.send(()).unwrap();
                continue_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            observed
        });
        sent_tx.send(result.is_err()).unwrap();
    });
    checked_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    let (notified_tx, notified_rx) = mpsc::channel();
    let notifier_queue = Arc::clone(&queue);
    let notifier = std::thread::spawn(move || {
        reaped.store(true, Ordering::Release);
        notifier_queue.wake_producers();
        notified_tx.send(()).unwrap();
    });
    // The predicate holds the queue lock after observing false. Notification
    // must wait for Condvar::wait to atomically release that lock.
    let early = notified_rx.recv_timeout(Duration::from_millis(50)).is_ok();
    continue_tx.send(()).unwrap();
    assert!(!early, "notification passed the stale abort check");
    assert!(sent_rx.recv_timeout(Duration::from_secs(1)).unwrap());
    producer.join().unwrap();
    notifier.join().unwrap();
}

#[test]
fn close_refuses_producers_and_preserves_buffered_events() {
    let queue = EventQueue::new(4);
    queue.try_send(1).expect("first item fits");
    queue.close();
    // Buffered items remain observable before the consumer sees disconnection.
    assert_eq!(queue.try_recv(), Ok(1));
    assert!(matches!(
        queue.try_send(2),
        Err(TrySendError::Disconnected(2))
    ));
    assert!(matches!(queue.try_recv(), Err(TryRecvError::Disconnected)));
}
