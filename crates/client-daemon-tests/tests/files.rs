//! The daemon is the only filesystem authority. All repositories, files and
//! processes used here belong to this disposable fixture.
use std::{
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{Command as ApiCommand, WorkspaceKey};
use octarium_client::{ClientControl, RemoteFiles, RemoteWorkspace};
use octarium_domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
use octarium_wire::*;
#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

struct Fixture {
    directory: tempfile::TempDir,
    _daemon: TestDaemon,
    control: ClientControl,
    root: PathBuf,
    key: WorkspaceKey,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let socket = directory.path().join("daemon.sock");
        let mut command = Command::new(crate::binaries::daemon_binary());
        command
            .arg("--listen")
            .arg(&socket)
            .env("OCTARIUM_UI_DATA_DIR", directory.path().join("store"))
            .env("OCTARIUM_SESSION_DIR", directory.path().join("sessions"))
            .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
        let mut daemon = TestDaemon::spawn(command);
        let deadline = Instant::now() + Duration::from_secs(10);
        let control = loop {
            if let Some(status) = daemon.try_wait().unwrap() {
                panic!("daemon exited {status}: {}", daemon.diagnostics());
            }
            if let Ok(control) = ClientControl::connect_socket(&socket, "file-fixture", "0.0.0") {
                break control;
            }
            assert!(Instant::now() < deadline, "daemon readiness timeout");
            thread::sleep(Duration::from_millis(10));
        };
        control
            .registry_command(&ApiCommand::RegisterProject {
                root: root.clone(),
                display_name: "Files fixture".into(),
                description: None,
            })
            .unwrap();
        let id = WorkspaceId::parse("files-fixture").unwrap();
        control
            .registry_command(&ApiCommand::RegisterWorkspace {
                definition: WorkspaceDefinition {
                    id: id.clone(),
                    project_id: ProjectId::from_persisted_path(&root).unwrap(),
                    name: "Files".into(),
                    session_ids: vec![],
                },
            })
            .unwrap();
        let key = WorkspaceKey {
            backend: control.bootstrap().service.backend.to_api().unwrap(),
            workspace: id,
        };
        Self {
            directory,
            _daemon: daemon,
            control,
            root,
            key,
        }
    }
    fn open(&self) -> RemoteWorkspace {
        self.control.open_workspace_key(self.key.clone()).unwrap()
    }
}
fn path(value: impl AsRef<Path>) -> WirePath {
    WirePath::from_path(value.as_ref()).unwrap()
}
fn value(files: &RemoteFiles, op: WireFileOperation) -> WireFileValue {
    files.execute(op).unwrap().unwrap()
}
fn load(files: &RemoteFiles, name: &str) -> (String, WireFileFingerprint) {
    match value(files, WireFileOperation::Load { path: path(name) }) {
        WireFileValue::Loaded {
            text, fingerprint, ..
        } => (text, fingerprint),
        other => panic!("expected loaded text, got {other:?}"),
    }
}
fn watch(files: &RemoteFiles) -> u64 {
    match value(files, WireFileOperation::WatchOpen) {
        WireFileValue::Watch { watch } => watch,
        other => panic!("expected watch: {other:?}"),
    }
}

#[test]
fn daemon_verifies_paths_conflicts_and_explicit_recreation() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.join("file.txt"), "initial\r\n").unwrap();
    std::fs::write(fixture.directory.path().join("outside.txt"), "outside").unwrap();
    std::os::unix::fs::symlink(
        fixture.directory.path().join("outside.txt"),
        fixture.root.join("escape.txt"),
    )
    .unwrap();
    let workspace = fixture.open();
    let files = workspace.files();
    let (text, first) = load(&files, "file.txt");
    assert_eq!(text, "initial\r\n");
    std::fs::write(fixture.root.join("file.txt"), "external edit\n").unwrap();
    let failure = files
        .execute(WireFileOperation::Save {
            path: path("file.txt"),
            text: "client edit\n".into(),
            line_ending: WireLineEnding::CrLf,
            target: WireSaveTarget::Existing {
                expected: first.clone(),
            },
        })
        .unwrap()
        .unwrap_err();
    let WireFileFailure::Conflict { expected, actual } = failure else {
        panic!("expected conflict: {failure:?}")
    };
    assert_eq!(*expected, first);
    assert_ne!(*actual, first);
    assert_eq!(
        std::fs::read_to_string(fixture.root.join("file.txt")).unwrap(),
        "external edit\n"
    );
    let saved = value(
        &files,
        WireFileOperation::Save {
            path: path("file.txt"),
            text: "accepted\n".into(),
            line_ending: WireLineEnding::CrLf,
            target: WireSaveTarget::Existing { expected: *actual },
        },
    );
    let WireFileValue::Fingerprint { fingerprint: saved } = saved else {
        panic!("expected saved fingerprint")
    };
    assert_eq!(
        std::fs::read(fixture.root.join("file.txt")).unwrap(),
        b"accepted\r\n"
    );
    std::fs::remove_file(fixture.root.join("file.txt")).unwrap();
    assert_eq!(
        files
            .execute(WireFileOperation::Save {
                path: path("file.txt"),
                text: "no implicit recreate".into(),
                line_ending: WireLineEnding::Lf,
                target: WireSaveTarget::Existing { expected: saved }
            })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Missing
    );
    value(
        &files,
        WireFileOperation::Save {
            path: path("file.txt"),
            text: "recreated".into(),
            line_ending: WireLineEnding::Lf,
            target: WireSaveTarget::RecreateConfirmed,
        },
    );
    assert_eq!(load(&files, "file.txt").0, "recreated");
    for name in ["../outside.txt", "escape.txt"] {
        assert_eq!(
            files
                .execute(WireFileOperation::Load { path: path(name) })
                .unwrap()
                .unwrap_err(),
            WireFileFailure::Denied
        );
    }
    assert_eq!(
        std::fs::read_to_string(fixture.directory.path().join("outside.txt")).unwrap(),
        "outside"
    );
    assert!(matches!(
        value(&files, WireFileOperation::List { path: None }),
        WireFileValue::Directory { .. }
    ));
}

