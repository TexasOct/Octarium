use super::*;

#[test]
fn native_retirement_preserves_each_components_original_deadline() {
    let start = Instant::now();
    let writer_deadline = start + Duration::from_secs(2);
    let owner_deadline = start + Duration::from_secs(4);
    let writer_expired = start + Duration::from_secs(3);
    assert!(!retirement_delivery_ready(
        writer_expired,
        true,
        owner_deadline,
        false,
        writer_deadline
    ));
    assert!(!retirement_delivery_ready(
        writer_expired,
        true,
        owner_deadline,
        true,
        writer_deadline
    ));
    assert!(retirement_delivery_ready(
        writer_expired,
        false,
        owner_deadline,
        false,
        writer_deadline
    ));
    assert!(retirement_delivery_ready(
        owner_deadline,
        true,
        owner_deadline,
        false,
        writer_deadline
    ));
    // The inverse ordering obeys the same rule: owner expiry cannot consume
    // an independently pending writer's remaining budget.
    assert!(!retirement_delivery_ready(
        writer_expired,
        true,
        writer_deadline,
        false,
        owner_deadline
    ));
    assert!(retirement_delivery_ready(
        start,
        false,
        owner_deadline,
        true,
        writer_deadline
    ));
}
