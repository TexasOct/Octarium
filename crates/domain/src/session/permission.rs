//! Explicit choices for one live agent permission request. IDs are opaque and
//! valid only within the runtime lease carrying the observation.
mod consumer;
pub use consumer::{PermissionConsumer, PermissionConsumerGuard, PermissionConsumerLease};

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PermissionRequest {
    pub id: String,
    pub tool: String,
    pub title: String,
    pub options: Vec<PermissionOption>,
}
impl PermissionRequest {
    pub fn new(id: String, tool: String, title: String, options: Vec<PermissionOption>) -> Self {
        Self {
            id,
            tool,
            title,
            options,
        }
    }
    pub fn accepts(&self, decision: &PermissionDecision) -> bool {
        match decision {
            PermissionDecision::Cancel => true,
            PermissionDecision::Select(id) => self.options.iter().any(|option| option.id == *id),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PermissionOption {
    pub id: String,
    pub label: String,
    pub kind: PermissionOptionKind,
}
impl PermissionOption {
    pub fn new(id: String, label: String, kind: PermissionOptionKind) -> Self {
        Self { id, label, kind }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionOptionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PermissionDecision {
    Select(String),
    Cancel,
}
