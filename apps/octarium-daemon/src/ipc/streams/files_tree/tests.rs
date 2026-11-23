use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::workspace::WorkspaceId;
use octarium_protocol::Limits;
use octarium_store::files::WorkspaceService;

use super::{InterestMailbox, Scope, alias_invalidations};
use crate::ipc::{control::writer::Writer, streams::task};

fn mailbox() -> InterestMailbox {
    InterestMailbox::new(Scope {
        origin: 1,
        workspace: WorkspaceKey {
            backend: BackendId::parse("files-tree-test").expect("a backend identity"),
            workspace: WorkspaceId::parse("workspace").expect("a workspace identity"),
        },
        generation: 1,
    })
}

/// The receiving half is returned so it outlives the writer.
fn writer() -> (Writer, mpsc::Receiver<Vec<u8>>) {
    let (sender, frames) = mpsc::sync_channel(8);
    (Writer::for_test(sender, Limits::default()), frames)
}

/// A change published while the worker is still busy must not be dropped: the
/// coalescing notification keeps a permit for the wait installed afterwards.
#[tokio::test]
async fn a_change_published_before_the_wait_still_wakes_it() {
    let mailbox = mailbox();
    let (writer, _frames) = writer();
    let stop = AtomicBool::new(false);
    mailbox.wake();
    assert!(
        task::wait(
            &stop,
            &writer,
            &mailbox.notify,
            Some(Duration::from_secs(30))
        )
        .await
    );
}

/// The native filesystem watcher and teardown share that one wake, so an idle
/// producer leaves its wait immediately instead of after the idle recheck.
#[tokio::test]
async fn a_watcher_wake_releases_an_installed_idle_wait() {
    let mailbox = mailbox();
    let (writer, _frames) = writer();
    let stop = Arc::new(AtomicBool::new(false));
    let mut wait = Box::pin(task::wait(
        &stop,
        &writer,
        &mailbox.notify,
        Some(Duration::from_secs(30)),
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(50), &mut wait)
            .await
            .is_err(),
        "the wait must be pending before the wake is published"
    );
    let watcher = task::callback(&mailbox.notify);
    watcher();
    assert!(
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("a published wake, not the retry deadline")
    );
}

/// Teardown stops the loop through the flag and still releases a pending wait.
#[tokio::test]
async fn teardown_wakes_the_idle_producer() {
    let mailbox = mailbox();
    let (writer, _frames) = writer();
    let stop = Arc::new(AtomicBool::new(false));
    let mut wait = Box::pin(task::wait(
        &stop,
        &writer,
        &mailbox.notify,
        Some(Duration::from_secs(30)),
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(50), &mut wait)
            .await
            .is_err()
    );
    stop.store(true, Ordering::Release);
    mailbox.wake();
    assert!(
        !tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("a teardown wake, not the retry deadline")
    );
}

/// A canonical event for the real directory invalidates the lexical aliases
/// that resolve to it, and an unrelated change invalidates nothing.
#[cfg(unix)]
#[test]
fn canonical_events_invalidate_lexical_directory_aliases() {
    let root = tempfile::tempdir().expect("a temporary workspace root");
    std::fs::create_dir(root.path().join("real")).expect("a real directory");
    std::os::unix::fs::symlink(root.path().join("real"), root.path().join("alias"))
        .expect("a directory alias");
    let service = WorkspaceService::new(root.path()).expect("a workspace service");
    let candidates = vec![PathBuf::from("alias"), PathBuf::from("real")];

    assert_eq!(
        alias_invalidations(&service, &candidates, &[PathBuf::from("real")]),
        vec![PathBuf::from("alias")]
    );
    assert!(alias_invalidations(&service, &candidates, &[PathBuf::from("unrelated")]).is_empty());
}
