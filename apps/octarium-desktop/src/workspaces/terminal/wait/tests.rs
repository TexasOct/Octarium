use std::{thread, time::Duration};

use super::*;

#[test]
fn queued_and_coalesced_wakes_are_consumed_without_waiting_for_the_deadline() {
    let (wake, mut wait) = channel().unwrap();
    for _ in 0..20_000 {
        wake.notify().unwrap();
    }
    let start = Instant::now();
    wait.wait(-1, false, false, start + Duration::from_secs(2))
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    // Bounded drains may leave more notifications. Once consumed, the same
    // waiter blocks again rather than spinning on an already handled wake.
    let mut blocked = false;
    for _ in 0..100 {
        let start = Instant::now();
        wait.wait(-1, false, false, start + Duration::from_millis(20))
            .unwrap();
        if start.elapsed() >= Duration::from_millis(15) {
            blocked = true;
            break;
        }
    }
    assert!(blocked);
}

#[test]
fn a_producer_wakes_an_idle_worker_and_readiness_cannot_be_lost_before_wait() {
    let (wake, mut wait) = channel().unwrap();
    let producer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        wake.notify().unwrap();
        // Keep the endpoint alive through the consumer's drain.
        thread::sleep(Duration::from_millis(100));
    });
    let start = Instant::now();
    wait.wait(-1, false, false, start + Duration::from_secs(2))
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    producer.join().unwrap();
}

#[test]
fn pty_readiness_wakes_independently_of_input_and_eof_can_be_latched_off() {
    let (_wake, mut wait) = channel().unwrap();
    let (mut output, pty) = UnixStream::pair().unwrap();
    output.write_all(b"native-output").unwrap();
    let start = Instant::now();
    wait.wait(pty.as_raw_fd(), true, false, start + Duration::from_secs(2))
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    drop(output);
    let start = Instant::now();
    wait.wait(
        pty.as_raw_fd(),
        false,
        false,
        start + Duration::from_millis(20),
    )
    .unwrap();
    assert!(start.elapsed() >= Duration::from_millis(15));
}
