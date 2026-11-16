//! Terminal-agent ownership, admission and event ingress.

pub(in crate::backend) mod agents;

pub(in crate::backend) use agents::{Inbox, Run, Sender, channel};
