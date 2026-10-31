use super::*;

#[test]
fn descriptor_is_workspace_and_identity_bound_and_requires_complete_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let id = SessionId::new("local");
    let path = path(temp.path(), &id).unwrap();
    let descriptor = create(path.clone(), temp.path(), &id, "thread", "/fixture-home").unwrap();
    assert_eq!(read(&path, temp.path(), &id).unwrap().thread(), "thread");
    assert_eq!(descriptor.native(), NativeSessionRef::file(&path));
    assert!(read(&path, temp.path(), &SessionId::new("foreign")).is_err());
    let other = tempfile::tempdir().unwrap();
    assert!(read(&path, other.path(), &id).is_err());
    let bytes = std::fs::read(&path).unwrap();
    assert!(decode(&path, temp.path(), &id, &bytes[..bytes.len() - 1]).is_err());
    assert!(create(path, temp.path(), &id, "replacement", "/fixture-home").is_err());
    assert!(super::path(temp.path(), &SessionId::new("../escape")).is_err());
}
