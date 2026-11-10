//! Toolkit-neutral terminal values.
//!
//! Compiled surface: input encoding ([`input_protocol`]), frame snapshots
//! ([`frame`]), runtime settlement ([`runtime`]) and the PTY settlement policy
//! ([`settlement`]). No emulator view, widget or PTY host.
pub mod frame;
pub mod input_protocol;
pub mod runtime;
pub mod settlement;

// The PTY fixture stays available to a future surface's tests.
#[cfg(test)]
pub mod test_support;

// Removed with the GPUI renderer (2026-11-09): brand chrome, the lifecycle view,
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// the panel (grid/input/mouse/paint) and the panel registration are kept as
// reference source but are not compiled. Re-enabling needs `gpui-kit`,
// `octarium-domain`, `octarium-i18n`, `octarium-ui-framework`,
// `octarium-ui-theme` back in Cargo.toml, `autotests` re-enabled, and the
// `native_cell_paint` test plus `scroll_latency` example restored.
//
// pub mod brand;
// pub mod lifecycle;
// mod host;
// mod panel;
//
// pub use host::{register_terminal_kind, terminal_key, terminal_registration};
// pub use panel::TerminalPanel;
