//! Streaming file-target admission and positive line/column parsing.
use super::parse_file_target;

#[test]
fn stream_file_targets_keep_original_and_positive_locations() {
    for (source, path, line, column) in [
        ("src/go.mod", "src/go.mod", None, None),
        (
            "/project/src/go.mod:1",
            "/project/src/go.mod",
            Some(1),
            None,
        ),
        ("src/my file.rs:12:3", "src/my file.rs", Some(12), Some(3)),
    ] {
        let target = parse_file_target(source).unwrap();
        assert_eq!(target.original, source);
        assert_eq!(target.path.to_str(), Some(path));
        assert_eq!((target.line, target.column), (line, column));
    }
    for source in [
        "javascript:alert(1)",
        "file:///tmp/a",
        "data:text/plain,x",
        "https://example.com",
        "#anchor",
        "a:0",
        "a:2:0",
        "a\n",
    ] {
        assert!(parse_file_target(source).is_none(), "{source}");
    }
}
