use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    time::{Duration, Instant},
};

use octarium_api::files::operations::{FileCreateKind, FileOperationAuthority, FileOperationId};
use octarium_domain::workspace::WorkspaceId;
use tempfile::tempdir;

use super::*;

fn intent() -> FileOperationIntent {
    FileOperationIntent {
        key: FileOperationKey {
            backend: BackendId::parse("file-journal-test").unwrap(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
            operation: FileOperationId::parse("a".repeat(48)).unwrap(),
        },
        authority: FileOperationAuthority {
            service_epoch: 7,
            root: object(10),
            parent: object(11),
            parent_relative: "src/nested".into(),
        },
        kind: FileCreateKind::File,
        name: "new.txt".into(),
    }
}
fn object(inode: u64) -> FileObjectIdentity {
    FileObjectIdentity::Unix { device: 1, inode }
}
fn journal(root: &Path) -> FileOperationJournal {
    FileOperationJournal::new(root.join("journal"), intent().key.backend)
}
fn path(root: &Path) -> PathBuf {
    let stem = super::super::hex_digest(&serde_json::to_vec(&intent().key).unwrap());
    root.join("journal").join(format!("{stem}.json"))
}
fn record(lease: &FileOperationLease) -> FileOperationRecord {
    lease.record().unwrap().unwrap().clone()
}
fn error<T>(value: Result<T, BackendError>, code: ErrorCode) {
    assert!(matches!(value, Err(error) if error.code == code));
}

#[test]
fn absent_inspection_does_not_allocate_persistent_per_operation_locks() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    for _ in 0..64 {
        let mut key = intent().key;
        key.operation = FileOperationId::generate().unwrap();
        assert!(store.inspect(&key).unwrap().record().unwrap().is_none());
    }
    assert_eq!(
        fs::read_dir(root.path().join("journal")).unwrap().count(),
        0
    );
    let absent = store.inspect(&intent().key).unwrap();
    let original = store.prepare(intent()).unwrap();
    assert!(absent.record().unwrap().is_none());
    error(store.inspect(&intent().key), ErrorCode::Busy);
    drop((absent, original));
    assert_eq!(
        record(&store.inspect(&intent().key).unwrap()).status,
        FileOperationStatus::Prepared
    );
}

#[test]
fn fresh_original_is_durable_before_execution_and_complete_receipt_survives_restart() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    let mut lease = store.prepare(intent()).unwrap();
    assert_eq!(record(&lease).status, FileOperationStatus::Prepared);
    let raw: Document = serde_json::from_slice(&fs::read(path(root.path())).unwrap()).unwrap();
    assert_eq!(raw.record, record(&lease));
    error(store.inspect(&intent().key), ErrorCode::Busy);
    lease.begin().unwrap();
    assert_eq!(record(&lease).status, FileOperationStatus::InFlight);
    error(lease.begin(), ErrorCode::UnknownOutcome);
    lease.complete(object(22)).unwrap();
    let completed = record(&lease);
    assert_eq!(completed.revision, 3);
    error(lease.unknown("not allowed".into()), ErrorCode::Conflict);
    error(
        lease.refuse(FileOperationRefusal::NoEffect, "not allowed".into()),
        ErrorCode::Conflict,
    );
    drop(lease);
    let mut recovered = journal(root.path()).prepare(intent()).unwrap();
    assert_eq!(record(&recovered), completed);
    error(recovered.begin(), ErrorCode::UnknownOutcome);
}

#[test]
fn interrupted_original_becomes_unknown_and_never_replays_from_entry_existence() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    let mut lease = store.prepare(intent()).unwrap();
    lease.begin().unwrap();
    fs::write(root.path().join("new.txt"), b"not an operation receipt").unwrap();
    drop(lease);
    let mut recovered = store.inspect(&intent().key).unwrap();
    assert_eq!(
        record(&recovered).status,
        FileOperationStatus::Unknown {
            detail: RECOVERED_UNKNOWN.into()
        }
    );
    let bytes = fs::read(path(root.path())).unwrap();
    error(recovered.begin(), ErrorCode::UnknownOutcome);
    error(recovered.complete(object(22)), ErrorCode::Conflict);
    drop(recovered);
    let mut same = store.prepare(intent()).unwrap();
    error(same.begin(), ErrorCode::UnknownOutcome);
    assert_eq!(fs::read(path(root.path())).unwrap(), bytes);
    assert_eq!(
        fs::read(root.path().join("new.txt")).unwrap(),
        b"not an operation receipt"
    );
}

