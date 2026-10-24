//! Shared retained editor syntax and application resource service.
mod adapter;
mod service;
pub use adapter::{EditorSyntax, SyntaxAppearance, SyntaxDispatch, SyntaxReply};
pub use service::{ResourceChanged, SyntaxResources};

#[cfg(test)]
mod tests;
