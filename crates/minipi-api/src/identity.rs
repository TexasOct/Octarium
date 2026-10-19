use minipi_domain::{
    SessionId,
    workspace::{WorkspaceFileId, WorkspaceId},
};
use serde::{Deserialize, Deserializer, Serialize, de};

/// Persisted once by backend storage; independent of endpoint and process address.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct BackendId(String);

impl BackendId {
    pub fn parse(value: impl Into<String>) -> Result<Self, &'static str> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 128
            || value.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("invalid backend identity");
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl<'de> Deserialize<'de> for BackendId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(d)?).map_err(de::Error::custom)
    }
}

/// A fresh epoch must be allocated for every service lifetime.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ServiceId {
    pub backend: BackendId,
    pub epoch: u128,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct WorkspaceKey {
    pub backend: BackendId,
    pub workspace: WorkspaceId,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct SessionKey {
    pub workspace: WorkspaceKey,
    pub session: SessionId,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct FileKey {
    pub workspace: WorkspaceKey,
    pub file: WorkspaceFileId,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct RequestId {
    pub service: ServiceId,
    pub sequence: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct EventCursor {
    pub service: ServiceId,
    pub revision: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ResourceKey {
    Backend(BackendId),
    Workspace(WorkspaceKey),
    Session(SessionKey),
    File(FileKey),
}

/// Exact process generation, distinct from a service revision or opening token.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuntimeLease {
    pub service: ServiceId,
    pub session: SessionKey,
    pub generation: u64,
}
/// Backend-issued identity. The sequence has meaning only within this lease;
/// it is unrelated to the runtime's transport request identifiers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueueItemId {
    lease: RuntimeLease,
    sequence: std::num::NonZeroU64,
}
impl QueueItemId {
    pub fn new(lease: RuntimeLease, sequence: std::num::NonZeroU64) -> Self {
        Self { lease, sequence }
    }
    pub fn lease(&self) -> &RuntimeLease {
        &self.lease
    }
    pub fn sequence(&self) -> std::num::NonZeroU64 {
        self.sequence
    }
}
/// One Backend-owned blocking dialog incarnation within a service lifetime.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExtensionRequestVersion(std::num::NonZeroU64);

impl ExtensionRequestVersion {
    pub fn new(sequence: std::num::NonZeroU64) -> Self {
        Self(sequence)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// One accepted editor-text intent within a Backend service lifetime.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EditorTextVersion(std::num::NonZeroU64);

impl EditorTextVersion {
    pub fn new(sequence: std::num::NonZeroU64) -> Self {
        Self(sequence)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PreparationToken {
    pub service: ServiceId,
    pub sequence: u64,
    pub revision: u64,
}

impl ServiceId {
    pub fn validate_request(&self, request: &RequestId) -> Result<(), crate::BackendError> {
        self.validate_service(&request.service)
    }
    pub fn validate_workspace(&self, workspace: &WorkspaceKey) -> Result<(), crate::BackendError> {
        if self.backend != workspace.backend {
            return Err(crate::BackendError::new(
                crate::ErrorCode::WrongBackend,
                "resource belongs to another backend",
            ));
        }
        Ok(())
    }
    pub fn validate_service(&self, service: &ServiceId) -> Result<(), crate::BackendError> {
        if self.backend != service.backend {
            return Err(crate::BackendError::new(
                crate::ErrorCode::WrongBackend,
                "request belongs to another backend",
            ));
        }
        if self.epoch != service.epoch {
            return Err(crate::BackendError::new(
                crate::ErrorCode::StaleService,
                "request belongs to an earlier service lifetime",
            ));
        }
        Ok(())
    }
}
impl RuntimeLease {
    /// Revalidate against the current owner before stop and again before acknowledging it.
    pub fn validate_current(&self, current: &Self) -> Result<(), crate::BackendError> {
        current.service.validate_service(&self.service)?;
        current
            .service
            .validate_workspace(&self.session.workspace)?;
        if self.session != current.session || self.generation != current.generation {
            return Err(crate::BackendError::new(
                crate::ErrorCode::StaleGeneration,
                "runtime identity or generation changed",
            ));
        }
        Ok(())
    }
}
