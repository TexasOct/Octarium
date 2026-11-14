//! Native window material: the app-local BehindWindow surface plus its solid
//! fallback. Foreground content is never faded; only the background is tinted.
//!
//! Rebuild status: the AppKit `NSVisualEffectView` host is not installed yet, so
//! this slice draws the Modern shell tint as an opaque background. Wiring the native
//! view (and its live Reduce Transparency fallback) is the next step of this file;
//! callers keep the same `register`/`mount` contract either way.

use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, material as tokens};

/// Registers the native material host. The adapter does it at the executable
/// boundary; a host without it simply draws the solid fallback.
pub(crate) fn register(_components: &nsh_platform_macos::Components) {
    // TODO(material): install the BehindWindow `NSVisualEffectView` and restore the
    // host backing when Reduce Transparency is off.
}

/// The window's background layer, behind every pane.
pub(crate) fn mount() -> impl IntoElement {
    view()
        .absolute()
        .w_full()
        .h_full()
        .bg(style::tint(ColorRole::Shell, tokens::SHELL_TINT))
}
