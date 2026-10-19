//! Retained shell presentation, with application policy supplied by the host.
mod chrome;
mod geometry;
mod notices;
mod view;

pub use chrome::{
    app_window_options, main_chrome_gutter, main_chrome_radius, main_chrome_strip_height,
};
pub use geometry::ShellPanelPreferences;
pub use notices::NoticeKind;
pub use view::*;

use chrome::*;
use notices::ShellState;
