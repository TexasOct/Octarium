use super::{MACOS_DRAG_MIN_WIDTH, app_window_options};

#[test]
fn macos_spacer_reserves_grab_width_after_pane_controls() {
    // One band, one drag region: it keeps the 88 px floor the preview's pane
    // headers pinned, and the tab row to its right is what grows instead.
    assert_eq!(MACOS_DRAG_MIN_WIDTH, gpui_kit::px(88.));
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
        let control_center =
            (super::MAIN_CHROME_HEIGHT - super::MAIN_CHROME_DIVIDER_HEIGHT).as_f32() / 2.;
        let position = titlebar
            .traffic_light_position
            .expect("macOS windows place the traffic lights");
        assert_eq!(position.x, super::MACOS_TRAFFIC_LIGHT_X);
        // AppKit's standard buttons have a 14 pt frame. Keep this independent
        // of the production metric so an incorrect frame height cannot pass.
        assert_eq!(
            position.y.as_f32() + 7.,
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