#[test]
fn duplicate_or_recovered_prepared_is_query_only_and_immutable() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    drop(store.prepare(intent()).unwrap());
    let before = fs::read(path(root.path())).unwrap();
    let mut recovered = store.prepare(intent()).unwrap();
    assert_eq!(record(&recovered).status, FileOperationStatus::Prepared);
    error(recovered.begin(), ErrorCode::UnknownOutcome);
    error(
        recovered.refuse(FileOperationRefusal::NoEffect, "invented refusal".into()),
        ErrorCode::UnknownOutcome,
    );
    drop(recovered);
    let mut inspected = store.inspect(&intent().key).unwrap();
    error(
        inspected.refuse(
            FileOperationRefusal::Denied,
            "not the original owner".into(),
        ),
        ErrorCode::UnknownOutcome,
    );
    drop(inspected);
    for changed in [
        {
            let mut value = intent();
            value.name = "different".into();
            value
        },
        {
            let mut value = intent();
            value.kind = FileCreateKind::Directory;
            value
        },
        {
            let mut value = intent();
            value.authority.parent = object(99);
            value
        },
        {
            let mut value = intent();
            value.authority.service_epoch += 1;
            value
        },
    ] {
        error(store.prepare(changed), ErrorCode::Conflict);
        assert_eq!(fs::read(path(root.path())).unwrap(), before);
    }
}

#[test]
fn terminal_refusal_is_exact_and_no_effect_can_be_recorded_before_begin() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    let mut lease = store.prepare(intent()).unwrap();
    error(lease.complete(object(22)), ErrorCode::Conflict);
    let prepared = record(&lease);
    for detail in [String::new(), "x".repeat(4097)] {
        error(
            lease.refuse(FileOperationRefusal::Denied, detail),
            ErrorCode::InvalidInput,
        );
        assert_eq!(record(&lease), prepared);
    }
    lease
        .refuse(
            FileOperationRefusal::StaleAuthority,
            "captured parent changed".into(),
        )
        .unwrap();
    let receipt = record(&lease);
    assert_eq!(receipt.revision, 2);
    drop(lease);
    let mut recovered = store.prepare(intent()).unwrap();
    assert_eq!(record(&recovered), receipt);
    error(recovered.begin(), ErrorCode::UnknownOutcome);
}

#[test]
fn poisoned_begin_write_never_authorizes_effect_even_when_rename_was_visible() {
    for committed in [false, true] {
        let root = tempdir().unwrap();
        let store = journal(root.path());
        let mut lease = store.prepare(intent()).unwrap();
        let mut candidate = record(&lease);
        candidate.revision = 2;
        candidate.status = FileOperationStatus::InFlight;
        error(
            lease.replace_with(candidate, |directory, stem, bytes| {
                if committed {
                    directory.write(stem, bytes)?;
                }
                Err(storage(
                    ErrorCode::WriteFailed,
                    "injected uncertain begin receipt",
                ))
            }),
            ErrorCode::WriteFailed,
        );
        error(lease.record(), ErrorCode::UnknownOutcome);
        error(lease.begin(), ErrorCode::UnknownOutcome);
        error(lease.complete(object(22)), ErrorCode::UnknownOutcome);
        drop(lease);
        let mut recovered = store.inspect(&intent().key).unwrap();
        assert!(
            matches!(record(&recovered).status,
                FileOperationStatus::Unknown { .. } if committed
            ) || (!committed && record(&recovered).status == FileOperationStatus::Prepared)
        );
        error(recovered.begin(), ErrorCode::UnknownOutcome);
    }
}

