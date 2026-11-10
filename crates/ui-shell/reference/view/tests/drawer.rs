use std::{cell::RefCell, rc::Rc};

use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};

use super::{
    super::{DrawerPane, ShellAction, ShellPanelPreferences, SubagentsLauncher},
    support::{Child, bare_shell, shell},
};

#[gpui_kit::test]
fn git_is_a_top_level_peer_and_switching_retains_all_three_contents(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let git = cx.update(|_, cx| cx.new(|_| Child));
    let agents = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.set_git_drawer(Some(git.clone().into()), cx);
        view.set_subagents_drawer(Some(agents.clone().into()), cx);
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
    for id in [
        "drawer-menu-files",
        "drawer-menu-git",
        "drawer-menu-subagents",
    ] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.click(id, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            let files = window.find("drawer-menu-files").bounds();
            let git = window.find("drawer-menu-git").bounds();
            let agents = window.find("drawer-menu-subagents").bounds();
            assert_eq!(files.top(), git.top());
            assert_eq!(git.top(), agents.top());
            assert_eq!(files.size.height, git.size.height);
            assert_eq!(git.size.height, agents.size.height);
            let heading = window.find("drawer-heading").bounds();
            assert_eq!(
                heading.top(),
                window.find("conversation-chrome").bounds().bottom()
            );
            assert!(files.right() <= git.left() && git.right() <= agents.left());
            assert_eq!(window.find(id).checked(), Some(true));
        });
    }
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.git_drawer.as_ref().unwrap().entity_id(),
            git.entity_id()
        );
        assert_eq!(
            view.subagents_drawer.as_ref().unwrap().entity_id(),
            agents.entity_id()
        );
    });
}

#[gpui_kit::test]
fn the_drawer_track_is_inset_in_a_continuous_right_pane(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 360.,
                workspace_visible: true,
            },
            cx,
        );
        view.set_center_tabs(Some(browser.clone().into()), cx);
        view.set_subagents_drawer(Some(browser.into()), cx);
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.drawer_pane()),
        DrawerPane::Subagents,
        "arriving content opens the drawer on its own pane"
    );
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        let menu = window.find("drawer-menu").bounds();
        let card = window.find("subagents-drawer").bounds();
        let workspace = window.find("workspace-window").bounds();
        let band = window.find("conversation-chrome").bounds();
        let heading = window.find("drawer-heading").bounds();
        assert_eq!(heading.left(), card.left());
        assert_eq!(heading.right(), card.right());
        assert_eq!(heading.top(), band.bottom());
        assert_eq!(heading.bottom(), card.top());
        let dock_band = window.find("center-tab-band").bounds();
        assert_eq!(heading.top(), dock_band.top());
        assert_eq!(heading.bottom(), dock_band.bottom());
        let files = window.find("drawer-menu-files").bounds();
        let agents = window.find("drawer-menu-subagents").bounds();
        assert_eq!(files.size.height, agents.size.height);
        assert_eq!(files.center().y, agents.center().y);
        assert_eq!(
            menu.top() - heading.top(),
            heading.bottom() - menu.bottom() - gpui_kit::px(1.)
        );
        assert_eq!(files.top() - menu.top(), menu.bottom() - files.bottom());
        assert_eq!(agents.top() - menu.top(), menu.bottom() - agents.bottom());
        assert!(menu.left() > heading.left());
        assert!(menu.right() < heading.right(), "track hugs its two choices");
        assert!(menu.top() > heading.top() && menu.bottom() < heading.bottom());
        assert_eq!(heading.top(), crate::chrome::main_chrome_strip_height());
        assert_eq!(heading.bottom(), workspace.top());
        assert_eq!(card.bottom(), workspace.bottom());
    });
}

