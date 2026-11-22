use super::*;

#[test]
fn locator_captures_native_authority_and_thread_without_creating_files() {
    let temp = tempfile::tempdir().unwrap();
    let native = identity(temp.path(), "native-thread").unwrap();
    assert_eq!(native.session_id, SessionId::new("native-thread"));
    assert_eq!(native.authority.as_deref(), Some(temp.path()));
    assert_eq!(decode(&native.locator).unwrap(), native);
    assert!(std::fs::read_dir(temp.path()).unwrap().next().is_none());
    assert!(
        decode(&NativeSessionRef::file(
            temp.path().join("legacy.codex.jsonl")
        ))
        .is_err()
    );
    assert!(decode(&NativeSessionRef::opaque("foreign", "[]")).is_err());
    assert!(
        decode(&NativeSessionRef::opaque(
            NAMESPACE,
            r#"["relative","thread"]"#
        ))
        .is_err()
    );
    assert!(identity(Path::new("relative"), "thread").is_err());
    assert!(identity(&temp.path().join("../escape"), "thread").is_err());
    assert!(identity(temp.path(), "").is_err());
    assert!(identity(temp.path(), "bad\nthread").is_err());
}

#[test]
fn native_claim_is_scoped_to_home_and_thread_and_released_on_drop() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let native = identity(first.path(), "thread").unwrap();
    let same_thread_other_home = identity(second.path(), "thread").unwrap();
    let other_thread = identity(first.path(), "other").unwrap();
    let claim = Claim::acquire(claim_key(&native)).unwrap();
    assert!(Claim::acquire(claim_key(&native)).is_err());
    let _other_home = Claim::acquire(claim_key(&same_thread_other_home)).unwrap();
    let _other_thread = Claim::acquire(claim_key(&other_thread)).unwrap();
    drop(claim);
    assert!(Claim::acquire(claim_key(&native)).is_ok());
}
