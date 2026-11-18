//! Opt-in atomic admission for runtime preview growth.
//!
//! [`SessionResource::try_route_runtime_event`] preflights a growing
//! `Session(MessageStart)`/`Session(MessageUpdate)` against the domain's fixed
//! default preview budget before entering the legacy routing path. This is an
//! additive seam: production callers still use
//! [`SessionResource::route_runtime_event`], non-growth events are unchanged,
//! and a rejected growth event is returned exactly as received.
//! [`SessionResource::check_runtime_event_admission`] exposes the same fixed
//! default preflight as a borrowed, read-only check so a queue can admit its
//! front event without transferring it on rejection.

use crate::{
    domain::session::projection::{PreviewBudget, PreviewUsage},
    runtime::RuntimeEvent,
};

/// Rejected preview growth carrying the exact original envelope and observed
/// demand.
#[derive(Debug)]
pub struct RuntimePreviewAdmissionError {
    pub event: RuntimeEvent,
    pub required: PreviewUsage,
    pub budget: PreviewBudget,
}

#[cfg(test)]
mod tests;
