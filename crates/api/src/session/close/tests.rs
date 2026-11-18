use std::sync::mpsc;

use super::SessionCloseOwner;

#[test]
fn owner_identity_is_not_revocation_state_and_revoked_admission_has_no_effect() {
    let owner = SessionCloseOwner::default();
    let clone = owner.clone();
    let replacement = SessionCloseOwner::default();
    assert!(owner.same_owner(&clone));
    assert!(!owner.same_owner(&replacement));
    assert_eq!(owner.admit(|| 7), Some(7));
    clone.revoke();
    clone.revoke();
    assert!(owner.is_revoked());
    let mut called = false;
    assert_eq!(
        owner.admit(|| {
            called = true;
        }),
        None
    );
    assert!(!called);
    assert_eq!(replacement.admit(|| 9), Some(9));
}

#[test]
fn execution_admission_serializes_with_connection_revocation() {
    let owner = SessionCloseOwner::default();
    let executing = owner.clone();
    let (entered, admission_entered) = mpsc::channel();
    let (release, admission_release) = mpsc::channel();
    let admitted = std::thread::spawn(move || {
        executing.admit(|| {
            entered.send(()).unwrap();
            admission_release.recv().unwrap();
            1
        })
    });
    admission_entered.recv().unwrap();
    // The held callback models only the admission linearization point, never
    // physical execution. Revoke cannot change an admission already in it.
    let revoking = owner.clone();
    let revoked = std::thread::spawn(move || revoking.revoke());
    release.send(()).unwrap();
    assert_eq!(admitted.join().unwrap(), Some(1));
    revoked.join().unwrap();
    assert!(owner.is_revoked());
    assert_eq!(owner.admit(|| 2), None);
}
