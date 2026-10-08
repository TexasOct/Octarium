#![recursion_limit = "512"]

pub mod app;
use minipi_backend::{files, persistence, sessions, settings, workspaces};
use minipi_domain as domain;
use minipi_i18n as i18n;
use minipi_pi as pi;
pub mod theme;
pub mod ui;
