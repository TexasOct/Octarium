use super::app_window_options;
use crate::chrome::MACOS_DRAG_MIN_WIDTH;

/// AppKit's standard window-button frame. The visible dot is centred inside it,
/// so the lights' centre line is this half-height below their origin.
#[cfg(target_os = "macos")]
const MACOS_TRAFFIC_LIGHT_FRAME_HEIGHT: gpui_kit::Pixels = gpui_kit::px(20.);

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
        // The lights must share the pane header's control row centre line: one SM
        // step of padding above the row, plus half of the row itself.
        let pad = minipi_ui::theme::spacing::SM.as_f32();
        let control_center =
            pad + (minipi_ui::theme::sizing::PANE_HEADER_HEIGHT.as_f32() - pad) / 2.0;
        let position = titlebar
            .traffic_light_position
            .expect("macOS windows place the traffic lights");
        assert_eq!(position.x, crate::chrome::MACOS_TRAFFIC_LIGHT_X);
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
