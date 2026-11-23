use std::{sync::mpsc, time::Duration};

use octarium_protocol::Limits;

use super::*;

#[tokio::test]
async fn callback_before_wait_is_not_lost() {
    let (send, _receive) = mpsc::sync_channel(1);
    let writer = Writer::for_test(send, Limits::default());
    let stop = AtomicBool::new(false);
    let notify = Arc::new(Notify::new());
    callback(&notify)();
    assert!(
        tokio::time::timeout(Duration::from_secs(1), wait(&stop, &writer, &notify, None))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_stale_task_cannot_install_a_wake_on_its_replacement() {
    use crate::ipc::streams::StreamRegistry;

    let streams = StreamRegistry::new();
    let old = Arc::new(AtomicBool::new(false));
    let current = Arc::new(AtomicBool::new(false));
    let old_wake = Arc::new(Notify::new());
    let current_wake = Arc::new(Notify::new());
    assert!(streams.reserve(7, old.clone()).is_ok());
    assert!(streams.remove(7));
    assert!(streams.reserve(7, current.clone()).is_ok());
    streams.wake_on_stop(7, &current, current_wake.clone());
    streams.wake_on_stop(7, &old, old_wake.clone());
    streams.remove_if_same(7, &old);
    assert!(streams.remove(7));
    assert!(old.load(Ordering::Acquire) && current.load(Ordering::Acquire));
    assert!(
        tokio::time::timeout(Duration::from_secs(1), current_wake.notified())
            .await
            .is_ok()
    );
    assert!(
        tokio::time::timeout(Duration::ZERO, old_wake.notified())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn slow_writers_do_not_starve_blocking_observation_steps() {
    let (attempted, mut waiting) = tokio::sync::mpsc::unbounded_channel();
    let mut peers = Vec::new();
    for _ in 0..=STREAM_STEP_THREADS {
        let (send, receive) = mpsc::sync_channel(1);
        let writer = Writer::for_test(send, Limits::default());
        assert!(writer.try_enqueue_guarded(vec![1]));
        let attempted = attempted.clone();
        let delivery = tokio::spawn(async move {
            let stop = AtomicBool::new(false);
            let wake = Notify::new();
            let mut first = true;
            Delivery {
                writer: &writer,
                stop: &stop,
                wake: &wake,
            }
            .frame(vec![2], Duration::from_secs(4), |pending| {
                queue(&writer, pending);
                if std::mem::take(&mut first) {
                    attempted.send(()).unwrap();
                }
                Ok(())
            })
            .await
            .unwrap();
        });
        peers.push((receive, delivery));
    }
    tokio::time::timeout(Duration::from_secs(2), async {
        for _ in &peers {
            waiting.recv().await.unwrap();
        }
        assert_eq!(blocking(|| 42).await, Some(42));
    })
    .await
    .expect("congested lanes must not take the shared blocking permits");
    for (receive, delivery) in peers {
        assert_eq!(receive.try_recv().unwrap(), vec![1]);
        delivery.await.unwrap();
        assert_eq!(receive.try_recv().unwrap(), vec![2]);
    }
}

#[tokio::test]
async fn idle_wait_ends_on_unsubscribe_and_connection_close() {
    use crate::ipc::{control::writer::CloseReason, streams::StreamRegistry};

    let (send, _receive) = mpsc::sync_channel(1);
    let writer = Writer::for_test(send, Limits::default());
    let streams = StreamRegistry::new();
    let stop = Arc::new(AtomicBool::new(false));
    let notify = Arc::new(Notify::new());
    assert!(streams.reserve(7, stop.clone()).is_ok());
    streams.wake_on_stop(7, &stop, notify.clone());
    let (ended, ()) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(1), wait(&stop, &writer, &notify, None)),
        async {
            tokio::task::yield_now().await;
            streams.shutdown();
        },
    );
    assert!(!ended.unwrap());

    let stop = AtomicBool::new(false);
    let (ended, ()) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(1), wait(&stop, &writer, &notify, None)),
        async {
            tokio::task::yield_now().await;
            writer.close(CloseReason::EndOfStream);
        },
    );
    assert!(!ended.unwrap());
}
