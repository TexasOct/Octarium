//! Application-owned foreground wake coordination.

mod app;
pub mod background;
pub mod client;
mod hosting;
pub mod launch;
pub mod lifecycle;
pub mod persistence;
pub mod ports;
pub mod startup;
pub use app::{AppView, RootStartupResources};
/// The application's locale policy and the shell copy it resolves, for hosts
/// that compose the initial window before preferences load.
pub use hosting::{preference_locale, shell_labels};
