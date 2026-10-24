use super::SessionId;

#[test]
fn provisional_session_ids_do_not_collide_during_rapid_creation() {
    let mut ids = std::collections::HashSet::new();
    for _ in 0..10_000 {
        assert!(ids.insert(SessionId::new_provisional()));
    }
}