#[test]
fn daemon_chunks_large_images_and_revokes_origin_scoped_resources() {
    let fixture = Fixture::new();
    let bytes: Vec<_> = (0..(17 * 1024 * 1024 + 37))
        .map(|i| (i % 251) as u8)
        .collect();
    std::fs::write(fixture.root.join("large.png"), &bytes).unwrap();
    let workspace = fixture.open();
    let files = workspace.files();
    let WireFileValue::Image { image, size, .. } = value(
        &files,
        WireFileOperation::ImageOpen {
            path: path("large.png"),
        },
    ) else {
        panic!("image metadata")
    };
    assert_eq!(size, bytes.len() as u64);
    // An open image is an immutable verified snapshot, even if its path changes.
    std::fs::write(fixture.root.join("large.png"), "replacement").unwrap();
    let mut received = Vec::new();
    while received.len() < bytes.len() {
        let offset = received.len() as u64;
        let WireFileValue::ImageChunk {
            image: id,
            offset: actual,
            bytes: chunk,
        } = value(&files, WireFileOperation::ImageRead { image, offset })
        else {
            panic!("image chunk")
        };
        assert_eq!((id, actual), (image, offset));
        assert!(!chunk.is_empty() && chunk.len() <= FILE_IMAGE_CHUNK_BYTES);
        received.extend(chunk);
    }
    assert_eq!(received, bytes);
    let other = fixture.open();
    assert_eq!(
        other
            .files()
            .execute(WireFileOperation::ImageRead { image, offset: 0 })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    value(&files, WireFileOperation::ImageClose { image });
    assert_eq!(
        files
            .execute(WireFileOperation::ImageRead { image, offset: 0 })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    let watchers: Vec<_> = (0..4).map(|_| watch(&files)).collect();
    assert!(
        files
            .execute(WireFileOperation::WatchOpen)
            .unwrap()
            .is_err()
    );
    // The declared maximum is inclusive. More than that is a refusal, not truncation.
    value(
        &files,
        WireFileOperation::WatchPoll {
            watch: watchers[0],
            directories: vec![None; MAX_FILE_WATCH_DIRECTORIES],
        },
    );
    assert_eq!(
        files
            .execute(WireFileOperation::WatchPoll {
                watch: watchers[0],
                directories: vec![None; MAX_FILE_WATCH_DIRECTORIES + 1]
            })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    assert_eq!(
        other
            .files()
            .execute(WireFileOperation::WatchPoll {
                watch: watchers[0],
                directories: vec![None]
            })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    for id in watchers {
        value(&files, WireFileOperation::WatchClose { watch: id });
    }
    let stale = watch(&files);
    // Retain the lane capability to prove release invalidation, not merely EOF.
    workspace.shutdown().unwrap();
    assert!(
        files
            .execute(WireFileOperation::WatchPoll {
                watch: stale,
                directories: vec![None]
            })
            .is_err()
    );
    let replacement = fixture.open();
    assert_eq!(
        replacement
            .files()
            .execute(WireFileOperation::WatchPoll {
                watch: stale,
                directories: vec![None]
            })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    for _ in 0..12 {
        let observer = fixture.open();
        for _ in 0..4 {
            watch(&observer.files());
        }
        observer.shutdown().unwrap();
    }
    for _ in 0..4 {
        watch(&replacement.files());
    }
}

#[test]
fn daemon_native_watch_reports_change_and_rejects_uncontained_directories() {
    let fixture = Fixture::new();
    let workspace = fixture.open();
    let files = workspace.files();
    let id = watch(&files);
    for directory in [path("../"), path(&fixture.root)] {
        assert_eq!(
            files
                .execute(WireFileOperation::WatchPoll {
                    watch: id,
                    directories: vec![Some(directory)]
                })
                .unwrap()
                .unwrap_err(),
            WireFileFailure::Denied
        );
    }
    // Repeated mutations avoid assuming a native watch was installed at the
    // exact instant its asynchronous scope command was accepted.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut iteration = 0;
    loop {
        let result = value(
            &files,
            WireFileOperation::WatchPoll {
                watch: id,
                directories: vec![None],
            },
        );
        if let WireFileValue::Changes {
            changes: Some(changes),
        } = result
        {
            assert!(
                changes.failure.is_none(),
                "watch failure: {:?}",
                changes.failure
            );
            if iteration > 0 && (changes.all || changes.directories.contains(&None)) {
                break;
            }
        }
        assert!(Instant::now() < deadline, "native daemon watch timed out");
        std::fs::write(fixture.root.join("watched.txt"), iteration.to_string()).unwrap();
        iteration += 1;
        thread::sleep(Duration::from_millis(30));
    }
    value(&files, WireFileOperation::WatchClose { watch: id });
    assert_eq!(
        files
            .execute(WireFileOperation::WatchPoll {
                watch: id,
                directories: vec![None]
            })
            .unwrap()
            .unwrap_err(),
        WireFileFailure::Denied
    );
    assert_eq!(load_missing(&files), WireFileFailure::Missing);
}
fn load_missing(files: &RemoteFiles) -> WireFileFailure {
    files
        .execute(WireFileOperation::Load {
            path: path("missing.txt"),
        })
        .unwrap()
        .unwrap_err()
}
