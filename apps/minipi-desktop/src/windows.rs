//! Native window construction over the captured application resources.
mod native;

pub use native::{NativeStartup, open, open_with_logger, open_with_logging_lifetime};
