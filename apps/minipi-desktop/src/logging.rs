//! Process-owned logging lifetime shared by native close and shutdown fallback.
mod lifetime;

pub use lifetime::LoggingLifetime;
