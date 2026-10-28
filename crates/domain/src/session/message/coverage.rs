//! Source-adapter proof of how normalized blocks cover an opaque source value.
//! Consumers may inspect metadata generically; they must not decode it to recover
//! message semantics. A full-envelope fallback borrows the message's retained raw
//! value rather than storing a second copy of that potentially large envelope.
use std::sync::Arc;

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PayloadCoverage {
    additional: Arc<[Value]>,
    owns_payload: bool,
}

impl PayloadCoverage {
    /// The adapter proved block correspondence. Distinct opaque source metadata
    /// remains independently inspectable, in source order.
    pub fn normalized(additional: Vec<Value>) -> Self {
        Self {
            additional: additional.into(),
            owns_payload: false,
        }
    }

    /// The adapter could not prove content decomposition. Display the retained
    /// source envelope once; do not additionally display its normalized blocks.
    pub fn source_envelope() -> Self {
        Self {
            additional: Arc::default(),
            owns_payload: true,
        }
    }

    pub fn owns_payload(&self) -> bool {
        self.owns_payload
    }

    pub fn additional(&self) -> &[Value] {
        &self.additional
    }
}
