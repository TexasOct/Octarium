use minipi_domain as domain;
use minipi_i18n as i18n;
pub mod brand;
mod host;
mod panel;
pub use host::{register_terminal_kind, terminal_key, terminal_registration};
pub mod runtime;
pub use panel::TerminalPanel;

pub mod lifecycle;
pub mod settlement;

#[cfg(test)]
mod test_support;
