mod app;
mod components;
pub(crate) mod files;
mod launch;
mod sessions;
mod settings;
mod shell;
mod workspace;

#[cfg(test)]
mod test_support;

pub use launch::open_app;
