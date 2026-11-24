//! Bounded saved-history payload admission.
//!
//! A candidate page may replace the displayed reading only when it fits the
//! entry bound and repeats no native identity; a failure leaves the displayed
//! payload untouched. The retained window itself lives in the parent module.

use std::collections::HashSet;

use octarium_domain::session::history::SessionEntry;

/// Display retention is bounded by entry count and keeps complete payloads.
pub const MAX_WINDOW_ENTRIES: usize = 4096;

/// Admission failure for one window operation. The caller maps this to a
/// product error code and never changes displayed payloads on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmissionError {
    Backpressure,
    Invalid,
    Disconnected,
}

/// Admit a candidate payload only if it fits the entry bound and no native
/// identity repeats. Callers check before cloning.
pub fn checked_entries<'a>(
    entries: impl Iterator<Item = &'a SessionEntry>,
) -> Result<Vec<SessionEntry>, AdmissionError> {
    let mut references = Vec::new();
    let mut ids = HashSet::new();
    for entry in entries {
        if references.len() >= MAX_WINDOW_ENTRIES {
            return Err(AdmissionError::Backpressure);
        }
        if let Some(id) = entry.meta.id.as_deref()
            && !ids.insert(id)
        {
            return Err(AdmissionError::Invalid);
        }
        references.push(entry);
    }
    Ok(references.into_iter().cloned().collect())
}

#[cfg(test)]
mod tests;
