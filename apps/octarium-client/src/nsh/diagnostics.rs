//! Opt-in measurement harnesses. Nothing here runs on a normal startup, and
//! no production owner depends on these modules for its behavior.
#[cfg(feature = "scroll-memory")]
pub(crate) mod scroll_memory;
