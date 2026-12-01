//! Git for the Files surface: the [`port`] seam the client adapts its Git lane
//! to, the [`reader`] that owns one latest read over it, and the [`setup`]
//! onboarding drafts for a root without a repository.
pub(crate) mod graph;
pub(crate) mod patch;
pub mod port;
pub mod reader;
pub mod setup;
