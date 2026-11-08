use octarium_api::{BackendId, RequestId, ServiceId, WorkspaceKey, identity::RuntimeLease};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use tempfile::tempdir;

use super::*;

fn fixture(root: &Path) -> (SessionDraftStore, SessionKey, QueueRecoveryKey) {
    let backend = BackendId::parse("draft-test").unwrap();
    let workspace = WorkspaceId::parse("draft-workspace").unwrap();
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: backend.clone(),
            workspace: workspace.clone(),
        },
        session: SessionId::new("draft-session"),
    };
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 7,
    };
    let recovery = QueueRecoveryKey {
        operation: RequestId {
            service: service.clone(),
            sequence: 9,
        },
        lease: RuntimeLease {
            service,
            session: key.clone(),
            generation: 1,
        },
    };
    (
        SessionDraftStore::new(root, DraftScope::new(backend, workspace)),
        key,
        recovery,
    )
}
fn payload() -> ConversationDrafts {
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "AAECAw==".into(),
        display_name: Some("duplicate.png".into()),
    };
    ConversationDrafts {
        prompt: " exact caption \n".into(),
        steer: String::new(),
        follow_up: "\n".into(),
        prompt_images: vec![image.clone(), image.clone()],
        steer_images: vec![image],
        follow_up_images: Vec::new(),
    }
}

#[test]
fn payload_and_receipt_are_one_revision_fenced_document_across_restart() {
    let directory = tempdir().unwrap();
    let (store, key, receipt) = fixture(directory.path());
    assert_eq!(store.load(&key).unwrap(), SessionDraft::default());
    let first = store
        .commit(&key, 0, payload(), vec![receipt.clone()])
        .unwrap();
    assert_eq!(first.revision(), 1);
    let (reopened, _, _) = fixture(directory.path());
    assert_eq!(reopened.load(&key).unwrap(), first);
    assert_eq!(
        reopened
            .commit(&key, 0, payload(), vec![receipt.clone()])
            .unwrap(),
        first
    );
    assert_eq!(
        reopened
            .commit(&key, 0, ConversationDrafts::default(), Vec::new())
            .unwrap_err()
            .code,
        ErrorCode::StaleRevision
    );
    let cleared = reopened
        .commit(&key, 1, ConversationDrafts::default(), Vec::new())
        .unwrap();
    assert_eq!(cleared.imported(), &[receipt]);
    assert_eq!(reopened.load(&key).unwrap(), cleared);
}

#[test]
fn directory_sync_retry_includes_existing_new_ancestors() {
    for fail_parent in [false, true] {
        let root = tempdir().unwrap();
        let ancestor = root.path().join("new-client");
        let directory = ancestor.join("backend").join("workspace");
        let failed_at = if fail_parent {
            directory.parent().unwrap()
        } else {
            &directory
        };
        let mut injected = false;
        let first = private_directory_with_sync(&directory, &mut |path| {
            if directory.exists() && path == failed_at && !injected {
                injected = true;
                return Err(std::io::Error::other("injected directory fsync failure"));
            }
            Ok(())
        });
        assert!(first.is_err());
        assert!(
            directory.is_dir(),
            "mkdir succeeded before its durability receipt failed"
        );
        let mut retried = Vec::new();
        private_directory_with_sync(&directory, &mut |path| {
            retried.push(path.to_path_buf());
            Ok(())
        })
        .unwrap();
        for required in [
            &directory,
            directory.parent().unwrap(),
            &ancestor,
            root.path(),
        ] {
            assert!(
                retried.iter().any(|path| path == required),
                "retry skipped {}",
                required.display()
            );
        }
    }
}

#[test]
fn accepted_worker_commit_survives_observer_and_port_drop() {
    let directory = tempdir().unwrap();
    let (store, key, receipt) = fixture(directory.path());
    let port = store.clone().start().unwrap();
    let accepted = port
        .commit(key.clone(), 0, payload(), vec![receipt.clone()])
        .unwrap();
    drop(accepted);
    drop(port);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let document = store.load(&key).unwrap();
        if document.revision() == 1 {
            assert_eq!(document.drafts(), &payload());
            assert_eq!(document.imported(), std::slice::from_ref(&receipt));
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "accepted write disappeared with its observer"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn unreadable_and_foreign_documents_are_not_replaced_or_adopted() {
    let directory = tempdir().unwrap();
    let (store, key, receipt) = fixture(directory.path());
    let mut foreign = key.clone();
    foreign.workspace.backend = BackendId::parse("foreign").unwrap();
    assert_eq!(
        store.load(&foreign).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    let mut wrong_workspace = key.clone();
    wrong_workspace.workspace.workspace = WorkspaceId::parse("other-workspace").unwrap();
    assert_eq!(
        store.load(&wrong_workspace).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    let mut bad_receipt = receipt;
    bad_receipt.lease.session = foreign;
    assert_eq!(
        store
            .commit(&key, 0, payload(), vec![bad_receipt])
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    let path = store.document_path(&key);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"partial document").unwrap();
    assert_eq!(store.load(&key).unwrap_err().code, ErrorCode::ReadFailed);
    assert_eq!(
        store
            .commit(&key, 0, payload(), Vec::new())
            .unwrap_err()
            .code,
        ErrorCode::ReadFailed
    );
    assert_eq!(fs::read(path).unwrap(), b"partial document");
}

#[cfg(unix)]
#[test]
fn another_process_lock_refuses_without_modifying_the_document() {
    let directory = tempdir().unwrap();
    let (store, key, receipt) = fixture(directory.path());
    store.commit(&key, 0, payload(), vec![receipt]).unwrap();
    let lock = lock_document(&store.document_path(&key).with_extension("lock")).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "persistence::session_drafts::tests::child_lock_attempt",
            "--nocapture",
        ])
        .env("OCTARIUM_DRAFT_LOCK_TEST", directory.path())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(store.load(&key).unwrap().revision(), 1);
    drop(lock);
    assert_eq!(
        store
            .commit(&key, 1, ConversationDrafts::default(), Vec::new())
            .unwrap()
            .revision(),
        2
    );
}
#[cfg(unix)]
#[test]
fn child_lock_attempt() {
    let Some(root) = std::env::var_os("OCTARIUM_DRAFT_LOCK_TEST") else {
        return;
    };
    let (store, key, _) = fixture(Path::new(&root));
    assert_eq!(
        store
            .commit(&key, 1, ConversationDrafts::default(), Vec::new())
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
}

#[test]
fn a_process_killed_after_commit_leaves_payload_and_proof_together() {
    let directory = tempdir().unwrap();
    let marker = directory.path().join("committed");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "persistence::session_drafts::tests::child_commit_then_wait",
            "--nocapture",
        ])
        .env("OCTARIUM_DRAFT_CRASH_TEST", directory.path())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !marker.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "child commit did not finish"
        );
        assert!(
            child.try_wait().unwrap().is_none(),
            "child exited before commit"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let (restarted, key, receipt) = fixture(directory.path());
    let loaded = restarted.load(&key).unwrap();
    assert_eq!(loaded.drafts(), &payload());
    assert_eq!(loaded.imported(), &[receipt]);
    assert_eq!(loaded.revision(), 1);
}
#[test]
fn child_commit_then_wait() {
    let Some(root) = std::env::var_os("OCTARIUM_DRAFT_CRASH_TEST") else {
        return;
    };
    let root = Path::new(&root);
    let (store, key, receipt) = fixture(root);
    store.commit(&key, 0, payload(), vec![receipt]).unwrap();
    fs::write(root.join("committed"), b"ready").unwrap();
    loop {
        std::thread::park();
    }
}
