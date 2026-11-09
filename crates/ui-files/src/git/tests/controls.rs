use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window,
    component::StyledExt as _,
    test::{TestAppContextExt as _, TestWindowExt as _},
};
use octarium_api::{
    git::*,
    identity::{BackendId, WorkspaceKey},
};
use octarium_domain::workspace::WorkspaceId;
use octarium_git::{GitCancellation, GitController, GitOptions};

use super::{entry, snapshot};
use crate::{
    FilesNavigator, WorkspaceService,
    git::{GitCancel, GitCompletion, GitJob, GitPane, GitScope, GitService},
};

struct Service {
    controller: Arc<Mutex<Option<GitController>>>,
    root: std::path::PathBuf,
    key: WorkspaceKey,
    calls: Arc<Mutex<Vec<GitMutation>>>,
}
struct Job {
    controller: Arc<Mutex<Option<GitController>>>,
    root: std::path::PathBuf,
    key: WorkspaceKey,
    mutation: Option<GitMutation>,
    cancel: GitCancellation,
    calls: Arc<Mutex<Vec<GitMutation>>>,
}
impl GitService for Service {
    fn prepare_commit_files(
        &self,
        target: GitCommitTarget,
    ) -> Result<Box<dyn crate::git::GitReadJob<GitCommitChanges>>, octarium_api::BackendError> {
        Ok(Box::new(ReadJob {
            controller: self.controller.clone(),
            target,
            file: None,
            cancel: GitCancellation::default(),
        }))
    }
    fn prepare_commit_diff(
        &self,
        target: GitCommitTarget,
        file: GitCommitFile,
    ) -> Result<Box<dyn crate::git::GitReadJob<GitCommitDiff>>, octarium_api::BackendError> {
        Ok(Box::new(ReadJob {
            controller: self.controller.clone(),
            target,
            file: Some(file),
            cancel: GitCancellation::default(),
        }))
    }
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Job {
            controller: self.controller.clone(),
            root: self.root.clone(),
            key: self.key.clone(),
            mutation,
            cancel: GitCancellation::default(),
            calls: self.calls.clone(),
        })
    }
}
impl GitJob for Job {
    fn cancellation(&self) -> GitCancel {
        let c = self.cancel.clone();
        Arc::new(move || c.cancel())
    }
    fn run(self: Box<Self>) -> GitCompletion {
        let mut state = self.controller.lock().unwrap();
        if state.is_none() {
            *state = Some(
                GitController::open(
                    self.key.clone(),
                    &self.root,
                    GitOptions::default(),
                    &self.cancel,
                )
                .unwrap(),
            );
        }
        let c = state.as_ref().unwrap();
        let mutation = self.mutation.map(|m| {
            self.calls.lock().unwrap().push(m.clone());
            c.mutate(m, &self.cancel)
        });
        GitCompletion {
            mutation,
            observation: c.observe(&self.cancel),
        }
    }
}
struct ReadJob {
    controller: Arc<Mutex<Option<GitController>>>,
    target: GitCommitTarget,
    file: Option<GitCommitFile>,
    cancel: GitCancellation,
}
impl crate::git::GitReadJob<GitCommitChanges> for ReadJob {
    fn cancellation(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn run(
        self: Box<Self>,
    ) -> Result<GitObservation<GitCommitChanges>, octarium_api::BackendError> {
        self.controller
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .commit_changes(&self.target, &self.cancel)
    }
}
impl crate::git::GitReadJob<GitCommitDiff> for ReadJob {
    fn cancellation(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitDiff>, octarium_api::BackendError> {
        self.controller
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .commit_diff(&self.target, self.file.as_ref().unwrap(), &self.cancel)
    }
}
struct Host {
    pane: Entity<GitPane>,
    context: Entity<crate::git::context::GitContext>,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::div()
            .v_flex()
            .size_full()
            .child(self.context.clone())
            .child(gpui_kit::div().flex_1().min_h_0().child(self.pane.clone()))
    }
}
fn git(root: &std::path::Path, args: &[&str]) -> Vec<u8> {
    let out = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
#[gpui_kit::test]
async fn painted_changes_stage_unstage_and_open_without_touching_dirty_drafts(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    git(&root, &["init", "-b", "main"]);
    git(&root, &["config", "user.name", "Git UI test"]);
    git(&root, &["config", "user.email", "test@example.invalid"]);
    git(
        &root,
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "真实提交历史",
        ],
    );
    std::fs::write(root.join("new.txt"), "disk bytes\n").unwrap();
    let key = WorkspaceKey {
        backend: BackendId::parse("ui-controls").unwrap(),
        workspace: WorkspaceId::new(),
    };
    let calls = Arc::new(Mutex::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let dirty = Rc::new(Cell::new(true));
    let service = Arc::new(Service {
        controller: Arc::default(),
        root: root.clone(),
        key: key.clone(),
        calls: calls.clone(),
    });
    let capture = Rc::new(RefCell::new(None));
    let out = capture.clone();
    let opened_out = opened.clone();
    let dirty_out = dirty.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new_inactive(
                WorkspaceService::new(key.workspace.clone(), |_| Ok(Vec::new())),
                "repo",
                Vec::new(),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        let pane = cx.new(|cx| {
            GitPane::new(
                service.clone(),
                navigator,
                GitScope {
                    root: root.clone(),
                    workspace: key.clone(),
                },
                Rc::new(move |file, _, _| opened_out.borrow_mut().push(file)),
                Rc::new(move |_, _| dirty_out.get()),
                window,
                cx,
            )
        });
        pane.update(cx, |pane, cx| {
            pane.initialize(cx);
            pane.set_active(true, window, cx);
        });
        let context = cx.new(|cx| crate::git::context::GitContext::new(pane.clone(), cx));
        *out.borrow_mut() = Some((pane.clone(), context.clone()));
        let host = cx.new(|_| Host { pane, context });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let (pane, context) = capture.borrow().as_ref().unwrap().clone();
    let window = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(window, std::time::Duration::from_secs(8), |_, cx| {
        pane.read(cx).observation.is_some()
    })
    .await;
    let row_id = format!("worktree-{:?}", b"new.txt".as_slice());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.click("git-context-trigger", cx);
    });
    assert!(context.read_with(cx, |context, _| context.open));
    cx.wait_for(window, std::time::Duration::from_secs(3), |window, _| {
        window.try_find("git-context-details").is_some()
    })
    .await;
    cx.update(|window, cx| window.press("escape", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("git-status", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let status = window.find("git-status").bounds();
        let log = window.find("git-log").bounds();
        let branches = window.find("git-branches").bounds();
        let refresh = window.find("git-refresh").bounds();
        assert_eq!(status.center().y, log.center().y);
        assert_eq!(log.center().y, branches.center().y);
        assert_eq!(
            branches.center().y,
            refresh.center().y,
            "all four commands share the top row"
        );
        assert!(
            branches.right() <= refresh.left(),
            "refresh retains its own trailing lane"
        );
        let commit = window.find("git-commit");
        assert!(commit.label().unwrap().contains("Commit"));
        window.click("git-commit", cx);
        window.click(row_id.clone(), cx);
    });
    assert!(
        opened.borrow().is_empty(),
        "row click only selects; opening is explicit"
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("open-{row_id}"), cx);
    });
    assert_eq!(opened.borrow().len(), 1);
    cx.update(|window, cx| {
        let changes = pane.read(cx).changes.clone();
        changes.update(cx, |changes, cx| changes.focus(window, cx));
        window.render_frame(cx);
        window.press("enter", cx);
    });
    assert_eq!(
        opened.borrow().len(),
        2,
        "keyboard confirm opens the selected identity"
    );
    cx.update(|window, cx| {
        window.click(format!("mutate-{row_id}"), cx);
    });
    assert!(calls.lock().unwrap().is_empty());
    assert_eq!(
        pane.read_with(cx, |p, _| p.notice),
        Some(octarium_i18n::message::MessageId::GitDraftBlocked)
    );
    dirty.set(false);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("mutate-{row_id}"), cx);
    });
    cx.wait_for(window, std::time::Duration::from_secs(8), |_, cx| {
        pane.read(cx).pending.is_none()
            && pane
                .read(cx)
                .observation
                .as_ref()
                .unwrap()
                .value
                .status
                .paths
                .iter()
                .any(|p| p.index == GitChange::Added)
    })
    .await;
    assert_eq!(git(&root, &["show", ":new.txt"]), b"disk bytes\n");
    let staged = format!("index-{:?}", b"new.txt".as_slice());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.click(format!("mutate-{staged}"), cx);
    });
    cx.wait_for(window, std::time::Duration::from_secs(8), |_, cx| {
        pane.read(cx).pending.is_none()
            && pane
                .read(cx)
                .observation
                .as_ref()
                .unwrap()
                .value
                .status
                .paths
                .iter()
                .all(|p| p.index == GitChange::Unchanged)
    })
    .await;
    assert!(git(&root, &["ls-files", "-z"]).is_empty());
    assert_eq!(
        std::fs::read(root.join("new.txt")).unwrap(),
        b"disk bytes\n"
    );
    assert_eq!(calls.lock().unwrap().len(), 2);
    let oid = pane.read_with(cx, |pane, _| {
        pane.observation.as_ref().unwrap().value.log[0].oid.clone()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("git-log", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.try_find("git-log-content").is_some());
        assert!(window.try_find(format!("git-log-{oid}")).is_some());
        window.click(format!("git-copy-{oid}"), cx);
    });
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(oid.clone())
        )
    });
    cx.update(|window, cx| {
        window.click("git-branches", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.try_find("git-ref-refs/heads/main").is_some());
        window.click("git-copy-ref-refs/heads/main", cx);
    });
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("refs/heads/main".to_owned())
        )
    });
    // Publish a real nested committed file, then open its actual native-host
    // window through the painted log action (TestPlatform, no OS windows).
    std::fs::create_dir_all(root.join("src/deep")).unwrap();
    std::fs::write(root.join("src/deep/changed.rs"), "pub fn demo() {}\n").unwrap();
    std::fs::write(root.join("src/other.rs"), "pub fn other() {}\n").unwrap();
    git(&root, &["add", "src"]);
    git(
        &root,
        &["-c", "commit.gpgsign=false", "commit", "-m", "nested file"],
    );
    cx.update(|window, cx| pane.update(cx, |pane, cx| pane.refresh(window, cx)));
    cx.wait_for(window, std::time::Duration::from_secs(8), |_, cx| {
        pane.read(cx).pending.is_none()
            && pane.read(cx).observation.as_ref().unwrap().value.log[0].subject == "nested file"
    })
    .await;
    let latest = pane.read_with(cx, |pane, _| {
        pane.observation.as_ref().unwrap().value.log[0].oid.clone()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("git-log", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.click(format!("git-view-{latest}"), cx);
    });
    let diff = pane.read_with(cx, |pane, _| {
        pane.diff_windows.borrow()[0].1.upgrade().unwrap()
    });
    let diff_window = diff.read_with(cx, |diff, _| diff.test_window());
    cx.wait_for(diff_window, std::time::Duration::from_secs(8), |_, cx| {
        diff.read(cx).test_ready()
    })
    .await;
    let mut second = gpui_kit::VisualTestContext::from_window(diff_window, cx);
    second.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.try_find("commit-diff-window").is_some());
        assert!(
            window.try_find("commit-diff-sides").is_some(),
            "side-by-side is the default"
        );
        let old = window.find("diff-before-0").bounds();
        let new = window.find("diff-after-1").bounds();
        assert_eq!(old.top(), new.top());
        assert_eq!(old.bottom(), new.bottom());
        assert!(old.right() <= new.left());
        window.click("commit-copy-after", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("pub fn demo() {}\n".into())
        );
        window.click("commit-copy-before", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default(),
            String::new()
        );
        window.click("commit-diff-copy", cx);
        assert!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap()
                .contains("+pub fn demo() {}")
        );
    });
    second.update(|window, cx| {
        window.click(
            format!("commit-file-1-{:?}", b"src/other.rs".as_slice()),
            cx,
        )
    });
    second
        .wait_for(diff_window, std::time::Duration::from_secs(8), |_, cx| {
            diff.read(cx).test_ready()
        })
        .await;
    second.update(|window, cx| {
        window.render_frame(cx);
        window.click("commit-diff-copy", cx);
        assert!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap()
                .contains("+pub fn other() {}")
        );
    });
    second.update(|window, cx| window.click("commit-diff-close", cx));
    assert_eq!(
        pane.read_with(cx, |pane, _| pane.diff_windows.borrow().len()),
        1,
        "main owner remains intact after closing only its child window"
    );
}