#[test]
fn uncertain_completion_reloads_same_receipt_or_unknown_never_new_execution() {
    for committed in [false, true] {
        let root = tempdir().unwrap();
        let store = journal(root.path());
        let mut lease = store.prepare(intent()).unwrap();
        lease.begin().unwrap();
        let mut candidate = record(&lease);
        candidate.revision = 3;
        candidate.status = FileOperationStatus::Completed { entry: object(22) };
        error(
            lease.replace_with(candidate, |directory, stem, bytes| {
                if committed {
                    directory.write(stem, bytes)?;
                }
                Err(storage(
                    ErrorCode::WriteFailed,
                    "injected uncertain completion receipt",
                ))
            }),
            ErrorCode::WriteFailed,
        );
        error(lease.record(), ErrorCode::UnknownOutcome);
        drop(lease);
        let mut recovered = store.inspect(&intent().key).unwrap();
        assert_eq!(
            record(&recovered).status,
            if committed {
                FileOperationStatus::Completed { entry: object(22) }
            } else {
                FileOperationStatus::Unknown {
                    detail: RECOVERED_UNKNOWN.into(),
                }
            }
        );
        error(recovered.begin(), ErrorCode::UnknownOutcome);
    }
}

#[test]
fn strict_documents_refuse_damage_future_foreign_and_invalid_nested_fields_without_overwrite() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    drop(store.prepare(intent()).unwrap());
    let original: serde_json::Value =
        serde_json::from_slice(&fs::read(path(root.path())).unwrap()).unwrap();
    let mut variants = vec![
        b"broken json".to_vec(),
        vec![b' '; MAX_DOCUMENT_BYTES as usize + 1],
    ];
    for mutate in [
        |value: &mut serde_json::Value| {
            value["version"] = 99.into();
        },
        |value: &mut serde_json::Value| {
            value["record"]["intent"]["key"]["backend"] = "foreign".into();
        },
        |value: &mut serde_json::Value| {
            value["record"]["intent"]["key"]["extra"] = true.into();
        },
        |value: &mut serde_json::Value| {
            value["record"]["intent"]["authority"]["root"]["extra"] = true.into();
        },
        |value: &mut serde_json::Value| {
            value["record"]["revision"] = 0.into();
        },
        |value: &mut serde_json::Value| {
            value["record"].as_object_mut().unwrap().remove("status");
        },
        |value: &mut serde_json::Value| {
            value["record"]["intent"]["name"] = "../escape".into();
        },
    ] {
        let mut value = original.clone();
        mutate(&mut value);
        variants.push(serde_json::to_vec(&value).unwrap());
    }
    for bytes in variants {
        fs::write(path(root.path()), &bytes).unwrap();
        assert!(store.inspect(&intent().key).is_err());
        assert!(store.prepare(intent()).is_err());
        assert_eq!(fs::read(path(root.path())).unwrap(), bytes);
    }
}

#[test]
fn invalid_names_authority_and_foreign_backend_never_create_a_journal() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    for name in [
        "",
        ".",
        "..",
        "/absolute",
        "nested/file",
        "windows\\part",
        "line\n",
        &"x".repeat(256),
    ] {
        let mut value = intent();
        value.name = name.into();
        error(store.prepare(value), ErrorCode::InvalidInput);
    }
    for parent in ["/root", "a/../b", "a//b", "a/", ".", "a\\b"] {
        let mut value = intent();
        value.authority.parent_relative = parent.into();
        error(store.prepare(value), ErrorCode::InvalidInput);
    }
    let mut value = intent();
    value.authority.service_epoch = 0;
    error(store.prepare(value), ErrorCode::InvalidInput);
    let mut value = intent();
    value.key.backend = BackendId::parse("foreign").unwrap();
    error(store.prepare(value), ErrorCode::WrongBackend);
    assert!(!root.path().join("journal").exists());
    let relative = FileOperationJournal::new("relative-journal", intent().key.backend);
    error(relative.prepare(intent()), ErrorCode::InvalidInput);
    error(relative.inspect(&intent().key), ErrorCode::InvalidInput);
}

#[test]
fn workspace_namespaces_do_not_alias_same_operation_and_missing_inspection_never_prepares() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    let mut missing = store.inspect(&intent().key).unwrap();
    assert!(missing.record().unwrap().is_none());
    error(missing.begin(), ErrorCode::UnknownOutcome);
    drop(missing);
    let original = store.prepare(intent()).unwrap();
    let mut other = intent();
    other.key.workspace = WorkspaceId::parse("other").unwrap();
    let other = store.prepare(other).unwrap();
    assert_ne!(record(&original).intent.key, record(&other).intent.key);
}

