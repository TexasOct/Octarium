mod controls;

use super::exact_unique_membership;
#[test]
fn duplicate_capture_cannot_hide_a_replaced_resource() {
    assert!(!exact_unique_membership([1, 1], [1, 2]));
    assert!(!exact_unique_membership([1, 2], [1, 1]));
    assert!(!exact_unique_membership([1, 1], [1, 1]));
    assert!(!exact_unique_membership([1, 2], [1, 3]));
    assert!(exact_unique_membership([1, 2], [2, 1]));
    assert!(exact_unique_membership(Vec::<u64>::new(), Vec::new()));
}
