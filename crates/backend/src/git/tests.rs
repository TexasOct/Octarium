use minipi_api::error::ErrorCode;

use super::parse;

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
