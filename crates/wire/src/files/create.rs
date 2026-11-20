//! Exclusive file-create vocabulary, separate from editor Save/Recreate.
//! Object evidence is correlation only; live directory grants stay in the daemon.
use octarium_api::{self as api, files::operations};
use octarium_domain::workspace::WorkspaceId;
use serde::{Deserialize, Serialize};

use crate::{
    check_schema,
    error::{WireBackendError, WireErrorCode},
};

pub const OPERATION_FILE_CREATE: &str = "files.create.v1";
pub const FEATURE_FILE_CREATE: &str = "files.create_file.v1";
pub const FEATURE_DIRECTORY_CREATE: &str = "files.create_directory.v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileCreateScope {
    pub backend: String,
    #[serde(with = "crate::ids::u128_text")]
    pub epoch: u128,
    pub workspace: String,
}
impl WireFileCreateScope {
    pub fn to_api(&self) -> Result<(api::ServiceId, api::WorkspaceKey), WireBackendError> {
        if self.epoch == 0 {
            return Err(WireBackendError::invalid(
                "file create service epoch is zero",
            ));
        }
        let backend =
            api::BackendId::parse(self.backend.clone()).map_err(WireBackendError::invalid)?;
        let workspace = WorkspaceId::parse(&self.workspace)
            .map_err(|error| WireBackendError::invalid(error.to_string()))?;
        Ok((
            api::ServiceId {
                backend: backend.clone(),
                epoch: self.epoch,
            },
            api::WorkspaceKey { backend, workspace },
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileOperationKey {
    pub backend: String,
    pub workspace: String,
    pub operation: String,
}
impl WireFileOperationKey {
    pub fn to_api(&self) -> Result<operations::FileOperationKey, WireBackendError> {
        Ok(operations::FileOperationKey {
            backend: api::BackendId::parse(self.backend.clone())
                .map_err(WireBackendError::invalid)?,
            workspace: WorkspaceId::parse(&self.workspace)
                .map_err(|error| WireBackendError::invalid(error.to_string()))?,
            operation: operations::FileOperationId::parse(self.operation.clone())
                .map_err(WireBackendError::invalid)?,
        })
    }
}
impl From<&operations::FileOperationKey> for WireFileOperationKey {
    fn from(value: &operations::FileOperationKey) -> Self {
        Self {
            backend: value.backend.as_str().into(),
            workspace: value.workspace.as_str().into(),
            operation: value.operation.as_str().into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "platform", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireFileObjectIdentity {
    Unix { device: u64, inode: u64 },
}
impl From<operations::FileObjectIdentity> for WireFileObjectIdentity {
    fn from(value: operations::FileObjectIdentity) -> Self {
        match value {
            operations::FileObjectIdentity::Unix { device, inode } => Self::Unix { device, inode },
        }
    }
}
impl From<WireFileObjectIdentity> for operations::FileObjectIdentity {
    fn from(value: WireFileObjectIdentity) -> Self {
        match value {
            WireFileObjectIdentity::Unix { device, inode } => Self::Unix { device, inode },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileOperationAuthority {
    #[serde(with = "crate::ids::u128_text")]
    pub service_epoch: u128,
    pub root: WireFileObjectIdentity,
    pub parent: WireFileObjectIdentity,
    pub parent_relative: String,
}
impl WireFileOperationAuthority {
    pub fn to_api(&self) -> Result<operations::FileOperationAuthority, WireBackendError> {
        let value = operations::FileOperationAuthority {
            service_epoch: self.service_epoch,
            root: self.root.into(),
            parent: self.parent.into(),
            parent_relative: self.parent_relative.clone(),
        };
        value
            .validate()
            .map_err(|error| WireBackendError::from(&error))?;
        Ok(value)
    }
}
impl From<&operations::FileOperationAuthority> for WireFileOperationAuthority {
    fn from(value: &operations::FileOperationAuthority) -> Self {
        Self {
            service_epoch: value.service_epoch,
            root: value.root.into(),
            parent: value.parent.into(),
            parent_relative: value.parent_relative.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFileCreateKind {
    File,
    Directory,
}
impl From<operations::FileCreateKind> for WireFileCreateKind {
    fn from(value: operations::FileCreateKind) -> Self {
        match value {
            operations::FileCreateKind::File => Self::File,
            operations::FileCreateKind::Directory => Self::Directory,
        }
    }
}
impl From<WireFileCreateKind> for operations::FileCreateKind {
    fn from(value: WireFileCreateKind) -> Self {
        match value {
            WireFileCreateKind::File => Self::File,
            WireFileCreateKind::Directory => Self::Directory,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileOperationIntent {
    pub key: WireFileOperationKey,
    pub authority: WireFileOperationAuthority,
    pub kind: WireFileCreateKind,
    pub name: String,
}
impl WireFileOperationIntent {
    pub fn to_api(&self) -> Result<operations::FileOperationIntent, WireBackendError> {
        let value = operations::FileOperationIntent {
            key: self.key.to_api()?,
            authority: self.authority.to_api()?,
            kind: self.kind.into(),
            name: self.name.clone(),
        };
        value
            .validate()
            .map_err(|error| WireBackendError::from(&error))?;
        Ok(value)
    }
}
impl From<&operations::FileOperationIntent> for WireFileOperationIntent {
    fn from(value: &operations::FileOperationIntent) -> Self {
        Self {
            key: (&value.key).into(),
            authority: (&value.authority).into(),
            kind: value.kind.into(),
            name: value.name.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFileOperationRefusal {
    Collision,
    StaleAuthority,
    Unsupported,
    Denied,
    NoEffect,
}
impl From<operations::FileOperationRefusal> for WireFileOperationRefusal {
    fn from(value: operations::FileOperationRefusal) -> Self {
        match value {
            operations::FileOperationRefusal::Collision => Self::Collision,
            operations::FileOperationRefusal::StaleAuthority => Self::StaleAuthority,
            operations::FileOperationRefusal::Unsupported => Self::Unsupported,
            operations::FileOperationRefusal::Denied => Self::Denied,
            operations::FileOperationRefusal::NoEffect => Self::NoEffect,
        }
    }
}
impl From<WireFileOperationRefusal> for operations::FileOperationRefusal {
    fn from(value: WireFileOperationRefusal) -> Self {
        match value {
            WireFileOperationRefusal::Collision => Self::Collision,
            WireFileOperationRefusal::StaleAuthority => Self::StaleAuthority,
            WireFileOperationRefusal::Unsupported => Self::Unsupported,
            WireFileOperationRefusal::Denied => Self::Denied,
            WireFileOperationRefusal::NoEffect => Self::NoEffect,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireFileOperationStatus {
    Prepared,
    InFlight,
    Completed {
        entry: WireFileObjectIdentity,
    },
    Refused {
        reason: WireFileOperationRefusal,
        detail: String,
    },
    Unknown {
        detail: String,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileOperationRecord {
    pub intent: WireFileOperationIntent,
    pub revision: u64,
    pub status: WireFileOperationStatus,
}
impl WireFileOperationRecord {
    pub fn to_api(&self) -> Result<operations::FileOperationRecord, WireBackendError> {
        let status = match &self.status {
            WireFileOperationStatus::Prepared => operations::FileOperationStatus::Prepared,
            WireFileOperationStatus::InFlight => operations::FileOperationStatus::InFlight,
            WireFileOperationStatus::Completed { entry } => {
                operations::FileOperationStatus::Completed {
                    entry: (*entry).into(),
                }
            }
            WireFileOperationStatus::Refused { reason, detail } => {
                operations::FileOperationStatus::Refused {
                    reason: (*reason).into(),
                    detail: detail.clone(),
                }
            }
            WireFileOperationStatus::Unknown { detail } => {
                operations::FileOperationStatus::Unknown {
                    detail: detail.clone(),
                }
            }
        };
        let value = operations::FileOperationRecord {
            intent: self.intent.to_api()?,
            revision: self.revision,
            status,
        };
        value
            .validate()
            .map_err(|error| WireBackendError::from(&error))?;
        Ok(value)
    }
}
impl From<&operations::FileOperationRecord> for WireFileOperationRecord {
    fn from(value: &operations::FileOperationRecord) -> Self {
        let status = match &value.status {
            operations::FileOperationStatus::Prepared => WireFileOperationStatus::Prepared,
            operations::FileOperationStatus::InFlight => WireFileOperationStatus::InFlight,
            operations::FileOperationStatus::Completed { entry } => {
                WireFileOperationStatus::Completed {
                    entry: (*entry).into(),
                }
            }
            operations::FileOperationStatus::Refused { reason, detail } => {
                WireFileOperationStatus::Refused {
                    reason: (*reason).into(),
                    detail: detail.clone(),
                }
            }
            operations::FileOperationStatus::Unknown { detail } => {
                WireFileOperationStatus::Unknown {
                    detail: detail.clone(),
                }
            }
        };
        Self {
            intent: (&value.intent).into(),
            revision: value.revision,
            status,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileCreateRequest {
    pub schema: u32,
    pub action: WireFileCreateAction,
}
impl WireFileCreateRequest {
    pub fn validate(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)?;
        match &self.action {
            WireFileCreateAction::Capture {
                scope,
                parent_relative,
            } => {
                scope.to_api()?;
                if parent_relative.len() > 16 * 1024
                    || (!parent_relative.is_empty()
                        && !parent_relative.split('/').all(|part| {
                            !part.is_empty()
                                && part != "."
                                && part != ".."
                                && part.len() <= 255
                                && !part.chars().any(|ch| ch.is_control() || ch == '\\')
                        }))
                {
                    return Err(WireBackendError::invalid("invalid captured directory path"));
                }
            }
            WireFileCreateAction::Execute {
                scope,
                grant,
                intent,
            } => {
                let (_, workspace) = scope.to_api()?;
                let intent = intent.to_api()?;
                if *grant == 0
                    || intent.key.backend != workspace.backend
                    || intent.key.workspace != workspace.workspace
                    || intent.authority.service_epoch != scope.epoch
                {
                    return Err(WireBackendError::invalid(
                        "foreign file create intent or grant",
                    ));
                }
            }
            WireFileCreateAction::Inspect { key } => {
                key.to_api()?;
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireFileCreateAction {
    Capture {
        scope: WireFileCreateScope,
        parent_relative: String,
    },
    Execute {
        scope: WireFileCreateScope,
        grant: u64,
        intent: WireFileOperationIntent,
    },
    Inspect {
        key: WireFileOperationKey,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireFileCreateReply {
    pub schema: u32,
    pub value: WireFileCreateValue,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireFileCreateValue {
    Captured {
        scope: WireFileCreateScope,
        grant: u64,
        authority: WireFileOperationAuthority,
    },
    Original {
        key: WireFileOperationKey,
        record: Option<WireFileOperationRecord>,
    },
}
impl WireFileCreateReply {
    /// Structural validation is not target matching; callers also compare the
    /// full captured scope or immutable original intent before accepting it.
    pub fn validate(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)?;
        match &self.value {
            WireFileCreateValue::Captured {
                scope,
                grant,
                authority,
            } => {
                scope.to_api()?;
                authority.to_api()?;
                if *grant == 0 || scope.epoch != authority.service_epoch {
                    return Err(WireBackendError::invalid(
                        "inconsistent file directory capture",
                    ));
                }
            }
            WireFileCreateValue::Original { key, record } => {
                let key = key.to_api()?;
                if let Some(record) = record
                    && record.to_api()?.intent.key != key
                {
                    return Err(WireBackendError::new(
                        WireErrorCode::InvalidInput,
                        "foreign original file receipt",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
