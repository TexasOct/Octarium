//! Shell values that survive the renderer removal: persisted panel geometry and
//! toast/notice state. Application policy is supplied by the host.
mod geometry;
mod notices;

pub use geometry::ShellPanelPreferences;
pub use notices::{NoticeKind, ShellNotice, ShellState};

// Removed with the GPUI renderer (2026-11-09). The chrome band, drawer,
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// retained-slot and resize views are kept as reference source but are not
// compiled; re-enable the declarations below when the shell slice lands in NSH.
//
// Re-enabling them also needs `gpui-kit` (and `octarium-ui-theme`) back in
// Cargo.toml; they were dropped because nothing compiled uses them.
//
// mod chrome;
// mod view;
//
// use chrome::*;
// pub use chrome::{
//     app_window_options, main_chrome_gutter, main_chrome_radius, main_chrome_strip_height,
// };
// pub use view::*;
