use std::sync::atomic::Ordering;

use crate::client::DraftDeliveryScope;
#[test]
fn delivery_origin_distinguishes_equal_local_ids_and_exhaustion_never_reuses() {
    let a = DraftDeliveryScope::new();
    let b = DraftDeliveryScope::new();
    assert_eq!(a.allocate().unwrap(), b.allocate().unwrap());
    assert!(!a.same_scope(&b));
    assert!(a.same_scope(&a.clone()));
    assert_eq!(a.allocate().unwrap(), 2);
    a.0.store(u64::MAX, Ordering::Relaxed);
    assert!(a.allocate().is_err());
    assert!(a.allocate().is_err());
    assert_eq!(a.0.load(Ordering::Relaxed), u64::MAX);
}
