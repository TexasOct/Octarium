use super::{ChromeHeader, ChromePlacement, app_window_options};
use crate::ui::shell::chrome::{MACOS_DRAG_MIN_WIDTH, MACOS_WORKSPACE_DRAG_MIN_WIDTH};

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
    // Sessions has a minimum width of 280, an 80px traffic-light inset and
    // one compact action. Its remaining spacer must not collapse to a sliver.
    assert_eq!(MACOS_DRAG_MIN_WIDTH, gpui_kit::px(136.));
    assert_eq!(MACOS_WORKSPACE_DRAG_MIN_WIDTH, gpui_kit::px(136.));
}

#[gpui_kit::test]
fn visible_pane_headers_keep_separate_drag_hitboxes(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::app::AppView;
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(AppView::new);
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
                assert!(bounds.right() <= window.find("locale-selector").bounds().left());
                assert!(bounds.right() <= window.find("new-session").bounds().left());
                assert!(bounds.right() <= window.find("toggle-workspace-files").bounds().left());
                assert!(bounds.right() <= window.find("refresh-workspace-files").bounds().left());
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
                    assert!(bounds.right() <= window.find("appearance").bounds().left());
                }
            } else {
                assert!(
                    window
                        .try_find(ChromeHeader::Sessions.drag_region_id())
                        .is_none()
                );
            }
            if files {
                let region = window.find(ChromeHeader::Workspace.drag_region_id());
                assert!(region.bounds().size.width > gpui_kit::px(0.));
                #[cfg(target_os = "macos")]
                assert!(region.bounds().size.width >= MACOS_WORKSPACE_DRAG_MIN_WIDTH);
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

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        assert!(!titlebar.appears_transparent);
        assert!(!options.app_owns_titlebar_drag);
    }
}
