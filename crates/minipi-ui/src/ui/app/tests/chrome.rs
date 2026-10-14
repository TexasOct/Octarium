use super::{ChromeHeader, ChromePlacement, app_window_options};
use crate::ui::shell::chrome::{MACOS_DRAG_MIN_WIDTH, MACOS_WORKSPACE_DRAG_MIN_WIDTH};

/// AppKit's standard window-button frame. The visible dot is centred inside it,
/// so the lights' centre line is this half-height below their origin.
#[cfg(target_os = "macos")]
const MACOS_TRAFFIC_LIGHT_FRAME_HEIGHT: gpui_kit::Pixels = gpui_kit::px(20.);

#[test]
fn chrome_placement_tracks_visible_outer_headers() {
    let cases = [
        (true, true, ChromeHeader::Sessions, ChromeHeader::Workspace),
        (
            true,
            false,
            ChromeHeader::Sessions,
            ChromeHeader::Conversation,
        ),
        (
            false,
            true,
            ChromeHeader::Conversation,
            ChromeHeader::Workspace,
        ),
        (
            false,
            false,
            ChromeHeader::Conversation,
            ChromeHeader::Conversation,
        ),
    ];

    for (navigator_visible, files_visible, macos_inset, windows_controls) in cases {
        let placement = ChromePlacement::for_workspace_shell(navigator_visible, files_visible);
        assert_eq!(placement.macos_inset, macos_inset);
        assert_eq!(placement.windows_controls, windows_controls);
        assert_eq!(
            placement.reserves_macos_inset(macos_inset),
            cfg!(target_os = "macos")
        );
        assert!(!placement.reserves_macos_inset(ChromeHeader::Workspace));
    }
}

#[test]
fn macos_spacer_reserves_grab_width_after_pane_controls() {
    // Sessions has a minimum width of 280, an 80px traffic-light inset and two
    // compact actions, so its drag region keeps a smaller floor than before.
    assert_eq!(MACOS_DRAG_MIN_WIDTH, gpui_kit::px(88.));
    assert_eq!(MACOS_WORKSPACE_DRAG_MIN_WIDTH, gpui_kit::px(136.));
}

#[gpui_kit::test]
fn visible_pane_headers_keep_separate_drag_hitboxes(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    let directory = tempfile::tempdir().unwrap();
    let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        super::register_test_service(&mut view.saved.metadata, &service);
        let surface = cx.new(|cx| {
            crate::ui::files::FilesSurface::new_manual(service, "workspace", [], window, cx)
                .unwrap()
        });
        view.install_files_surface(surface, window, cx);
        view.shell.shell_panels.session_width = 280.;
        view.shell.shell_panels.workspace_width = 180.;
    });
    for (sessions, files) in [(true, true), (true, false), (false, true), (false, false)] {
        view.update(cx, |view, cx| {
            view.shell.shell_panels.session_visible = sessions;
            view.shell.shell_panels.workspace_visible = files;
            cx.notify();
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            let conversation = window.find(ChromeHeader::Conversation.drag_region_id());
            assert!(conversation.bounds().size.width > gpui_kit::px(0.));
            #[cfg(target_os = "macos")]
            {
                let bounds = conversation.bounds();
                assert!(bounds.size.width >= MACOS_DRAG_MIN_WIDTH);
                // The rail toggle leads the whole title bar, before the drag
                // region, so it holds its place while the rail collapses.
                let sidebar_toggle = window.find("toggle-sessions").bounds();
                assert!(sidebar_toggle.right() <= bounds.left());
                if sessions {
                    let files_toggle = window.find("toggle-workspace-files").bounds();
                    assert!(bounds.right() <= files_toggle.left());
                } else {
                    // A collapsed rail hands its controls to this header.
                    let settings = window.find("settings").bounds();
                    assert!(bounds.right() <= settings.left());
                    assert!(
                        settings.right() <= window.find("toggle-workspace-files").bounds().left()
                    );
                }
                if !sessions {
                    assert!(bounds.left() >= crate::ui::shell::chrome::MACOS_TRAFFIC_LIGHT_INSET);
                }
            }
            if sessions {
                let region = window.find(ChromeHeader::Sessions.drag_region_id());
                assert!(region.bounds().size.width > gpui_kit::px(0.));
                #[cfg(target_os = "macos")]
                {
                    let bounds = region.bounds();
                    assert!(bounds.size.width >= MACOS_DRAG_MIN_WIDTH);
                    assert!(bounds.left() >= crate::ui::shell::chrome::MACOS_TRAFFIC_LIGHT_INSET);
                    assert!(bounds.right() <= window.find("settings").bounds().left());
                }
            } else {
                assert!(
                    window
                        .try_find(ChromeHeader::Sessions.drag_region_id())
                        .is_none()
                );
            }
            if files {
                // The file pane keeps no header of its own, so its card starts at
                // the pane inset on every side. The row appears only where it must
                // host native window controls, which macOS does not use.
                #[cfg(not(target_os = "windows"))]
                assert!(
                    window
                        .try_find(ChromeHeader::Workspace.drag_region_id())
                        .is_none(),
                    "the file pane renders no header row while it hosts no window controls"
                );
                #[cfg(target_os = "windows")]
                {
                    let region = window.find(ChromeHeader::Workspace.drag_region_id());
                    assert!(region.bounds().size.width >= MACOS_WORKSPACE_DRAG_MIN_WIDTH);
                }
            } else {
                assert!(
                    window
                        .try_find(ChromeHeader::Workspace.drag_region_id())
                        .is_none()
                );
            }
        });
    }
}

