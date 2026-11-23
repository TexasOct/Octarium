use std::process::Command;

use octarium_domain::workspace::WorkspaceId;

use super::*;

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        backend: BackendId::parse("overview-test").unwrap(),
        workspace: WorkspaceId::new(),
    }
}

fn wait_for(source: &Source, predicate: impl Fn(&GitOverview) -> bool) -> Arc<GitOverview> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = source.sample().unwrap()
            && predicate(&value)
        {
            return value;
        }
        assert!(Instant::now() < deadline, "Git overview did not advance");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[tokio::test]
async fn native_change_wakes_each_git_observer() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    git(&root, &["init", "-b", "main"]);
    let source = Pool::default().subscribe(&workspace(), &root).unwrap();
    let mut first = source.changes();
    let mut second = source.changes();
    assert!(source.sample().unwrap().is_some());
    first.borrow_and_update();
    second.borrow_and_update();
    git(&root, &["symbolic-ref", "HEAD", "refs/heads/another"]);
    tokio::time::timeout(Duration::from_secs(5), async {
        first.changed().await.unwrap();
        second.changed().await.unwrap();
    })
    .await
    .expect("native change wakes both observers without sampling");
    wait_for(&source, |value| {
        value.status.head.branch.as_deref() == Some("another")
    });
}

#[test]
fn git_overview_shares_equal_roots_but_isolates_linked_worktrees() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    git(&root, &["init", "-b", "main"]);
    git(
        &root,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.test",
            "commit",
            "--allow-empty",
            "-m",
            "init",
        ],
    );
    git(&root, &["worktree", "add", "-b", "side", "../linked"]);
    let linked_root = root.parent().unwrap().join("linked");
    let pool = Pool::default();
    let a = workspace();
    let b = workspace();
    let a_hold = pool.hold(&a).unwrap();
    let b_hold = pool.hold(&b).unwrap();
    let first = pool.subscribe(&a, &root).unwrap();
    let same = pool.subscribe(&b, &root).unwrap();
    let linked = pool.subscribe(&b, &linked_root).unwrap();
    assert!(Arc::ptr_eq(&first, &same));
    assert!(!Arc::ptr_eq(&first, &linked));
    let main = wait_for(&first, |_| true);
    let side = wait_for(&linked, |_| true);
    assert_eq!(
        main.repository.common_directory,
        side.repository.common_directory
    );
    assert_ne!(main.repository.git_directory, side.repository.git_directory);
    git(&linked_root, &["switch", "-c", "side-next"]);
    wait_for(&linked, |value| {
        value.status.head.branch.as_deref() == Some("side-next")
    });
    assert_eq!(
        wait_for(&same, |_| true).status.head.branch.as_deref(),
        Some("main")
    );
    let source = Arc::downgrade(&first);
    drop(first);
    drop(a_hold);
    assert!(!pool.has_holds(&a));
    assert!(pool.has_holds(&b) && source.upgrade().is_some());
    drop(same);
    drop(linked);
    drop(b_hold);
    assert!(!pool.has_holds(&b));
    assert!(source.upgrade().is_none());
}
