//! Startup configuration and the public application entry point.

use gpui_kit::App;

/// Launch the GPUI window through the stable application entry point.
pub fn open_app(cx: &mut App) {
    crate::ui::open_app(cx);
}