#[gpui_kit::test]
async fn sidebar_toggle_collapses_the_rail_and_keeps_its_controls_reachable(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::VisualContext as _;
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    // Stock Kit dialog fixtures settle their entrance animation on the first frame.
    cx.update(|cx| cx.set_reduce_motion(true));
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| {
            gpui_kit::component::Root::new(view, window, cx)
        });
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(600.)));
    view.update_in(cx, |view, _, cx| {
        // Neutralize persisted state so the fixture never reads a real store.
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        cx.notify();
    });
    // Regions are compared by bounds, not by the numeric `resizable-panel` scope:
    // the recursive dock emits that same identifier for its own panels.
    let conversation_left = |window: &mut gpui_kit::Window| {
        window
            .find(ChromeHeader::Conversation.drag_region_id())
            .bounds()
            .left()
    };
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.find("settings").bounds().left() < conversation_left(window),
            "the rail owns the appearance control while it is visible"
        );
    });
    cx.update(|window, cx| window.click("toggle-sessions", cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.shell.shell_panels.session_visible)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        // A collapsed rail hands its controls to the conversation header.
        assert!(
            window.find("settings").bounds().left() >= conversation_left(window),
            "collapsing the rail must move its controls into the conversation header"
        );
        assert!(window.try_find("settings").is_some());
        // The moved control still opens the appearance popover from its new home.
        window.click("settings", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(view.settings_dialog.open));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("appearance-page").is_some(),
            "the palette control opens its secondary window"
        );
        assert!(window.try_find("appearance-mode-dark").is_some());
        window.within("settings-footer").click("settings-done", cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, std::time::Duration::from_secs(1), |window, cx| {
        !gpui_kit::component::WindowExt::has_active_dialog(window, cx)
    })
    .await;
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-sessions", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.shell.shell_panels.session_visible)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.find("settings").bounds().left() < conversation_left(window),
            "the rail takes its controls back when it returns"
        );
    });
}

#[gpui_kit::test]
fn a_rescaled_drawer_returns_to_its_persisted_width(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        // Never touch a real store from a test.
        view.saved.persistence = None;
        // Pin the preference to the width the panel actually receives, so this
        // asserts the rescale restore rather than the `size_range` clamp.
        view.shell.shell_panels.session_width = 280.;
        view.shell.shell_panels.workspace_visible = true;
        cx.notify();
    });
    for _ in 0..2 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    let rail = view.read_with(cx, |view, cx| {
        view.shell.main_layout.read(cx).sizes()[0].as_f32()
    });

    // Drive the exact mutation the kit performs on a container resize: a
    // proportional rescale of every panel.
    view.update_in(cx, |view, window, cx| {
        view.shell.main_layout.update(cx, |state, cx| {
            state.resize_panel(0, gpui_kit::px(rail + 240.), window, cx);
        });
    });
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }

    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.shell.main_layout.read(cx).sizes()[0],
            gpui_kit::px(rail),
            "the shell must put a rescaled drawer back to its persisted width"
        );
        assert_eq!(view.shell.shell_panels.session_width, rail);
    });
}

