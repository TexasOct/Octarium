//! Neutral controller tests.
//!
//! The GPUI test context is gone: a host seam (`crate::host::SessionHost`) plus the
//! fixtures here build a real Backend owner and drive the controller without a
//! renderer. Ported test bodies live beside the fixtures they use.

mod driver;
mod extension_answers;
mod harness;
mod owner;
mod runtime;

pub(crate) use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

pub(crate) use harness::{Probe, drain_all, open, resource_entity};
pub(crate) use octarium_domain::{SessionId, session::message::ExtensionMethod};

pub(crate) use crate::controller::{
    CommandFeedback, DrainResult, QueueAction, QueueTarget, SessionController,
};
