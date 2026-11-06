//! Real popup controls: opening is a projection, never a Git operation.
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext as _, TestAppContext, px, size,
    test::{TestAppContextExt as _, TestWindowExt as _},
};
use octarium_api::git::*;
use octarium_domain::settings::locale::SupportedLocale;
use octarium_ui_theme::{AppearancePreference, ThemePreset};

use crate::{
    FilesNavigator, WorkspaceService,
    git::{GitJob, GitPane, GitScope, GitService, context::GitContext},
};
struct Never;
impl GitService for Never {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        panic!("opening context must not execute Git")
    }
}
#[gpui_kit::test]
async fn context_keeps_quiet_hierarchy_full_identity_copy_and_escape_across_themes(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let mut observation = super::snapshot();
    let key = observation.workspace.clone();
    let root = "/private/tmp/a-deliberately-long-project-path/demo-worktree";
    let reference = "refs/heads/feature/git-files-ui";
    observation.repository.worktree_root = root.into();
    observation.value.status.head.branch = Some("feature/git-files-ui".into());
    observation.value.status.head.oid = Some("a".repeat(40));
    for (name, current) in [("refs/heads/main", false), (reference, true)] {
        observation.value.branches.push(GitBranch {
            reference: name.into(),
            oid: "a".repeat(40),
            current,
            upstream: None,
            symbolic_target: None,
            remote: false,
        });
    }
    for (path, main) in [
        (
            "/private/tmp/a-deliberately-long-project-path/demo-main",
            true,
        ),
        (root, false),
    ] {
        observation.value.worktrees.push(GitWorktree {
            path: path.into(),
            head: Some("a".repeat(40)),
            branch: Some(reference.into()),
            main,
            bare: false,
            detached: false,
            locked: None,
            prunable: None,
            exists: true,
        });
    }
    observation.value.remotes.push(GitRemote {
        name: "origin".into(),
        fetch_urls: vec!["https://secret:credential@example.invalid/repo".into()],
        push_urls: vec![],
    });
    let retained = Rc::new(RefCell::new(None));
    let capture = retained.clone();
    let (_, visual) = cx.add_window_view(|window, cx| {
        let nav = cx.new(|cx| {
            FilesNavigator::new_inactive(
                WorkspaceService::new(key.workspace.clone(), |_| Ok(vec![])),
                "repo",
                vec![],
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        let pane = cx.new(|cx| {
            GitPane::new(
                Arc::new(Never),
                nav,
                GitScope {
                    root: root.into(),
                    workspace: key,
                },
                Rc::new(|_, _, _| {}),
                Rc::new(|_, _| false),
                window,
                cx,
            )
        });
        pane.update(cx, |pane, _| pane.observation = Some(Arc::new(observation)));
        let context = cx.new(|cx| GitContext::new(pane.clone(), cx));
        *capture.borrow_mut() = Some((pane, context.clone()));
        gpui_kit::component::Root::new(context, window, cx)
    });
    let (pane, context) = retained.borrow().as_ref().unwrap().clone();
    let handle = gpui_kit::VisualContext::window_handle(visual);
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
            for (width, rem) in [(480., 14.), (720., 18.)] {
                visual.simulate_resize(size(px(width), px(900.)));
                visual.update(|window, cx| {
                    octarium_ui_theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                    gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
                    window.set_rem_size(px(rem));
                    pane.update(cx, |pane, cx| pane.set_locale(locale, cx));
                    window.render_frame(cx);
                    window.render_frame(cx);
                    window.click("git-context-trigger", cx);
                });
                visual
                    .wait_for(handle, Duration::from_secs(3), |window, _| {
                        window.try_find("git-context-details").is_some()
                    })
                    .await;
                visual.update(|window, cx| {
                    let popup = window.find("git-context-details").bounds();
                    assert!(popup.left() >= px(0.) && popup.right() <= px(width));
                    assert_eq!(window.find("git-context-root").label(), Some(root));
                    let current = window.find(format!("git-context-ref-{reference}")).bounds();
                    let other = window.find("git-context-ref-refs/heads/main").bounds();
                    assert!(current.top() < other.top(), "current branch sorts first");
                    assert_eq!(
                        window
                            .find(format!("git-context-ref-name-{reference}"))
                            .label(),
                        Some(reference)
                    );
                    let copy = window
                        .find(format!("git-context-copy-ref-{reference}"))
                        .bounds();
                    assert!(copy.left() >= popup.left() && copy.right() <= popup.right());
                    window.click(format!("git-context-copy-ref-{reference}"), cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some(reference.to_owned())
                    );
                    window.click("git-context-copy-root", cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some(root.to_owned())
                    );
                    let remote = window.find("git-context-remote-origin");
                    assert_eq!(remote.label(), Some("origin"));
                    let tree_id = format!("git-context-tree-{:?}", std::path::Path::new(root));
                    let other_id = format!(
                        "git-context-tree-{:?}",
                        std::path::Path::new(
                            "/private/tmp/a-deliberately-long-project-path/demo-main"
                        )
                    );
                    assert!(
                        window.find(tree_id.clone()).bounds().top()
                            < window.find(other_id).bounds().top()
                    );
                    window.click(format!("{tree_id}-copy"), cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some(root.to_owned())
                    );
                    window.press("escape", cx);
                });
                visual
                    .wait_for(handle, Duration::from_secs(3), |window, _| {
                        window.try_find("git-context-details").is_none()
                    })
                    .await;
                assert!(!context.read_with(visual, |view, _| view.open));
            }
        }
    }
}
