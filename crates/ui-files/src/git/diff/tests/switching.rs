use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use gpui_kit::{TestAppContext, test::TestAppContextExt as _};
use minipi_api::{BackendError, BackendId, ServiceId, WorkspaceKey, git::*};
use minipi_domain::{settings::locale::SupportedLocale, workspace::WorkspaceId};

use super::super::CommitDiffWindow;
use crate::git::{GitCancel, GitJob, GitReadJob, GitService};

#[derive(Default)]
struct Gate {
    released: bool,
    waker: Option<std::task::Waker>,
}
struct Wait(Arc<Mutex<Gate>>);
impl std::future::Future for Wait {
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
struct Service {
    target: GitCommitTarget,
    files: Vec<GitCommitFile>,
    gate: Arc<Mutex<Gate>>,
    calls: Arc<AtomicUsize>,
    cancelled: Arc<AtomicBool>,
}
fn observation<T>(target: &GitCommitTarget, value: T) -> GitObservation<T> {
    GitObservation {
        service: target.service.clone(),
        workspace: target.workspace.clone(),
        repository: target.repository.clone(),
        revision: 1,
        observed_at: std::time::SystemTime::now(),
        value,
    }
}
struct Ready(GitObservation<GitCommitChanges>);
impl GitReadJob<GitCommitChanges> for Ready {
    fn cancellation(&self) -> GitCancel {
        Arc::new(|| {})
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitChanges>, BackendError> {
        Ok(self.0)
    }
}
struct Patch {
    target: GitCommitTarget,
    file: GitCommitFile,
    gate: Option<Arc<Mutex<Gate>>>,
    cancelled: Arc<AtomicBool>,
}
impl GitReadJob<GitCommitDiff> for Patch {
    fn cancellation(&self) -> GitCancel {
        let flag = self.cancelled.clone();
        Arc::new(move || {
            flag.store(true, Ordering::SeqCst);
        })
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitDiff>, BackendError> {
        panic!("controlled completion uses its future")
    }
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<GitObservation<GitCommitDiff>, BackendError>>
                + Send,
        >,
    > {
        Box::pin(async move {
            if let Some(gate) = self.gate {
                Wait(gate).await;
            }
            let source = format!("+{}\n", String::from_utf8_lossy(self.file.path.as_bytes()));
            Ok(observation(
                &self.target,
                GitCommitDiff {
                    oid: self.target.commit.oid.clone(),
                    base: None,
                    file: self.file,
                    content: GitDiffContent::Text(source),
                },
            ))
        })
    }
}
impl GitService for Service {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        panic!("diff must not refresh status")
    }
    fn prepare_commit_files(
        &self,
        target: GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<GitCommitChanges>>, BackendError> {
        assert_eq!(target, self.target);
        Ok(Box::new(Ready(observation(
            &target,
            GitCommitChanges {
                commit: target.commit.clone(),
                base: None,
                files: self.files.clone(),
            },
        ))))
    }
    fn prepare_commit_diff(
        &self,
        target: GitCommitTarget,
        file: GitCommitFile,
    ) -> Result<Box<dyn GitReadJob<GitCommitDiff>>, BackendError> {
        let sequence = self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Patch {
            target,
            file,
            gate: (sequence == 0).then(|| self.gate.clone()),
            cancelled: self.cancelled.clone(),
        }))
    }
}
#[gpui_kit::test]
async fn latest_file_waits_for_cancelled_patch_and_closed_window_cannot_publish(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
    });
    let backend = BackendId::parse("held-commit-diff").unwrap();
    let target = GitCommitTarget {
        service: ServiceId {
            backend: backend.clone(),
            epoch: 1,
        },
        workspace: WorkspaceKey {
            backend,
            workspace: WorkspaceId::new(),
        },
        repository: GitRepository {
            common_directory: "/repo/.git".into(),
            git_directory: "/repo/.git".into(),
            worktree_root: "/repo".into(),
            workspace_root: "/repo".into(),
        },
        commit: GitCommit {
            oid: "a".repeat(40),
            parents: vec![],
            author: "Test".into(),
            committed_at: 0,
            subject: "captured commit".into(),
        },
    };
    let files = vec![super::file(b"first"), super::file(b"nested/second")];
    let gate = Arc::new(Mutex::new(Gate::default()));
    let calls = Arc::new(AtomicUsize::new(0));
    let cancelled = Arc::new(AtomicBool::new(false));
    let service = Arc::new(Service {
        target: target.clone(),
        files: files.clone(),
        gate: gate.clone(),
        calls: calls.clone(),
        cancelled: cancelled.clone(),
    });
    let (host, view) =
        cx.update(|cx| CommitDiffWindow::open(service, target, SupportedLocale::EnUs, cx).unwrap());
    cx.wait_for(host.window(), std::time::Duration::from_secs(3), |_, _| {
        calls.load(Ordering::SeqCst) == 1
    })
    .await;
    host.window()
        .update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.select(files[1].clone(), window, cx))
        })
        .unwrap();
    assert!(cancelled.load(Ordering::SeqCst));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "original worker remains the sole pending read"
    );
    let waker = {
        let mut gate = gate.lock().unwrap();
        gate.released = true;
        gate.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
    cx.wait_for(host.window(), std::time::Duration::from_secs(5), |_, cx| {
        view.read(cx)
            .document
            .as_ref()
            .is_some_and(|doc| doc.source().as_ref() == "+nested/second\n")
    })
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    host.window()
        .update(cx, |_, window, cx| {
            host.request_close(window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.closed));
}
