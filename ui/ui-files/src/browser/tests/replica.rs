use super::*;
use crate::{DirectoryReplica, DirectoryUpdate};

struct Source {
    interest: mpsc::Sender<Vec<(std::path::PathBuf, u64)>>,
    updates: mpsc::Receiver<DirectoryUpdate>,
    wake: mpsc::Sender<Arc<dyn Fn() + Send + Sync>>,
}

impl DirectoryReplica for Source {
    fn set_interest(&mut self, directories: Vec<(std::path::PathBuf, u64)>) {
        self.interest.send(directories).unwrap();
    }

    fn take_updates(&mut self) -> Result<Vec<DirectoryUpdate>, String> {
        Ok(self.updates.try_iter().collect())
    }

    fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.wake.send(wake).unwrap();
    }
}

#[test]
fn disclosure_and_cached_children_publish_before_the_daemon_answers() {
    let scope = scope(1, 1);
    let (interest, interests) = mpsc::channel();
    let (updates, incoming) = mpsc::channel();
    let (wake, wakes) = mpsc::channel();
    let (published, views) = mpsc::channel();
    let source = Mutex::new(Some(Source {
        interest,
        updates: incoming,
        wake,
    }));
    let (save, saved) = mpsc::channel();
    let browser = FileBrowser::subscribe(
        scope.clone(),
        "root".into(),
        move || Ok(Box::new(source.lock().unwrap().take().unwrap())),
        Arc::new(AtomicU64::new(1)),
        FileTreePreferences::default(),
        Disclosure {
            expanded: vec![
                octarium_domain::workspace::WorkspaceFileId::new(std::path::Path::new(
                    "hidden/nested",
                ))
                .unwrap(),
            ],
            save: Box::new(move |before, after| {
                save.send((before.len(), after.len())).unwrap();
                Ok(())
            }),
        },
        move || {
            let _ = published.send(());
        },
    )
    .unwrap();
    let timeout = Duration::from_secs(3);
    let wake = wakes.recv_timeout(timeout).unwrap();
    let update = |path: &str, token, children| {
        updates
            .send(DirectoryUpdate {
                path: path.into(),
                token,
                entries: Ok(children),
            })
            .unwrap();
        wake();
    };
    let latest = |predicate: &dyn Fn(&FilesView) -> bool| {
        loop {
            views
                .recv_timeout(timeout)
                .expect("projection did not notify its consumer");
            if let Some(view) = browser.latest().filter(predicate) {
                break view;
            }
        }
    };
    let root = interests.recv_timeout(timeout).unwrap();
    let root_token = root[0].1;
    update("", root_token, vec![node("src", true)]);
    latest(&|v| v.loading.is_none());

    browser
        .submit(intent(&scope, "src", FilesAction::Expand))
        .unwrap();
    let cold = latest(&|v| v.tree.as_ref().unwrap().children[0].expanded);
    assert_eq!(
        cold.tree.unwrap().children[0].children[0].kind,
        TreeProjectionKind::Loading
    );
    assert_eq!(saved.recv_timeout(timeout).unwrap(), (1, 2));
    let expanded = interests.recv_timeout(timeout).unwrap();
    let token = expanded
        .iter()
        .find(|(path, _)| path == std::path::Path::new("src"))
        .unwrap()
        .1;
    update("src", token, vec![node("src/keep.rs", false)]);
    latest(&|v| v.loading.is_none());

    browser
        .submit(intent(&scope, "src", FilesAction::Collapse))
        .unwrap();
    latest(&|v| !v.tree.as_ref().unwrap().children[0].expanded);
    assert_eq!(saved.recv_timeout(timeout).unwrap(), (2, 1));
    assert_eq!(interests.recv_timeout(timeout).unwrap(), root);
    browser
        .submit(intent(&scope, "src", FilesAction::Expand))
        .unwrap();
    // Intentionally withhold the new snapshot: warm contents must still appear.
    let warm = latest(&|v| v.tree.as_ref().unwrap().children[0].expanded);
    let child_path = |v: FilesView| v.tree.unwrap().children[0].children[0].path.clone();
    assert_eq!(
        child_path(warm),
        FilesTreePath::entry("src/keep.rs").unwrap()
    );

    let reopened = interests.recv_timeout(timeout).unwrap();
    let fresh_token = reopened
        .iter()
        .find(|(path, _)| path == std::path::Path::new("src"))
        .unwrap()
        .1;
    assert_ne!(fresh_token, token);
    let fresh = FilesTreePath::entry("src/fresh.rs").unwrap();
    update("src", fresh_token, vec![node("src/fresh.rs", false)]);
    latest(&|v| v.tree.as_ref().unwrap().children[0].children[0].path == fresh);
}
