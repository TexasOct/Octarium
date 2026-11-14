//! Read-only Git for the Files surface: the [`port`] seam the client adapts
//! its Git lane to, and the [`reader`] that owns one latest read over it.
pub mod port;
pub mod reader;
