//! Application startup, lifecycle and log-shutdown values (renderer-neutral).
//!
//! Compiled surface: [`background`], [`instrumentation`], [`lifecycle`],
//! [`logging_shutdown`], [`ports`] and [`startup`]. The window root, hosting,
//! launch and persistence composition are kept as reference source but no longer
//! compiled (see the commented declarations below).
pub mod background;
pub mod instrumentation;
pub mod lifecycle;
pub use logging_shutdown::{
    LoggingShutdown, LoggingShutdownStatus, SHUTDOWN_BUDGET, ShutdownCallback,
};
mod logging_shutdown;
pub mod ports;
pub mod startup;

// Removed with the GPUI renderer (2026-11-09). Re-enabling needs `gpui-kit`,
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// `octarium-i18n`, `octarium-logging`, `octarium-pi`, `octarium-service`,
// `octarium-sessions`, `octarium-store` and the `octarium-ui-*` view crates.
//
// mod app;
// pub mod client;
// mod hosting;
// pub mod launch;
// pub mod persistence;
// pub use app::{AppView, RootStartupResources, init};
// pub use hosting::{preference_locale, shell_labels};
