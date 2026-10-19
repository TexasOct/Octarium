//! Logical identities are scoped independently from resource authorization.
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PanelKind(String);

impl PanelKind {
    pub fn new(value: impl Into<String>) -> Result<Self, String> {
        let value = value.into();
        if value.is_empty() || value.len() > 64 || value.chars().any(char::is_control) {
            return Err("invalid panel kind".into());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An opaque binding minted by a host owner, never an authorization token.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct HostScope(u64);

impl Default for HostScope {
    fn default() -> Self {
        Self::new()
    }
}

impl HostScope {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .expect("host scope identity exhausted"),
        )
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PanelKey {
    scope: HostScope,
    kind: PanelKind,
    id: String,
}

impl PanelKey {
    pub fn new(scope: HostScope, kind: PanelKind, id: impl Into<String>) -> Result<Self, String> {
        let id = id.into();
        if id.is_empty() || id.chars().any(char::is_control) {
            return Err("invalid panel identity".into());
        }
        Ok(Self { scope, kind, id })
    }

    pub fn scope(&self) -> HostScope {
        self.scope
    }

    pub fn kind(&self) -> &PanelKind {
        &self.kind
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}
