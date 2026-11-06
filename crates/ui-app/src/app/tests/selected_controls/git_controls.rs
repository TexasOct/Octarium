//! Exercise the real AppView commit event bridge and original Dock close path.
use std::sync::atomic::{AtomicBool, Ordering};

use octarium_api::git::*;
use octarium_ui_files::git::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

use super::*;
struct GitFixture {
    observation: GitObservation<GitSnapshot>,
    cancelled: Arc<AtomicBool>,
}
struct Observe(GitObservation<GitSnapshot>);
impl GitJob for Observe {
    fn cancellation(&self) -> GitCancel {
        Arc::new(|| {})
    }
    fn run(self: Box<Self>) -> GitCompletion {
        GitCompletion {
            mutation: None,
            observation: Ok(self.0),
        }
    }
}
struct FilesJob(Arc<AtomicBool>);
impl GitReadJob<GitCommitChanges> for FilesJob {
    fn cancellation(&self) -> GitCancel {
        let cancelled = self.0.clone();
        Arc::new(move || {
            cancelled.store(true, Ordering::SeqCst);
        })
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitChanges>, BackendError> {
        panic!("held read uses its future")
    }
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<GitObservation<GitCommitChanges>, BackendError>>
                + Send,
        >,
    > {
        Box::pin(std::future::pending())
    }
}
impl GitService for GitFixture {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Observe(self.observation.clone()))
    }
    fn prepare_commit_files(
        &self,
        _target: GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<GitCommitChanges>>, BackendError> {
        Ok(Box::new(FilesJob(self.cancelled.clone())))
    }
}
#[gpui_kit::test]
async fn painted_log_opens_one_reused_dock_page_and_original_close_retires_it(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    cx.executor().allow_parking();
    let backend = ClosingBackend::new(false);
    let (root, _host, _spy, mut context) =
        mounted_native_app_with_files(cx, backend.clone(), None, None);
    let visual = &mut context;
    let cancelled = Arc::new(AtomicBool::new(false));
    let window_count = visual.update(|_, cx| cx.windows().len());
    let commit = GitCommit {
        oid: "a".repeat(40),
        parents: vec![],
        author: "Test".into(),
        committed_at: 0,
        subject: "Docked immutable commit".into(),
    };
    let key = backend.workspace.clone();
    let service = ServiceId {
        backend: key.backend.clone(),
        epoch: 7,
    };
    let mut value = GitSnapshot::default();
    value.log.push(commit.clone());
    value.status.head.branch = Some("main".into());
    value.status.head.oid = Some(commit.oid.clone());
    let observation = GitObservation {
        service,
        workspace: key.clone(),
        repository: GitRepository {
            common_directory: "/selected/.git".into(),
            git_directory: "/selected/.git".into(),
            worktree_root: "/selected".into(),
            workspace_root: "/selected".into(),
        },
        revision: 1,
        observed_at: std::time::SystemTime::now(),
        value,
    };
    root.update_in(visual, |root, window, cx| {
        let files = root.selected.as_ref().unwrap().files.clone();
        files
            .rebind_navigator(
                octarium_ui_files::WorkspaceService::new(key.workspace.clone(), |_| Ok(vec![]))
                    .with_root("/selected".into()),
                "Files".into(),
                window,
                cx,
            )
            .unwrap();
        files.attach_git(
            key,
            Arc::new(GitFixture {
                observation,
                cancelled: cancelled.clone(),
            }),
            window,
            cx,
        );
        files.set_active(true, window, cx);
        root.poll_hosting(window, cx);
        root.shell.update(cx, |shell, cx| {
            shell.select_drawer(octarium_ui_shell::DrawerPane::Git, cx)
        });
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-workspace-files", cx);
    });
    poll_app(&root, visual);
    let window = gpui_kit::VisualContext::window_handle(visual);
    visual
        .wait_for(window, std::time::Duration::from_secs(5), |window, _| {
            window.try_find("git-head").is_some()
        })
        .await;
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("git-log", cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.click(format!("git-view-{}", commit.oid), cx);
    });
    poll_app(&root, visual);
    let registration = root.read_with(visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .registrations
            .values()
            .find(|r| r.key().kind().as_str() == octarium_ui_files::git::host::COMMIT_KIND)
            .unwrap()
            .clone()
    });
    assert_eq!(
        root.read_with(visual, |root, _| root
            .selected
            .as_ref()
            .unwrap()
            .commit_pages
            .len()),
        1
    );
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("git-view-{}", commit.oid), cx);
    });
    poll_app(&root, visual);
    root.read_with(visual, |root, _| {
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .registrations
                .get(registration.key())
                .unwrap()
                .same_instance(&registration)
        );
        assert_eq!(features.commit_pages.len(), 1);
    });
    assert!(!cancelled.load(Ordering::SeqCst));
    assert_eq!(
        visual.update(|_, cx| cx.windows().len()),
        window_count,
        "default open never creates a native window"
    );
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("commit-diff-external", cx);
    });
    assert_eq!(visual.update(|_, cx| cx.windows().len()), window_count + 1);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("commit-diff-external", cx);
    });
    assert_eq!(
        visual.update(|_, cx| cx.windows().len()),
        window_count + 1,
        "secondary native window is reused too"
    );
    root.update_in(visual, |root, _, cx| {
        let features = root.selected.as_ref().unwrap();
        let request = features.dock.request_close(&registration, cx).unwrap();
        features.close_requests.lock().unwrap().push(request);
    });
    poll_app(&root, visual);
    visual
        .wait_for(window, std::time::Duration::from_secs(5), |_, cx| {
            root.read(cx)
                .selected
                .as_ref()
                .unwrap()
                .commit_pages
                .is_empty()
        })
        .await;
    root.read_with(visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.commit_pages.is_empty());
        assert!(!features.dock.is_mounted(&registration, cx));
    });
    assert!(
        cancelled.load(Ordering::SeqCst),
        "accepted close cancels the original page's pending read"
    );
}