#[test]
fn private_regular_nofollow_documents_locks_and_root_are_required() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    drop(store.prepare(intent()).unwrap());
    assert_eq!(
        fs::metadata(root.path().join("journal"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(path(root.path()))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let lock = path(root.path()).with_extension("lock");
    assert_eq!(
        fs::metadata(&lock).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let backup = root.path().join("backup");
    fs::rename(path(root.path()), &backup).unwrap();
    symlink(&backup, path(root.path())).unwrap();
    assert!(store.inspect(&intent().key).is_err());
    fs::remove_file(path(root.path())).unwrap();
    fs::hard_link(&backup, path(root.path())).unwrap();
    assert!(store.inspect(&intent().key).is_err());
    fs::remove_file(path(root.path())).unwrap();
    fs::rename(&backup, path(root.path())).unwrap();
    fs::set_permissions(path(root.path()), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(store.inspect(&intent().key).is_err());
    fs::set_permissions(path(root.path()), fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(&lock).unwrap(); // no live lease here; hostile fixture only
    symlink(path(root.path()), &lock).unwrap();
    assert!(store.inspect(&intent().key).is_err());
    fs::remove_file(&lock).unwrap();
    fs::set_permissions(
        root.path().join("journal"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(store.prepare(intent()).is_err());
}

#[test]
fn replaced_root_cannot_split_a_live_journal_owner_or_fence() {
    let root = tempdir().unwrap();
    let store = journal(root.path());
    let mut original = store.prepare(intent()).unwrap();
    fs::rename(root.path().join("journal"), root.path().join("moved")).unwrap();
    fs::create_dir(root.path().join("journal")).unwrap();
    fs::set_permissions(
        root.path().join("journal"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    error(
        store.clone().prepare(intent()),
        ErrorCode::ChangedDuringOperation,
    );
    original.begin().unwrap(); // retained handle writes only the pinned old root
    assert_eq!(
        fs::read_dir(root.path().join("journal")).unwrap().count(),
        0
    );
    drop(original);
}

#[test]
fn fifo_document_is_rejected_without_blocking() {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let root = tempdir().unwrap();
    let store = journal(root.path());
    drop(store.prepare(intent()).unwrap());
    fs::remove_file(path(root.path())).unwrap();
    let name = CString::new(path(root.path()).as_os_str().as_bytes()).unwrap();
    // SAFETY: test owns the NUL-terminated path and creates only a fixture FIFO.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let started = Instant::now();
    assert!(store.inspect(&intent().key).is_err());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn process_lock_and_kill_recovery_never_replay_an_unconfirmed_effect() {
    for effect in [false, true] {
        let root = tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "persistence::file_operations::tests::child_executor",
                "--nocapture",
            ])
            .env("OCTARIUM_FILE_JOURNAL_CHILD", root.path())
            .env(
                "OCTARIUM_FILE_JOURNAL_EFFECT",
                if effect { "yes" } else { "no" },
            )
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !root.path().join("ready").exists() {
            assert!(
                child.try_wait().unwrap().is_none(),
                "child executor exited before retaining the lease"
            );
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("child executor never reached its retained lock");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let store = journal(root.path());
        error(store.prepare(intent()), ErrorCode::Busy);
        error(store.inspect(&intent().key), ErrorCode::Busy);
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        let mut recovered = store.inspect(&intent().key).unwrap();
        assert!(matches!(
            record(&recovered).status,
            FileOperationStatus::Unknown { .. }
        ));
        error(recovered.begin(), ErrorCode::UnknownOutcome);
        assert_eq!(root.path().join("effect").exists(), effect);
        drop(recovered);
        let mut duplicate = store.prepare(intent()).unwrap();
        error(duplicate.begin(), ErrorCode::UnknownOutcome);
    }
}

#[test]
fn child_executor() {
    let Some(root) = std::env::var_os("OCTARIUM_FILE_JOURNAL_CHILD") else {
        return;
    };
    let root = PathBuf::from(root);
    let store = journal(&root);
    let mut lease = store.prepare(intent()).unwrap();
    lease.begin().unwrap();
    if std::env::var("OCTARIUM_FILE_JOURNAL_EFFECT").unwrap() == "yes" {
        let effect = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join("effect"))
            .unwrap();
        effect.sync_all().unwrap();
    }
    fs::write(root.join("ready"), b"retained").unwrap();
    loop {
        std::thread::park();
    }
}
