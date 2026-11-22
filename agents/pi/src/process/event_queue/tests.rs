use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SendError, TryRecvError, TrySendError},
    },
    time::{Duration, Instant},
};

use super::{EventQueue, EventReceiver};

#[test]
fn delivers_in_order_and_reports_full_and_empty() {
    let queue = EventQueue::new(2, usize::MAX);
    assert!(queue.try_send(1, 1).is_ok());
    assert!(queue.try_send(2, 1).is_ok());
    assert!(matches!(queue.try_send(3, 1), Err(TrySendError::Full(3))));
    assert_eq!(queue.queued_bytes(), 2);
    assert_eq!(queue.try_recv(), Ok(1));
    assert_eq!(queue.queued_bytes(), 1);
    assert_eq!(queue.try_recv(), Ok(2));
    assert_eq!(queue.queued_bytes(), 0);
    assert_eq!(queue.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn count_and_byte_limits_are_independent() {
    // A full count refuses even when the byte budget is untouched.
    let count_limited = EventQueue::new(2, 1024);
    assert!(count_limited.try_send(1, 0).is_ok());
    assert!(count_limited.try_send(2, 0).is_ok());
    assert!(matches!(
        count_limited.try_send(3, 0),
        Err(TrySendError::Full(3))
    ));
    assert_eq!(count_limited.queued_bytes(), 0);

    // A charged item refuses while the count still has room, and the resident
    // charge may reach the byte budget exactly.
    let byte_limited = EventQueue::new(4, 10);
    assert!(byte_limited.try_send(1, 6).is_ok());
    assert!(matches!(
        byte_limited.try_send(2, 5),
        Err(TrySendError::Full(2))
    ));
    assert_eq!(byte_limited.queued_bytes(), 6);
    assert!(byte_limited.try_send(2, 4).is_ok());
    assert_eq!(byte_limited.queued_bytes(), 10);
    assert!(matches!(
        byte_limited.try_send(3, 1),
        Err(TrySendError::Full(3))
    ));

    // A pop debits exactly the admitted charge, so the byte budget reopens.
    assert_eq!(byte_limited.try_recv(), Ok(1));
    assert_eq!(byte_limited.queued_bytes(), 4);
    assert!(byte_limited.try_send(3, 6).is_ok());
    assert_eq!(byte_limited.queued_bytes(), 10);
    assert_eq!(byte_limited.try_recv(), Ok(2));
    assert_eq!(byte_limited.try_recv(), Ok(3));
    assert_eq!(byte_limited.queued_bytes(), 0);
}

#[test]
fn an_impossible_blocking_charge_returns_the_item_without_waiting() {
    let queue = Arc::new(EventQueue::new(4, 4));
    let (done_tx, done_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer = std::thread::spawn(move || {
        let result: Result<(), SendError<i32>> = producer_queue.send_blocking(9, 5, |_| false);
        done_tx.send(result).unwrap();
    });
    // No pop can ever free a charge larger than the whole byte budget, so a
    // wait here would never end. The original item must come back instead.
    let result = done_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("an impossible charge must not enter the wait");
    assert!(matches!(result, Err(SendError(9))));
    producer.join().unwrap();
    assert_eq!(queue.queued_bytes(), 0);
    assert_eq!(queue.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn blocked_producer_is_released_by_a_pop_without_a_retry_interval() {
    let queue = Arc::new(EventQueue::new(1, usize::MAX));
    queue.try_send(1, 1).expect("first item fits");
    let (done_tx, done_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer = std::thread::spawn(move || {
        let accepted = producer_queue.send_blocking(2, 1, |_| false).is_ok();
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
    let queue = Arc::new(EventQueue::new(1, usize::MAX));
    queue.try_send(1, 1).expect("first item fits");
    let reaped = Arc::new(AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer_reaped = Arc::clone(&reaped);
    let producer = std::thread::spawn(move || {
        let abandoned = producer_queue
            .send_blocking(2, 1, |_| producer_reaped.load(Ordering::Acquire))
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
    let queue = Arc::new(EventQueue::new(1, usize::MAX));
    queue.try_send(1, 1).unwrap();
    let reaped = Arc::new(AtomicBool::new(false));
    let (checked_tx, checked_rx) = mpsc::channel();
    let (continue_tx, continue_rx) = mpsc::channel();
    let (sent_tx, sent_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer_reaped = Arc::clone(&reaped);
    let producer = std::thread::spawn(move || {
        let mut first = true;
        let result = producer_queue.send_blocking(2, 1, |_| {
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
fn reaping_releases_a_producer_waiting_on_bytes_below_the_count_cap() {
    // One resident item spends the whole byte budget while the count limit
    // still has three free slots, so only the charge can park the producer.
    let queue = Arc::new(EventQueue::new(4, 8));
    queue.try_send(1, 8).expect("byte budget is full");
    let reaped = Arc::new(AtomicBool::new(false));
    let (checked_tx, checked_rx) = mpsc::channel();
    let (continue_tx, continue_rx) = mpsc::channel();
    let (sent_tx, sent_rx) = mpsc::channel();
    let producer_queue = Arc::clone(&queue);
    let producer_reaped = Arc::clone(&reaped);
    let producer = std::thread::spawn(move || {
        let mut first = true;
        let result = producer_queue.send_blocking(2, 4, |_| {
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
    let early = notified_rx.recv_timeout(Duration::from_millis(50)).is_ok();
    continue_tx.send(()).unwrap();
    assert!(!early, "notification passed the stale abort check");
    assert!(
        sent_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        "a byte-blocked producer must abandon its reaped generation"
    );
    producer.join().unwrap();
    notifier.join().unwrap();
    assert_eq!(queue.queued_bytes(), 8, "the resident charge is untouched");
    assert_eq!(queue.try_recv(), Ok(1));
    assert_eq!(queue.queued_bytes(), 0);
}

#[test]
fn receive_timeout_if_returns_and_debits_the_original_charge_on_a_closed_queue() {
    let queue = Arc::new(EventQueue::new(4, 10));
    let receiver = EventReceiver::new(Arc::clone(&queue));
    queue.try_send(1, 4).unwrap();
    queue.try_send(2, 6).unwrap();
    queue.close();
    // Closing refuses new producers but the buffered items remain deliverable
    // and each delivery returns and releases its original charge.
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |item, bytes| {
            assert_eq!((item, bytes), (&1, 4));
            true
        }),
        Ok(Some((1, 4)))
    );
    assert_eq!(queue.queued_bytes(), 6);
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |item, bytes| {
            assert_eq!((item, bytes), (&2, 6));
            true
        }),
        Ok(Some((2, 6)))
    );
    assert_eq!(queue.queued_bytes(), 0);
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |_, _| true),
        Err(RecvTimeoutError::Disconnected)
    );
}

#[test]
fn a_refused_head_keeps_its_charge_and_the_suffix_intact() {
    let queue = Arc::new(EventQueue::new(4, 10));
    let receiver = EventReceiver::new(Arc::clone(&queue));
    queue.try_send(1, 4).unwrap();
    queue.try_send(2, 6).unwrap();
    // The predicate is offered only the borrowed head and the charge it was
    // admitted with, never the suffix behind it.
    let seen = std::cell::RefCell::new(Vec::new());
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |item, bytes| {
            seen.borrow_mut().push((*item, bytes));
            false
        }),
        Ok(None)
    );
    assert_eq!(seen.into_inner(), vec![(1, 4)]);
    // A refusal releases nothing: the head, the count and the byte residency
    // are exactly as the producers left them.
    assert_eq!(queue.queued_bytes(), 10);
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |item, bytes| {
            assert_eq!((item, bytes), (&1, 4));
            true
        }),
        Ok(Some((1, 4)))
    );
    assert_eq!(queue.queued_bytes(), 6);
    assert_eq!(
        receiver.recv_timeout_if(Duration::from_millis(50), |item, bytes| {
            assert_eq!((item, bytes), (&2, 6));
            true
        }),
        Ok(Some((2, 6)))
    );
    assert_eq!(queue.queued_bytes(), 0);
    assert_eq!(receiver.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn try_recv_if_admits_under_the_lock_or_leaves_the_head_in_place() {
    let queue = Arc::new(EventQueue::new(4, 10));
    let receiver = EventReceiver::new(Arc::clone(&queue));
    assert_eq!(receiver.try_recv_if(|_, _| true), Err(TryRecvError::Empty));
    queue.try_send(1, 4).unwrap();
    queue.try_send(2, 6).unwrap();
    assert_eq!(receiver.try_recv_if(|_, _| false), Ok(None));
    assert_eq!(queue.queued_bytes(), 10, "a refusal releases no charge");
    assert_eq!(
        receiver.try_recv_if(|item, bytes| (*item, bytes) == (1, 4)),
        Ok(Some((1, 4)))
    );
    assert_eq!(queue.queued_bytes(), 6);
    queue.close();
    // Buffered items stay deliverable after close, and the empty observation
    // reports the existing disconnected error rather than a refusal.
    assert_eq!(
        receiver.try_recv_if(|item, bytes| (*item, bytes) == (2, 6)),
        Ok(Some((2, 6)))
    );
    assert_eq!(queue.queued_bytes(), 0);
    assert_eq!(
        receiver.try_recv_if(|_, _| true),
        Err(TryRecvError::Disconnected)
    );
}

#[test]
fn close_refuses_producers_and_preserves_buffered_events() {
    let queue = EventQueue::new(4, usize::MAX);
    queue.try_send(1, 1).expect("first item fits");
    queue.close();
    // Buffered items remain observable before the consumer sees disconnection.
    assert_eq!(queue.try_recv(), Ok(1));
    assert!(matches!(
        queue.try_send(2, 1),
        Err(TrySendError::Disconnected(2))
    ));
    assert!(matches!(queue.try_recv(), Err(TryRecvError::Disconnected)));
}

#[test]
fn close_takes_precedence_over_an_impossible_blocking_charge() {
    let queue = EventQueue::new(4, 4);
    queue.close();
    let result: Result<(), SendError<i32>> = queue.send_blocking(9, 5, |_| false);
    assert!(matches!(result, Err(SendError(9))));
}