#[gpui_kit::test]
fn dragging_the_divider_still_resizes_a_drawer(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        view.saved.persistence = None;
        cx.notify();
    });
    for _ in 0..2 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    let rail = view.read_with(cx, |view, cx| {
        view.shell.main_layout.read(cx).sizes()[0].as_f32()
    });
    let y = gpui_kit::px(420.);

    // The handle straddles the divider, so the boundary coordinate hits it.
    cx.update(|window, cx| {
        window.drag(
            gpui_kit::point(gpui_kit::px(rail), y),
            gpui_kit::point(gpui_kit::px(rail + 80.), y),
            cx,
        );
    });
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }

    view.read_with(cx, |view, cx| {
        let widened = view.shell.main_layout.read(cx).sizes()[0].as_f32();
        assert!(
            widened > rail,
            "dragging the divider must still widen the drawer: {rail} -> {widened}"
        );
    });
}

#[gpui_kit::test]
fn file_panel_heading_matches_the_pane_title_row(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        *slot.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        super::register_test_service(&mut view.saved.metadata, &service);
        let surface = cx.new(|cx| {
            crate::ui::files::FilesSurface::new_manual(service, "workspace", [], window, cx)
                .unwrap()
        });
        view.install_files_surface(surface, window, cx);
        view.shell.shell_panels.workspace_visible = true;
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let title_row = window
            .find("conversation-pane-heading")
            .bounds()
            .size
            .height;
        assert_eq!(
            title_row,
            crate::theme::sizing::PANE_HEADER_HEIGHT,
            "the pane title row changed: set PANE_HEADER_HEIGHT to match it"
        );
        assert_eq!(
            window.find("files-panel-heading").bounds().size.height,
            title_row - crate::theme::spacing::SM,
            "the detached file menu plus its top inset must match the pane title row"
        );
        assert_eq!(
            window.find("files-tree-navigator").bounds().top(),
            window.find("conversation-pane-heading").bounds().bottom() + crate::theme::spacing::SM,
            "the lower file card must start at the dock's title-row inset"
        );
    });
}

#[gpui_kit::test]
fn resizing_the_window_keeps_both_drawer_widths(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        view.shell.shell_panels.workspace_visible = true;
        cx.notify();
    });
    let settle = |cx: &mut gpui_kit::VisualTestContext| {
        for _ in 0..2 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
    };
    // Let the group settle at the initial window size before measuring.
    settle(cx);
    let widths = |view: &gpui_kit::Entity<crate::ui::app::AppView>,
                  cx: &mut gpui_kit::VisualTestContext| {
        view.read_with(cx, |view, _| {
            (
                view.shell.shell_panels.session_width,
                view.shell.shell_panels.workspace_width,
            )
        })
    };
    let before = widths(&view, cx);
    let rail_before = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("workspace-project-list").bounds().size.width
    });

    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1900.), gpui_kit::px(1100.)));
    settle(cx);

    // The drawers hold their width, so the center absorbs the new space and the
    // persisted widths never drift from a window resize.
    assert_eq!(
        widths(&view, cx),
        before,
        "a window resize must not rewrite the drawer widths"
    );
    let rail_after = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("workspace-project-list").bounds().size.width
    });
    assert_eq!(
        rail_after, rail_before,
        "the left drawer must keep its rendered width"
    );
}

#[test]
fn window_options_match_platform_chrome_strategy() {
    let options = app_window_options();
    let titlebar = options
        .titlebar
        .expect("normal windows have title-bar options");

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        assert!(titlebar.appears_transparent);
        assert!(options.app_owns_titlebar_drag);
    }

    #[cfg(target_os = "macos")]
    {
        // The lights must share the pane header's control row centre line: one SM
        // step of padding above the row, plus half of the row itself.
        let pad = crate::theme::spacing::SM.as_f32();
        let control_center = pad + (crate::theme::sizing::PANE_HEADER_HEIGHT.as_f32() - pad) / 2.0;
        let position = titlebar
            .traffic_light_position
            .expect("macOS windows place the traffic lights");
        assert_eq!(position.x, crate::ui::shell::chrome::MACOS_TRAFFIC_LIGHT_X);
        assert_eq!(
            position.y.as_f32() + MACOS_TRAFFIC_LIGHT_FRAME_HEIGHT.as_f32() / 2.0,
            control_center,
            "the traffic lights must share the header control row's centre line"
        );
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        assert!(!titlebar.appears_transparent);
        assert!(!options.app_owns_titlebar_drag);
    }
}
