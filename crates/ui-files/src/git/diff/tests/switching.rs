use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use gpui_kit::{
    TestAppContext,
    test::{TestAppContextExt as _, TestWindowExt as _},
};
use octarium_api::{BackendError, BackendId, ServiceId, WorkspaceKey, git::*};
use octarium_domain::{settings::locale::SupportedLocale, workspace::WorkspaceId};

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
fn target() -> GitCommitTarget {
    let backend = BackendId::parse("held-commit-diff").unwrap();
    GitCommitTarget {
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
    }
}
#[gpui_kit::test]
async fn latest_file_waits_for_cancelled_patch_and_closed_window_cannot_publish(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_ui_syntax::set_readonly_resources(
            octarium_ui_syntax::ResourceRegistry::bundled().unwrap(),
            None,
            None,
            cx,
        );
    });
    let target = target();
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
            view.update(cx, |view, cx| comparison(view, window, cx));
            window.render_frame(cx);
        })
        .unwrap();
    cx.wait_for(
        host.window(),
        std::time::Duration::from_secs(10),
        |_, cx| {
            view.read(cx)
                .syntax
                .as_ref()
                .is_some_and(|syntax| !syntax.colors().0.is_empty())
        },
    )
    .await;
    let replaced = view.read_with(cx, |view, _| view.syntax.as_ref().unwrap().test_owners());
    host.window()
        .update(cx, |_, window, cx| {
            view.update(cx, |view, cx| {
                let file = view.files[1].clone();
                view.select(file, window, cx);
                assert!(view.syntax.is_none());
            });
        })
        .unwrap();
    cx.run_until_parked();
    assert!(
        replaced.iter().all(|owner| owner.upgrade().is_none()),
        "selection drops the old source parsers rather than accepting delayed highlights"
    );
    let closing = host
        .window()
        .update(cx, |_, window, cx| {
            view.update(cx, |view, cx| comparison(view, window, cx));
            window.render_frame(cx);
            view.read(cx).syntax.as_ref().unwrap().test_owners()
        })
        .unwrap();
    host.window()
        .update(cx, |_, window, cx| {
            host.request_close(window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.closed && view.syntax.is_none()));
    assert!(
        closing.iter().all(|owner| owner.upgrade().is_none()),
        "native close releases pending syntax owners even while the view entity is retained"
    );
}

// Install only an already fenced immutable observation, just as the real read
// completion does. The parsers, rendering, theme changes and copy are real.
fn comparison(
    view: &mut CommitDiffWindow,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<CommitDiffWindow>,
) {
    let mut file = super::file(b"src/one/two/three/four/renamed.py");
    file.change = GitChange::Renamed;
    file.original_path = Some(GitPath::new(b"old.rs".to_vec()).unwrap());
    let source = "/* header\r\n\t雪\tstill comment\r\n*/\r\nfn demo() { let s = \"中文\"; }\r\n";
    let mut aligned = super::super::alignment::align(source.into(), source.into(), "").unwrap();
    aligned.measure(
        cx.text_system().clone(),
        octarium_ui_theme::fonts::family(octarium_ui_theme::fonts::FontTarget::File, cx),
        window.rem_size(),
    );
    view.files = Arc::new(vec![file.clone(), super::file(b"root.rs")]);
    view.lookup = std::rc::Rc::new(
        view.files
            .iter()
            .enumerate()
            .map(|(ix, f)| (super::super::tree::file_id(ix, f), ix))
            .collect(),
    );
    view.tree.update(cx, |tree, cx| {
        tree.set_items(super::super::tree::items(&view.files), cx)
    });
    view.selected = Some(file.clone());
    view.apply(
        super::super::ReadOutcome::Patch(
            Box::new(file.clone()),
            Ok(observation(
                &view.target,
                GitCommitDiff {
                    oid: view.target.commit.oid.clone(),
                    base: None,
                    file,
                    content: GitDiffContent::Sides {
                        before: source.into(),
                        after: source.into(),
                        patch: "captured patch\r\n".into(),
                    },
                },
            )),
            Some(Ok(Box::new(aligned))),
        ),
        window,
        cx,
    );
}