struct NeverService;
impl GitService for NeverService {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        panic!("unexpected job")
    }
}
#[gpui_kit::test]
fn first_observation_requires_exact_workspace_and_stale_results_cannot_replace_owner(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let obs = snapshot();
    let key = obs.workspace.clone();
    let (pane, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new_inactive(
                WorkspaceService::new(key.workspace.clone(), |_| Ok(Vec::new())),
                "repo",
                Vec::new(),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        GitPane::new(
            Arc::new(NeverService),
            navigator,
            GitScope {
                root: "/repo".into(),
                workspace: key.clone(),
            },
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _| false),
            window,
            cx,
        )
    });
    pane.update_in(cx, |pane, window, cx| {
        pane.initialize(cx);
        let mut foreign = obs.clone();
        foreign.workspace.workspace = WorkspaceId::new();
        pane.apply(
            GitCompletion {
                mutation: None,
                observation: Ok(foreign),
            },
            window,
            cx,
        );
        assert!(pane.observation.is_none());
        assert_eq!(
            pane.error.as_ref().unwrap().code,
            octarium_api::ErrorCode::WrongBackend
        );
        pane.apply(
            GitCompletion {
                mutation: None,
                observation: Ok(obs.clone()),
            },
            window,
            cx,
        );
        assert_eq!(pane.observation.as_ref().unwrap().revision, 1);
        let mut stale = obs.clone();
        stale
            .value
            .status
            .paths
            .push(entry(b"wrong", GitChange::Added, GitChange::Unchanged));
        pane.apply(
            GitCompletion {
                mutation: None,
                observation: Ok(stale),
            },
            window,
            cx,
        );
        assert_eq!(
            pane.observation.as_ref().unwrap().value.status.paths.len(),
            0
        );
    });
}

