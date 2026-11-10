use gpui_kit::{TestAppContext, test::TestWindowExt as _};

use super::{super::ShellPanelPreferences, support::bare_shell};

#[gpui_kit::test]
fn continuous_panes_fill_their_slots_and_share_one_top(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    view.update(cx, |view, cx| {
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 360.,
                workspace_visible: true,
            },
            cx,
        )
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.render_frame(cx));
    let width = gpui_kit::px(1200.);
    cx.update(|window, _| {
        let sessions = window.find("sessions-pane").bounds();
        let workspace = window.find("workspace-window").bounds();
        let drawer = window.find("subagents-drawer").bounds();
        // No nested card gutters: panes touch at the resize boundary and
        // extend to the window edges, retaining their independent columns.
        assert_eq!(sessions.top(), workspace.top());
        assert_eq!(sessions.top(), window.find("drawer-heading").bounds().top());
        assert_eq!(
            drawer.top(),
            window.find("drawer-heading").bounds().bottom()
        );
        assert_eq!(sessions.top(), crate::chrome::main_chrome_strip_height());
        assert_eq!(sessions.bottom(), workspace.bottom());
        assert_eq!(sessions.bottom(), drawer.bottom());
        assert_eq!(sessions.left(), gpui_kit::px(0.));
        assert_eq!(workspace.left(), sessions.right());
        assert_eq!(drawer.left(), workspace.right());
        assert_eq!(width, drawer.right());
        assert_eq!(
            width - drawer.right(),
            gpui_kit::px(900.) - drawer.bottom(),
            "drawer right and bottom window margins match"
        );
    });
}

#[gpui_kit::test]
fn workspace_toggle_and_navigator_footer_keep_their_owners(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
    for (visible, files_visible) in [(true, true), (false, true), (true, false), (false, false)] {
        view.update(cx, |view, cx| {
            let mut preferences = view.panel_preferences();
            preferences.session_visible = visible;
            preferences.workspace_visible = files_visible;
            preferences.workspace_width = 360.;
            view.adopt_panel_preferences(preferences, cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert!(window.try_find("create-session").is_none());
            let toggle = window.find("toggle-sessions").bounds();
            let workspace = window.find("workspace-window").bounds();
            assert_eq!(
                toggle.top(),
                window.find("toggle-workspace-files").bounds().top()
            );
            assert!(
                toggle.left() >= gpui_kit::px(0.),
                "visible={visible}: toggle={toggle:?}, workspace={workspace:?}"
            );
            assert!(toggle.right() < workspace.right());
            let chrome = window.find("conversation-chrome").bounds();
            assert_eq!(chrome.left(), gpui_kit::px(0.));
            assert_eq!(chrome.right(), gpui_kit::px(1400.));
            assert_eq!(chrome.bottom(), workspace.top());
            assert_eq!(window.try_find("open-settings").is_some(), visible);
            if visible {
                let footer = window.find("navigator-footer").bounds();
                let settings = window.find("open-settings").bounds();
                let navigator = window.find("sessions-pane").bounds();
                assert_eq!(footer.bottom(), navigator.bottom());
                assert!(settings.top() >= footer.top());
            }
        });
    }
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn fullscreen_preserves_global_band_and_only_releases_native_clearance(cx: &mut TestAppContext) {
    let (_, cx) = bare_shell(cx);
    cx.update(|window, cx| window.render_frame(cx));
    let normal = cx.update(|window, _| window.find("sessions-pane").bounds());
    for fullscreen in [true, false] {
        cx.update(|window, cx| {
            window.toggle_fullscreen();
            assert_eq!(window.is_fullscreen(), fullscreen);
            window.render_frame(cx);
        });
        cx.update(|window, _| {
            let navigator = window.find("sessions-pane").bounds();
            assert_eq!(navigator.bottom(), normal.bottom());
            assert_eq!(navigator.top(), normal.top());
            assert_eq!(window.find("workspace-window").bounds().top(), normal.top());
            let brand = window.find("window-brand").bounds();
            if fullscreen {
                assert!(brand.left() < crate::chrome::MACOS_TRAFFIC_LIGHT_INSET);
            } else {
                assert!(brand.left() >= crate::chrome::MACOS_TRAFFIC_LIGHT_INSET);
            }
        });
    }
}
