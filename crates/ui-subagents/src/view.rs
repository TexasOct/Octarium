//! The Subagents NSH views: inventory pane, details, child reading.
mod copy;
mod details;
mod panel;
mod reading;

pub use copy::SubagentsCopy;
pub use panel::{Inspect, Scope, Source, subagents_panel_localized};
