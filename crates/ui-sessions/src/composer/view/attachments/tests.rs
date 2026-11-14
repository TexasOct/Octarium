use super::clipboard_path;

#[test]
fn clipboard_file_urls_preserve_utf8_and_spaces_but_never_admit_remote_or_malformed_urls() {
    assert_eq!(
        clipboard_path("file:///tmp/my%20%E4%B8%AD.txt").unwrap(),
        std::path::PathBuf::from("/tmp/my 中.txt")
    );
    assert_eq!(
        clipboard_path("file://localhost/tmp/a.txt").unwrap(),
        std::path::PathBuf::from("/tmp/a.txt")
    );
    for url in [
        "https://example.test/a.txt",
        "file://foreign/tmp/a.txt",
        "file:///tmp/%",
        "file:///tmp/%GG",
        "file:///tmp/%ff",
        "file:///tmp/%00",
    ] {
        assert!(clipboard_path(url).is_err(), "{url}");
    }
}
