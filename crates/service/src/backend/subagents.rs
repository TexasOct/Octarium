//! Child-session history, inspection and command discovery ownership.

mod child_history;
mod inspection;

pub(in crate::backend) use child_history::ChildHistoryState;
pub(in crate::backend) use inspection::{PendingCommandDiscovery, PendingInspection};