#[gpui_kit::test]
fn normal_drawer_preserves_visible_natural_label_widths_in_both_themes(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px};
    use octarium_ui_theme::{AppearancePreference, ThemePreset};
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 360.,
                workspace_visible: true,
            },
            cx,
        );
        view.set_subagents_drawer(Some(browser.into()), cx);
    });
    cx.simulate_resize(gpui_kit::size(px(1200.), px(900.)));
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for rem in [16., 20.] {
            for labels in [["Files", "Subagents"], ["文件", "子代理"]] {
                view.update(cx, |view, cx| {
                    view.labels.files = labels[0].into();
                    view.labels.subagents = labels[1].into();
                    cx.notify();
                });
                cx.update(|window, cx| {
                    octarium_ui_theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                    Theme::update(cx, |theme| theme.font_size = px(rem));
                    window.set_rem_size(px(rem));
                    window.render_frame(cx);
                    window.render_frame(cx);
                    let track = window.find("drawer-menu").bounds();
                    let heading = window.find("drawer-heading").bounds();
                    assert!(track.size.width < heading.size.width);
                    let text_style = window.text_style();
                    // Measure the real label lane: the icon and its gap must not
                    // masquerade as space available for the localized text.
                    for (id, label) in ["drawer-menu-files", "drawer-menu-subagents"]
                        .into_iter()
                        .zip(labels)
                    {
                        let shaped = window.text_system().shape_line(
                            label.into(),
                            octarium_ui_theme::typography::DOCK_TITLE
                                .size
                                .to_pixels(window.rem_size()),
                            &[text_style.to_run(label.len())],
                            None,
                        );
                        let bounds = window.find(id).bounds();
                        let label_bounds = window.find(format!("{id}-label")).bounds();
                        let label_width = label_bounds.size.width;
                        assert_eq!(
                            label_bounds.size.height,
                            octarium_ui_theme::typography::DOCK_TITLE
                                .line_height
                                .to_pixels(window.rem_size())
                        );
                        assert!(label_bounds.left() > bounds.left());
                        assert!(label_bounds.right() <= bounds.right());
                        assert!(
                            label_width + px(1.) >= shaped.width,
                            "{label}: visible {label_width:?}, shaped {:?}",
                            shaped.width
                        );
                        assert!(bounds.left() >= track.left() && bounds.right() <= track.right());
                    }
                });
            }
        }
    }
}

#[gpui_kit::test]
fn drawer_menu_switches_the_content_without_replacing_retained_views(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    let browser = browser.into();
    view.update(cx, |view, cx| {
        view.set_subagents_drawer(Some(browser), cx);
    });
    let files = view.read_with(cx, |view, _| {
        view.slots.workspace.as_ref().map(|view| view.entity_id())
    });
    let identity = view.read_with(cx, |view, _| {
        view.subagents_drawer.as_ref().map(|view| view.entity_id())
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| {
        assert_eq!(window.find("drawer-menu-files").label(), Some("Files"));
        assert_eq!(
            window.find("drawer-menu-files").role(),
            Some(gpui_kit::Role::Button)
        );
        assert_eq!(
            window.find("drawer-menu-subagents").label(),
            Some("Subagents")
        );
        window.click("drawer-menu-files", cx);
        // Pointer activation updates controlled state without claiming keyboard focus.
        window.render_frame(cx);
        assert_eq!(window.find("drawer-menu-files").checked(), Some(true));
        assert_eq!(window.find("drawer-menu-subagents").checked(), Some(false));
    });
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Files);
        assert_eq!(
            view.slots.workspace.as_ref().map(|view| view.entity_id()),
            files
        );
        assert_eq!(
            view.subagents_drawer.as_ref().map(|view| view.entity_id()),
            identity
        );
    });
    let focus = view.read_with(cx, |view, _| view.focus.clone());
    cx.update(|window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        for _ in 0..8 {
            if window.find("drawer-menu-files").focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        assert_eq!(window.find("drawer-menu-files").focused(), Some(true));
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(window.find("drawer-menu-subagents").focused(), Some(true));
        window.press("enter", cx);
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Subagents);
        assert_eq!(
            view.subagents_drawer.as_ref().map(|view| view.entity_id()),
            identity,
            "switching panes never rebuilds the retained browser"
        );
    });
    cx.update(|window, cx| {
        assert_eq!(window.find("drawer-menu-files").checked(), Some(false));
        assert_eq!(window.find("drawer-menu-subagents").checked(), Some(true));
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert_eq!(window.find("drawer-menu-files").focused(), Some(true));
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(window.find("drawer-menu-files").checked(), Some(true));
        assert_eq!(window.find("drawer-menu-subagents").checked(), Some(false));
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Files);
        assert_eq!(
            view.slots.workspace.as_ref().unwrap().entity_id(),
            files.unwrap()
        );
        assert_eq!(
            view.subagents_drawer.as_ref().unwrap().entity_id(),
            identity.unwrap()
        );
    });
}

