use super::*;

#[test]
fn management_documents_refuse_fifos_without_waiting_for_a_writer() {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("document.json");
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: name is a valid, NUL-terminated path and mode has no pointers.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader_path = path.clone();
    let reader = std::thread::spawn(move || {
        let _ = sender.send(read_json::<String>(&reader_path));
    });
    let result = receiver.recv_timeout(Duration::from_millis(250));
    // Unblock a broken blocking implementation before asserting, so even RED
    // leaves no hung test process or detached reader.
    if result.is_err() {
        drop(
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap(),
        );
    }
    reader.join().unwrap();
    assert!(
        result
            .expect("FIFO open must not wait for a writer")
            .is_err()
    );
}

#[test]
fn diagnostic_files_are_validated_before_truncation() {
    let directory = tempfile::tempdir().unwrap();
    let original = directory.path().join("important");
    fs::write(&original, b"preserve this content").unwrap();
    let diagnostics = directory.path().join("supervisor-stderr.log");
    fs::hard_link(&original, &diagnostics).unwrap();
    assert!(diagnostic_file(&diagnostics).is_err());
    assert_eq!(fs::read(&original).unwrap(), b"preserve this content");
}