#[derive(Default)]
struct Gate {
    released: bool,
    waker: Option<std::task::Waker>,
}
struct GateFuture(Arc<Mutex<Gate>>);
impl std::future::Future for GateFuture {
    type Output = ();
    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<()> {
        let mut gate = self.0.lock().unwrap();
        if gate.released {
            std::task::Poll::Ready(())
        } else {
            gate.waker = Some(cx.waker().clone());
            std::task::Poll::Pending
        }
    }
}
struct HeldService {
    release: Mutex<Option<Arc<Mutex<Gate>>>>,
    calls: Arc<AtomicUsize>,
    entered: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    observation: GitObservation<GitSnapshot>,
}
struct HeldJob {
    release: Option<Arc<Mutex<Gate>>>,
    entered: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    observation: GitObservation<GitSnapshot>,
}
impl GitService for HeldService {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        let sequence = self.calls.fetch_add(1, Ordering::SeqCst);
        let mut observation = self.observation.clone();
        observation.revision = sequence as u64 + 1;
        Box::new(HeldJob {
            release: self.release.lock().unwrap().take(),
            entered: self.entered.clone(),
            cancelled: self.cancelled.clone(),
            observation,
        })
    }
}
impl GitJob for HeldJob {
    fn cancellation(&self) -> GitCancel {
        let cancelled = self.cancelled.clone();
        Arc::new(move || {
            cancelled.store(true, Ordering::SeqCst);
        })
    }
    fn run(self: Box<Self>) -> GitCompletion {
        panic!("controlled job uses its future")
    }
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = GitCompletion> + Send>> {
        Box::pin(async move {
            self.entered.store(true, Ordering::SeqCst);
            if let Some(release) = self.release {
                GateFuture(release).await;
            }
            GitCompletion {
                mutation: None,
                observation: Ok(self.observation),
            }
        })
    }
}
#[gpui_kit::test]
async fn rapid_deactivate_reactivate_waits_for_original_physical_job_and_coalesces_refresh(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    let observation = snapshot();
    let key = observation.workspace.clone();
    let gate = Arc::new(Mutex::new(Gate::default()));
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    let service = Arc::new(HeldService {
        release: Mutex::new(Some(gate.clone())),
        calls: calls.clone(),
        entered: entered.clone(),
        cancelled: cancelled.clone(),
        observation,
    });
    let (pane, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new_inactive(
                WorkspaceService::new(key.workspace.clone(), |_| Ok(Vec::new())),
                "repo",
                Vec::new(),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        GitPane::new(
            service,
            navigator,
            GitScope {
                root: "/repo".into(),
                workspace: key,
            },
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _| false),
            window,
            cx,
        )
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    pane.update_in(cx, |pane, window, cx| {
        pane.initialize(cx);
        pane.set_active(true, window, cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(3), |_, _| {
        entered.load(Ordering::SeqCst)
    })
    .await;
    pane.update_in(cx, |pane, window, cx| {
        pane.set_active(false, window, cx);
        assert!(pane.pending.is_some());
        pane.set_active(true, window, cx);
        pane.refresh(window, cx);
    });
    assert!(cancelled.load(Ordering::SeqCst));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let waker = {
        let mut gate = gate.lock().unwrap();
        gate.released = true;
        gate.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
    cx.wait_for(handle, std::time::Duration::from_secs(5), |_, cx| {
        pane.read(cx)
            .observation
            .as_ref()
            .is_some_and(|o| o.revision == 2)
            && pane.read(cx).pending.is_none()
    })
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(pane.read_with(cx, |p, _| p.error.is_none()));
}
