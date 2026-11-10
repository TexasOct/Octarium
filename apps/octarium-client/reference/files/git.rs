//! Daemon-backed Git jobs; the client never executes Git locally.
mod remote;
pub(crate) use remote::DaemonGit;
