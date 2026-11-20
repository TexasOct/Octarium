//! Real daemon, native filesystem watcher and the acquired business lane.
use std::{
    fs,
    time::{Duration, Instant},
};

use octarium_protocol::ClientIdentity;
use octarium_wire::catalog::WireWorkspaceDefinition;

use super::*;
use crate::{LocalDaemon, RemoteWorkspace};

struct DaemonGuard(Option<LocalDaemon>);
impl Drop for DaemonGuard {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}

#[test]
fn files_tree_pushes_external_create_and_rename_without_polling() {
    let program = std::env::var_os("OCTARIUM_TEST_DAEMON")
        .expect("run through scripts/test_client_daemon.py -- <test command>");
    let temp = tempfile::Builder::new()
        .prefix("files-stream-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = temp.path().join("d.sock");
    let daemon = DaemonGuard(Some(
        LocalDaemon::start(
            program,
            &socket,
            temp.path().join("data"),
            None,
            "files-stream-test",
            "test",
        )
        .unwrap(),
    ));
    let control = daemon.0.as_ref().unwrap().control();
    control
        .register_project(&root, "Files stream", None)
        .unwrap();
    let definition = control
        .register_workspace(WireWorkspaceDefinition {
            id: "files-stream-test".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Files stream".into(),
            sessions: vec![],
        })
        .unwrap();
    let workspace = RemoteWorkspace::open_key(
        &socket,
        definition.workspace.to_api().unwrap(),
        ClientIdentity {
            name: "files-stream-test".into(),
            version: "test".into(),
        },
    )
    .unwrap();
    let files = workspace.files();
    assert!(
        files.tree_delta,
        "a current daemon must advertise entry deltas"
    );
    let stream = files
        .client
        .subscribe_files(files.workspace().into(), true)
        .unwrap();
    stream.wake_current_thread();
    let ack: u64 = files
        .client
        .call(
            OPERATION_FILES_TREE,
            serde_json::to_value(WireFilesTreeRequest {
                schema: WIRE_SCHEMA_VERSION,
                subscription: stream.id(),
                action: WireFilesTreeAction::SetInterest {
                    directories: vec![WireDirectoryInterest {
                        path: None,
                        token: 7,
                    }],
                },
            })
            .unwrap(),
        )
        .unwrap();
    assert_eq!(ack, stream.id());
    assert!(
        matches!(next_change(&stream, 1), WireDirectoryChange::Snapshot { entries: Ok(entries), delta_base: true } if entries.is_empty())
    );

    let mut replica = files.directory_replica().unwrap();
    let worker = thread::current();
    replica.set_wake(Arc::new(move || worker.unpark()));
    replica.set_interest(vec![(PathBuf::new(), 42)]);
    wait_for(&mut *replica, &[], &["new.txt", "renamed.txt"]);
    // From here on, only drain the local replica. No refresh or interest RPC.
    fs::write(root.join("new.txt"), "hello").unwrap();
    wait_for(&mut *replica, &["new.txt"], &["renamed.txt"]);
    assert_delta(&stream, 2, &["new.txt"], &[]);
    fs::write(root.join("new.txt"), "hello world").unwrap();
    let changed = assert_delta(&stream, 3, &["new.txt"], &[]);
    assert_eq!(changed[0].size, Some(11));
    fs::rename(root.join("new.txt"), root.join("renamed.txt")).unwrap();
    wait_for(&mut *replica, &["renamed.txt"], &["new.txt"]);
    assert_delta(&stream, 4, &["renamed.txt"], &["new.txt"]);
    fs::remove_file(root.join("renamed.txt")).unwrap();
    wait_for(&mut *replica, &[], &["renamed.txt"]);
    assert_delta(&stream, 5, &[], &["renamed.txt"]);
}

fn assert_delta(
    stream: &crate::ipc::remote::RemoteSubscription,
    revision: u64,
    added: &[&str],
    removed: &[&str],
) -> Vec<octarium_wire::files::WireFileNode> {
    let WireDirectoryChange::Delta { upserts, removes } = next_change(stream, revision) else {
        panic!("expected an entry delta at revision {revision}");
    };
    assert_eq!(
        upserts
            .iter()
            .map(|entry| entry.path.as_str())
            .collect::<Vec<_>>(),
        added
    );
    assert_eq!(
        removes.iter().map(WirePath::as_str).collect::<Vec<_>>(),
        removed
    );
    upserts
}

fn next_change(
    stream: &crate::ipc::remote::RemoteSubscription,
    revision: u64,
) -> WireDirectoryChange {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(frame) = stream.try_next() {
            let SubscriptionFrame::Event(event) = frame else {
                panic!("unexpected Files frame: {frame:?}");
            };
            assert_eq!(event.revision, revision);
            let WireSubscriptionEventBody::FileDirectoryPatched { directory, change } = event.event
            else {
                panic!("expected a v2 Files event");
            };
            assert_eq!(
                directory,
                WireDirectoryInterest {
                    path: None,
                    token: 7
                }
            );
            return change;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "timed out waiting for Files revision {revision}"
        );
        thread::park_timeout(left);
    }
}

fn wait_for(replica: &mut dyn DirectoryReplica, present: &[&str], absent: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for update in replica.take_updates().expect("Files subscription failed") {
            assert!(update.path.as_os_str().is_empty());
            assert_eq!(update.token, 42);
            let entries = update.entries.unwrap();
            let has = |name: &str| entries.iter().any(|node| node.name == name);
            if present.iter().all(|name| has(name)) && absent.iter().all(|name| !has(name)) {
                return;
            }
        }
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "timed out waiting for Files push: +{present:?} -{absent:?}"
        );
        thread::park_timeout(left);
    }
}
