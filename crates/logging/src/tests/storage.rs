use std::{fs, time::Duration};

use crate::{Retention, storage::Storage};

#[test]
fn paired_rotation_bounds_total_content_and_preserves_unknown_data() {
    let root = tempfile::tempdir().unwrap();
    let retention =
        Retention::new(64 * 1024, 16 * 1024, 128 * 1024, Duration::from_secs(86400)).unwrap();
    let mut storage = Storage::open(
        root.path(),
        "run-100-1-00000000000000000000000000000001",
        retention,
    )
    .unwrap();
    for _ in 0..30 {
        storage.prepare(8000).unwrap();
        storage.write_text(&vec![b'a'; 4000]).unwrap();
        storage.write_json(&vec![b'b'; 4000]).unwrap();
    }
    storage.flush().unwrap();
    assert!(storage.rotated > 0);
    let mut total = 0;
    for entry in fs::read_dir(&storage.directory).unwrap() {
        let entry = entry.unwrap();
        total += entry.metadata().unwrap().len();
        if entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "log")
        {
            assert!(entry.path().with_extension("jsonl").exists());
        }
    }
    assert!(total < 64 * 1024);
    let unknown = root.path().join("do-not-delete");
    fs::create_dir(&unknown).unwrap();
    fs::write(unknown.join("notes"), "keep").unwrap();
    storage.cleanup().unwrap();
    assert!(unknown.join("notes").exists());
}

#[test]
fn rotation_creation_failure_disables_only_that_rendering() {
    let root = tempfile::tempdir().unwrap();
    let retention =
        Retention::new(64 * 1024, 16 * 1024, 128 * 1024, Duration::from_secs(86400)).unwrap();
    let mut storage = Storage::open(
        root.path(),
        "run-100-1-00000000000000000000000000000001",
        retention,
    )
    .unwrap();
    fs::create_dir(storage.directory.join("segment-00000002.log")).unwrap();
    storage.prepare(16 * 1024).unwrap();
    assert!(storage.write_text(b"text").is_err());
    storage.write_json(b"{}\n").unwrap();
    assert_eq!(
        fs::read_to_string(storage.directory.join("segment-00000002.jsonl")).unwrap(),
        "{}\n"
    );
    for _ in 0..12 {
        storage.prepare(8000).unwrap();
        storage.write_json(&vec![b'x'; 8000]).unwrap();
    }
    assert!(storage.directory.join("segment-00000002.log").is_dir());
    assert!(storage.rotated > 3);
}

#[test]
fn cleanup_skips_other_live_leases_and_deletes_only_inactive_owned_runs() {
    let root = tempfile::tempdir().unwrap();
    let retention = Retention::new(64 * 1024, 16 * 1024, 128 * 1024, Duration::ZERO).unwrap();
    let first = Storage::open(
        root.path(),
        "run-100-1-00000000000000000000000000000001",
        retention.clone(),
    )
    .unwrap();
    let first_directory = first.directory.clone();
    let mut second = Storage::open(
        root.path(),
        "run-101-1-00000000000000000000000000000002",
        retention,
    )
    .unwrap();
    second.cleanup().unwrap();
    assert!(first_directory.exists());
    drop(first);
    second.cleanup().unwrap();
    assert!(!first_directory.exists());
}

#[cfg(unix)]
#[test]
fn symlinked_runs_are_never_followed() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), "keep").unwrap();
    symlink(
        outside.path(),
        root.path()
            .join("run-100-1-00000000000000000000000000000001"),
    )
    .unwrap();
    let retention = Retention::new(64 * 1024, 16 * 1024, 128 * 1024, Duration::ZERO).unwrap();
    let mut storage = Storage::open(
        root.path(),
        "run-101-1-00000000000000000000000000000002",
        retention,
    )
    .unwrap();
    storage.cleanup().unwrap();
    assert!(outside.path().join("secret").exists());
}