#[gpui_kit::test]
async fn painted_sides_use_whole_source_syntax_and_tree_matches_drawer(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use gpui_kit::{AppContext as _, component::Theme, px, size};
    use octarium_ui_theme::{AppearancePreference, ThemePreset};
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_ui_syntax::set_readonly_resources(
            octarium_ui_syntax::ResourceRegistry::bundled().unwrap(),
            None,
            None,
            cx,
        );
    });
    let target = target();
    let service = Arc::new(Service {
        target: target.clone(),
        files: vec![],
        gate: Default::default(),
        calls: Default::default(),
        cancelled: Default::default(),
    });
    let retained = Rc::new(RefCell::new(None));
    let captured = retained.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            CommitDiffWindow::new_docked(service, target, SupportedLocale::EnUs, window, cx)
        });
        view.update(cx, |view, cx| comparison(view, window, cx));
        *captured.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = retained.borrow().as_ref().unwrap().clone();
    let window = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(window, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax.as_ref().is_some_and(|syntax| {
            let (before, after) = syntax.colors();
            !before.is_empty() && !after.is_empty()
        })
    })
    .await;
    let light = view.read_with(cx, |view, _| view.syntax.as_ref().unwrap().colors());
    assert_ne!(
        light.0, light.1,
        "renamed sides detect old .rs and new .py independently"
    );
    view.read_with(cx, |view, _| {
        let aligned = view.aligned.as_ref().unwrap();
        let (text, spans) = super::super::sides::line_text(
            &aligned.before,
            aligned.rows[1].before.as_ref(),
            &light.0,
        );
        assert_eq!(text.as_ref(), "    雪    still comment");
        assert_eq!(
            spans.len(),
            1,
            "block-comment context crosses original source lines"
        );
        for colors in [&light.0, &light.1] {
            assert!(colors.len() > 3);
            for (_, style) in colors.iter() {
                assert_eq!(
                    *style,
                    gpui_kit::HighlightStyle {
                        color: style.color,
                        ..Default::default()
                    }
                );
            }
        }
    });
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for (width, rem) in [(1100., 14.), (1100., 18.), (720., 18.)] {
            cx.simulate_resize(size(px(width), px(700.)));
            cx.update(|window, cx| {
                octarium_ui_theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                Theme::update(cx, |theme| theme.font_size = px(rem));
                window.set_rem_size(px(rem));
                window.render_frame(cx);
                window.render_frame(cx);
                let id = view.read(cx).files[0].clone();
                let leaf = super::super::tree::file_id(0, &id);
                let root = format!("commit-dir-{:?}", b"src".as_slice());
                let icon = window.find(format!("commit-tree-icon-{leaf}")).bounds();
                let root_icon = window.find(format!("commit-tree-icon-{root}")).bounds();
                let epsilon = px(1.) / window.scale_factor();
                assert!(
                    (icon.left() - root_icon.left() - px(5. * 0.5 * rem)).abs() <= epsilon,
                    "real folder depths use the drawer's half-rem step"
                );
                let row = window.find(leaf.clone()).bounds();
                let name = window.find(format!("commit-tree-name-{leaf}")).bounds();
                let badge = window.find(format!("commit-tree-status-{leaf}")).bounds();
                assert_eq!(row.size.height, typography_height(rem));
                assert!(name.size.width > px(0.) && name.right() <= badge.left());
                assert!(badge.right() <= row.right());
                assert!((icon.center().y - name.center().y).abs() <= epsilon);
                let old = window.find("diff-before-2").bounds();
                let new = window.find("diff-after-2").bounds();
                assert_eq!(old.top(), new.top());
                assert_eq!(old.bottom(), new.bottom());
                window.click("commit-copy-before", cx);
                assert_eq!(
                    cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
                    Some(view.read(cx).aligned.as_ref().unwrap().before.as_ref())
                );
                window.click("commit-diff-copy", cx);
                assert_eq!(
                    cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
                    Some("captured patch\r\n")
                );
            });
        }
    }
    let dark = view.read_with(cx, |view, _| view.syntax.as_ref().unwrap().colors());
    assert_ne!(
        light.0, dark.0,
        "selected palette recolors retained source scopes"
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        let repeated = view.read(cx).syntax.as_ref().unwrap().colors();
        assert!(Arc::ptr_eq(&dark.0, &repeated.0));
        assert!(Arc::ptr_eq(&dark.1, &repeated.1));
        window.click("commit-diff-mode", cx);
        assert!(
            view.read(cx).unified,
            "the real mode control switches the retained view"
        );
        assert!(view.read(cx).document.is_some() && view.read(cx).pending.is_none());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("commit-diff-content").is_some());
        window.click("commit-diff-mode", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let root = format!("commit-dir-{:?}", b"src".as_slice());
        window.click(root, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let leaf = super::super::tree::file_id(0, &view.read(cx).files[0]);
        assert!(
            window.try_find(leaf).is_none(),
            "folder disclosure is still owned by Tree"
        );
        view.update(cx, |view, _| view.retire());
        assert!(
            view.read(cx).syntax.is_none(),
            "retiring the docked page releases both parsers"
        );
    });
}

fn typography_height(rem: f32) -> gpui_kit::Pixels {
    octarium_ui_theme::typography::INTERFACE_CONTROL_HEIGHT.to_pixels(gpui_kit::px(rem))
}
