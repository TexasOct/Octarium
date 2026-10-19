pub mod activity;
pub mod catalog;
pub mod command;
pub mod conversation;
pub mod event;
pub mod history;
pub mod identity;
pub mod message;
pub mod presentation;
pub mod projection;
pub mod prompt;
pub mod provenance;
pub mod subagents;

pub use prompt::{DraftMode, PromptImage};

#[cfg(test)]
mod tests;
