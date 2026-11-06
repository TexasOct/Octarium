use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use octarium_api::git::{GitBranch, GitCommit, GitMutation};
use octarium_domain::settings::locale::SupportedLocale;

use super::snapshot;
use crate::{
    FilesNavigator, WorkspaceService,
    git::{GitJob, GitPane, GitScope, GitService},
};
struct Never;
impl GitService for Never {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        panic!("presentation must not execute Git")
    }
}

#[test]
fn commit_timestamp_is_real_utc_and_handles_out_of_range_values() {
    assert_eq!(
        crate::git::details::commit_date(0).as_deref(),
        Some("1970-01-01 00:00 UTC")
    );
    assert_eq!(
        crate::git::details::commit_date(1700000000).as_deref(),
        Some("2023-11-14 22:13 UTC")
    );
    assert!(crate::git::details::commit_date(i64::MAX).is_none());
}

#[gpui_kit::test]
fn compact_toolbar_modes_copy_and_metadata_survive_narrow_themes_and_locales(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{component::Theme, px, size};
    use octarium_ui_theme::{AppearancePreference, ThemePreset};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let mut observation = snapshot();
    let key = observation.workspace.clone();
    let oid = "a".repeat(40);
    observation.value.status.head.branch = Some("feature/a-long-current-branch-name".into());
    observation.value.status.head.oid = Some(oid.clone());
    observation.value.log.push(GitCommit {
        oid: oid.clone(),
        parents: Vec::new(),
        author: "一位名字比较长的开发者 / Developer".into(),
        committed_at: 1700000000,
        subject: "让当前 Git 面板保持清晰 · A deliberately long commit subject".into(),
    });
    for (reference, current, remote) in [
        ("refs/heads/feature/long-branch", true, false),
        ("refs/remotes/origin/feature/long-branch", false, true),
    ] {
        observation.value.branches.push(GitBranch {
            reference: reference.into(),
            oid: oid.clone(),
            current,
            remote,
            upstream: None,
            symbolic_target: None,
        });
    }
    let retained = Rc::new(RefCell::new(None));
    let captured = retained.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let nav = cx.new(|cx| {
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
                Arc::new(Never),
                nav,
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
        pane.update(cx, |pane, cx| {
            pane.initialize(cx);
            pane.active = true;
        });
        pane.update(cx, |pane, _| pane.observation = Some(Arc::new(observation)));
        *captured.borrow_mut() = Some(pane.clone());
        gpui_kit::component::Root::new(pane, window, cx)
    });
    let pane = retained.borrow().as_ref().unwrap().clone();
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
            for (width, rem) in [(180., 14.), (240., 14.), (360., 18.)] {
                cx.simulate_resize(size(px(width), px(700.)));
                cx.update(|window, cx| {
                    octarium_ui_theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                    Theme::update(cx, |theme| theme.font_size = px(rem));
                    window.set_rem_size(px(rem));
                    pane.update(cx, |pane, cx| pane.set_locale(locale, cx));
                    window.render_frame(cx);
                    window.render_frame(cx);
                    let toolbar = window.find("git-toolbar").bounds();
                    assert_eq!(
                        toolbar.top(),
                        window.find("files-git-pane").bounds().top(),
                        "no redundant title row above commands"
                    );
                    assert!(window.find("git-head").bounds().top() >= toolbar.bottom());
                    let buttons = ["git-status", "git-log", "git-branches", "git-refresh"]
                        .map(|id| window.find(id).bounds());
                    for button in buttons {
                        assert!(button.size.width > px(0.));
                        assert!(
                            button.left() >= toolbar.left() && button.right() <= toolbar.right()
                        );
                        assert_eq!(button.center().y, buttons[0].center().y);
                    }
                    for adjacent in buttons.windows(2) {
                        assert!(adjacent[0].right() <= adjacent[1].left());
                    }
                    window.click("git-log", cx);
                });
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window.render_frame(cx);
                    assert!(window.try_find(format!("git-date-{oid}")).is_some());
                    let row = window.find(format!("git-log-{oid}")).bounds();
                    let copy = window.find(format!("git-copy-{oid}")).bounds();
                    let date = window.find(format!("git-date-{oid}")).bounds();
                    assert!(
                        date.top() >= row.top() && date.bottom() <= row.bottom(),
                        "commit time stays inside its virtual row"
                    );
                    assert_eq!(
                        window.find(format!("git-subject-{oid}")).label(),
                        Some("让当前 Git 面板保持清晰 · A deliberately long commit subject")
                    );
                    assert_eq!(
                        window.find(format!("git-author-{oid}")).label(),
                        Some("一位名字比较长的开发者 / Developer")
                    );
                    assert!(
                        row.right() <= window.find("files-git-pane").bounds().right(),
                        "long commit rows stay inside the inspector"
                    );
                    assert!(
                        copy.left() >= row.left() && copy.right() <= row.right(),
                        "copy remains reachable in narrow views"
                    );
                    window.click(format!("git-copy-{oid}"), cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some(oid.clone())
                    );
                    window.click("git-branches", cx);
                });
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window.render_frame(cx);
                    assert!(
                        window
                            .try_find("git-ref-refs/heads/feature/long-branch")
                            .is_some()
                    );
                    assert!(
                        window
                            .try_find("git-ref-refs/remotes/origin/feature/long-branch")
                            .is_some()
                    );
                    for reference in [
                        "refs/heads/feature/long-branch",
                        "refs/remotes/origin/feature/long-branch",
                    ] {
                        let row = window.find(format!("git-ref-{reference}")).bounds();
                        let name = window.find(format!("git-ref-name-{reference}")).bounds();
                        let kind = window.find(format!("git-ref-kind-{reference}")).bounds();
                        let copy = window.find(format!("git-copy-ref-{reference}")).bounds();
                        let epsilon = px(1.) / window.scale_factor();
                        assert!(
                            (name.center().y - kind.center().y).abs() <= epsilon,
                            "local/remote metadata shares the branch-name row"
                        );
                        assert!((name.center().y - copy.center().y).abs() <= epsilon);
                        assert!(name.size.width > px(0.));
                        assert!(name.right() <= kind.left() && kind.right() <= copy.left());
                        assert!(copy.right() <= row.right(), "copy keeps a trailing lane");
                        assert_eq!(row.size.height, px(rem * 3.5), "no reserved heading row");
                    }
                    window.click("git-copy-ref-refs/heads/feature/long-branch", cx);
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|item| item.text()),
                        Some("refs/heads/feature/long-branch".into())
                    );
                });
            }
        }
    }
}
