//! Custody bounds use the same private seat allocator as public admission.
use super::*;

#[test]
fn reserved_intake_capacity_counts_custody_not_observer_lifetime() {
    let (sender, _inbox) = channel();
    let mut seats = Vec::new();
    for _ in 0..CAPACITY {
        let (completion, observer) = mpsc::channel::<()>();
        let seat = sender.reserve_seat().unwrap();
        drop(observer);
        seats.push((seat, completion));
    }
    assert_eq!(sender.retained.load(Ordering::Acquire), CAPACITY);
    assert!(matches!(sender.reserve_seat(), Err(error) if error.code == ErrorCode::Backpressure));
    drop(seats.pop());
    let replacement = sender.reserve_seat().unwrap();
    assert!(matches!(sender.reserve_seat(), Err(error) if error.code == ErrorCode::Backpressure));
    drop(replacement);
    drop(seats);
    assert_eq!(sender.retained.load(Ordering::Acquire), 0);
}
