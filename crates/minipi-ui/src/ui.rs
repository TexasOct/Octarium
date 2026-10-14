pub(crate) mod files;
pub(crate) mod syntax;

mod app;
mod components;
mod launch;
mod sessions;
mod settings;
mod shell;
mod subagents;
mod terminal;
mod workspace;

#[cfg(test)]
mod test_support;

pub use launch::open_app;