#[gpui_kit::test]
fn narrow_drawer_contains_long_localized_segments_at_large_rem(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px, size};
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    let files_label = "工作区文件与目录浏览器完整名称";
    let subagents_label = "子代理运行状态与任务监控完整名称";
    view.update(cx, |view, cx| {
        view.labels.files = files_label.into();
        view.labels.subagents = subagents_label.into();
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 180.,
                workspace_visible: true,
            },
            cx,
        );
        view.set_subagents_drawer(Some(browser.clone().into()), cx);
        view.set_git_drawer(Some(browser.into()), cx);
    });
    cx.simulate_resize(size(px(1200.), px(900.)));
    cx.update(|window, cx| {
        for rem in [16., 20.] {
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.set_rem_size(px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            assert_eq!(window.rem_size(), px(rem));
            let heading = window.find("drawer-heading").bounds();
            let track = window.find("drawer-menu").bounds();
            let files = window.find("drawer-menu-files").bounds();
            let subagents = window.find("drawer-menu-subagents").bounds();
            let git = window.find("drawer-menu-git").bounds();
            assert_eq!(heading.size.width, px(180.));
            assert!(track.left() >= heading.left() && track.right() <= heading.right());
            assert!(track.top() >= heading.top() && track.bottom() <= heading.bottom());
            for bounds in [files, git, subagents] {
                assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
                assert!(bounds.left() >= track.left() && bounds.right() <= track.right());
                assert!(bounds.top() >= track.top() && bounds.bottom() <= track.bottom());
            }
            assert!(files.right() <= git.left());
            assert!(git.right() <= subagents.left());
            assert_eq!(window.find("drawer-menu-files").label(), Some(files_label));
            assert_eq!(
                window.find("drawer-menu-subagents").label(),
                Some(subagents_label)
            );
        }
    });
}

#[gpui_kit::test]
fn restoring_drawer_choice_preserves_content_without_emitting_placement(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            sink.borrow_mut().push(action.clone())
        })
    });
    view.update(cx, |view, cx| {
        view.set_subagents_drawer(Some(browser.clone().into()), cx);
        view.restore_drawer(DrawerPane::Files, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Files);
        assert_eq!(
            view.subagents_drawer.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
    });
    view.update(cx, |view, cx| {
        view.restore_drawer(DrawerPane::Subagents, cx)
    });
    assert!(
        events.borrow().is_empty(),
        "passive workspace restore must not issue a new host command"
    );
    view.update(cx, |view, cx| view.select_drawer(DrawerPane::Files, cx));
    assert!(matches!(
        &events.borrow()[..],
        [ShellAction::SelectDrawer(DrawerPane::Files)]
    ));
}

#[gpui_kit::test]
fn subagents_menu_stays_inside_the_drawer_without_a_duplicate_chrome_launcher(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shell(
        cx,
        Some(SubagentsLauncher {
            label: "Subagents".into(),
            count: 2,
            running: true,
            open: false,
        }),
    );
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            sink.borrow_mut().push(action.clone())
        })
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-workspace-files", cx);
        window.render_frame(cx);
    });
    cx.update(|window, _| {
        assert!(window.try_find("open-subagents").is_none());
        assert!(window.try_find("open-subagents-count").is_none());
        let menu = window.find("drawer-menu").bounds();
        let segment = window.find("drawer-menu-subagents").bounds();
        assert!(segment.left() >= menu.left() && segment.right() <= menu.right());
        assert!(segment.top() >= menu.top() && segment.bottom() <= menu.bottom());
    });
    cx.update(|window, cx| window.click("drawer-menu-subagents", cx));
    assert!(
        events
            .borrow()
            .iter()
            .any(|action| matches!(action, ShellAction::SelectDrawer(DrawerPane::Subagents))),
        "the menu forwards the host's drawer request: {:?}",
        events.borrow()
    );
}

#[gpui_kit::test]
fn unbound_context_omits_the_drawer_without_mutating_title_pane_or_preferences(
    cx: &mut TestAppContext,
) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.set_chrome_project(Some("Project".into()), cx);
        view.set_chrome_title("Workspace".into(), cx);
        view.set_subagents_drawer(Some(browser.into()), cx);
    });
    for visible in [true, false] {
        view.update(cx, |view, cx| {
            let mut panels = view.panel_preferences();
            panels.workspace_width = 260.;
            panels.workspace_visible = visible;
            view.adopt_panel_preferences(panels, cx);
            view.set_workspace_context_visible(false, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            for id in [
                "chrome-project",
                "chrome-title",
                "drawer-column",
                "toggle-workspace-files",
            ] {
                assert!(
                    window.try_find(id).is_none(),
                    "unbound context rendered {id}"
                );
            }
            assert!(window.find("window-brand").visible());
            assert!(window.find("toggle-sessions").visible());
        });
        view.update(cx, |view, cx| {
            assert_eq!(view.drawer_pane(), DrawerPane::Subagents);
            assert_eq!(view.panel_preferences().workspace_visible, visible);
            assert_eq!(view.panel_preferences().workspace_width, 260.);
            view.set_workspace_context_visible(true, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("chrome-project").label(), Some("Project"));
            assert_eq!(window.find("chrome-title").label(), Some("Workspace"));
            assert!(window.find("toggle-workspace-files").visible());
            if visible {
                assert!(window.find("drawer-column").visible());
            }
        });
    }
}
