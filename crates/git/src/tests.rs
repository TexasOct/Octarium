use octarium_api::error::ErrorCode;

use super::parse;

#[test]
fn log_preserves_delimiters_subject_and_empty_history() {
    assert!(parse::log(b"").unwrap().is_empty());
    let oid = "a".repeat(40);
    let parent = "b".repeat(40);
    let bytes = format!("{oid}\0{parent}\x001700000000\0Author 雪\0subject with\\ttab\0");
    let log = parse::log(bytes.as_bytes()).unwrap();
    assert_eq!(log[0].oid, oid);
    assert_eq!(log[0].parents, vec![parent]);
    assert_eq!(log[0].committed_at, 1700000000);
    assert_eq!(log[0].author, "Author 雪");
    assert_eq!(log[0].subject, "subject with\\ttab");
    assert!(parse::log(b"short\0").is_err());
}

#[test]
fn malformed_output_and_raw_paths_are_handled_explicitly() {
    for bytes in [
        b"# branch.head main\0".as_slice(),
        b"# branch.oid (initial)\0# branch.head main",
        b"? ../outside\0",
    ] {
        assert_eq!(
            parse::status(bytes).unwrap_err().code,
            ErrorCode::Unsupported
        );
    }
    assert!(parse::worktrees(b"worktree /tmp/x\0HEAD abc\0").is_err());
    let parsed =
        parse::status(b"# branch.oid (initial)\0# branch.head main\0? bad-\xff\0").unwrap();
    assert_eq!(parsed.paths[0].path.as_bytes(), b"bad-\xff");
    let parsed = parse::status(b"# branch.oid (initial)\0# branch.head main\x001 .M SCMU 160000 160000 160000 a b module\0").unwrap();
    let sub = parsed.paths[0].submodule.as_ref().unwrap();
    assert!(sub.commit_changed && sub.tracked_changes && sub.untracked_changes);
}
