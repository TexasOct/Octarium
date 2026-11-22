//! One consuming Execute over the exact acquired lane; durable Inspect may use
//! a replacement control lane. Neither missing nor unknown permits a replay.
use std::sync::Arc;

use octarium_api::{
    BackendError, ErrorCode, ServiceId,
    files::operations::{
        FileCreateKind, FileOperationAuthority, FileOperationId, FileOperationIntent,
        FileOperationRecord,
    },
};
use octarium_protocol::RequestId;
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    files::create::{
        OPERATION_FILE_CREATE, WireFileCreateAction, WireFileCreateReply, WireFileCreateRequest,
        WireFileCreateScope, WireFileCreateValue,
    },
};

use super::{RemoteClient, RemoteError, RemoteFiles};
use crate::ClientControl;

#[cfg(test)]
mod tests;

/// Receipt phase remains explicit inside Record; a valid Prepared/InFlight or
/// Unknown record is never promoted to a successful filesystem effect.
#[derive(Debug)]
pub enum FileCreateOutcome {
    Record(Box<FileOperationRecord>),
    Missing,
    Busy(String),
    Unknown(String),
}

/// Correlation only, not a grant or a permission to send Execute. Retain this
/// immutable intent before sending so an explicit Inspect can use it later.
#[derive(Clone, Debug)]
pub struct FileCreateOriginal {
    intent: FileOperationIntent,
}
impl FileCreateOriginal {
    pub fn from_intent(intent: FileOperationIntent) -> Result<Self, BackendError> {
        intent.validate()?;
        Ok(Self { intent })
    }
    pub fn intent(&self) -> &FileOperationIntent {
        &self.intent
    }
    /// Worker-only durable observation, independent of the original socket,
    /// epoch, workspace acquisition and current root. Never sends Execute.
    pub fn inspect(&self, control: &ClientControl) -> FileCreateOutcome {
        let result = (|| {
            let lane = control.control_client()?;
            if lane.server().backend_id != self.intent.key.backend.as_str() {
                return Err(RemoteError::Closed(
                    "original file operation belongs to another backend".into(),
                ));
            }
            lane.call::<WireFileCreateReply>(
                OPERATION_FILE_CREATE,
                serde_json::to_value(WireFileCreateRequest {
                    schema: WIRE_SCHEMA_VERSION,
                    action: WireFileCreateAction::Inspect {
                        key: (&self.intent.key).into(),
                    },
                })?,
            )
        })();
        self.observe_reply(result, false)
    }
    fn observe_reply(
        &self,
        result: Result<WireFileCreateReply, RemoteError>,
        executed: bool,
    ) -> FileCreateOutcome {
        match result {
            Ok(reply) => {
                if let Err(error) = reply.validate() {
                    return FileCreateOutcome::Unknown(error.to_string());
                }
                match reply.value {
                    WireFileCreateValue::Original { key, record } if key.to_api().ok().as_ref() == Some(&self.intent.key) => match record {
                        Some(record) => match record.to_api() {
                            Ok(record) if record.intent == self.intent => FileCreateOutcome::Record(Box::new(record)),
                            _ => FileCreateOutcome::Unknown("original file receipt differs from the captured immutable intent".into()),
                        },
                        None if !executed => FileCreateOutcome::Missing,
                        None => FileCreateOutcome::Unknown("execute returned no original file receipt; inspect without replay".into()),
                    },
                    _ => FileCreateOutcome::Unknown("file reply names another original operation or reply kind".into()),
                }
            }
            // Even an Operation error can follow accepted custody (eg journal
            // write failure or retirement). Only a durable Refused record proves
            // the original's refusal; a transport/control error is not that proof.
            Err(RemoteError::Operation(error)) if error.code == ErrorCode::Busy => {
                FileCreateOutcome::Busy(error.detail)
            }
            Err(error) => FileCreateOutcome::Unknown(error.to_string()),
        }
    }
}

/// Non-cloneable live capture, inseparable from its acquired origin/lane.
pub struct CapturedFileDirectory {
    lane: Arc<RemoteClient>,
    scope: WireFileCreateScope,
    grant: u64,
    authority: FileOperationAuthority,
    create_directory: bool,
}
impl CapturedFileDirectory {
    pub fn authority(&self) -> &FileOperationAuthority {
        &self.authority
    }
    /// Prepare freezes a caller-allocated operation ID, name and all target
    /// evidence without sending. Save `original()` before starting Execute.
    pub fn prepare(
        self,
        operation: FileOperationId,
        name: String,
    ) -> Result<PreparedFileCreate, RemoteError> {
        self.prepare_kind(operation, name, FileCreateKind::File)
    }

    pub(crate) fn prepare_kind(
        self,
        operation: FileOperationId,
        name: String,
        kind: FileCreateKind,
    ) -> Result<PreparedFileCreate, RemoteError> {
        if kind == FileCreateKind::Directory && !self.create_directory {
            return Err(RemoteError::Operation(octarium_api::BackendError::new(
                octarium_api::ErrorCode::Unsupported,
                "The daemon does not support folder creation",
            )));
        }
        let (_, workspace) = self.scope.to_api()?;
        let intent = FileOperationIntent {
            key: octarium_api::files::operations::FileOperationKey {
                backend: workspace.backend,
                workspace: workspace.workspace,
                operation,
            },
            authority: self.authority,
            kind,
            name,
        };
        let original = FileCreateOriginal::from_intent(intent).map_err(RemoteError::Operation)?;
        let request = WireFileCreateRequest {
            schema: WIRE_SCHEMA_VERSION,
            action: WireFileCreateAction::Execute {
                scope: self.scope,
                grant: self.grant,
                intent: original.intent().into(),
            },
        };
        request.validate()?;
        let arguments = serde_json::to_value(request)?;
        let id = self.lane.reserve_request()?;
        Ok(PreparedFileCreate {
            lane: self.lane,
            id,
            original,
            arguments,
        })
    }
}

/// Intentionally not Clone. There is no replay/reconnect Execute method.
pub struct PreparedFileCreate {
    lane: Arc<RemoteClient>,
    id: RequestId,
    original: FileCreateOriginal,
    arguments: serde_json::Value,
}
impl PreparedFileCreate {
    pub fn id(&self) -> &RequestId {
        &self.id
    }
    pub fn original(&self) -> FileCreateOriginal {
        self.original.clone()
    }
    pub fn execute(self) -> FileCreateOutcome {
        let result = self.lane.call_at::<WireFileCreateReply>(
            self.id.sequence,
            OPERATION_FILE_CREATE,
            self.arguments,
        );
        self.original.observe_reply(result, true)
    }
}

impl RemoteFiles {
    pub fn supports_file_create(&self) -> bool {
        self.create_file
            && self.daemon.to_api().is_ok_and(|daemon| {
                daemon.backend == self.workspace.backend
                    && daemon.backend.as_str() == self.client.server().backend_id
                    && daemon.epoch == self.client.server().epoch.0
            })
    }
    /// Background-only capture of one live directory. This never allocates an
    /// operation ID, writes an entry, or starts a replacement connection.
    pub fn capture_file_directory(
        &self,
        expected: &ServiceId,
        parent_relative: String,
    ) -> Result<CapturedFileDirectory, RemoteError> {
        if !self.supports_file_create() {
            return Err(RemoteError::Unsupported(
                "this acquired daemon lane does not advertise exclusive file creation".into(),
            ));
        }
        if self.daemon.to_api()? != *expected {
            return Err(RemoteError::Closed(
                "captured file directory daemon was replaced".into(),
            ));
        }
        let scope = WireFileCreateScope {
            backend: expected.backend.as_str().into(),
            epoch: expected.epoch,
            workspace: self.workspace.workspace.as_str().into(),
        };
        let request = WireFileCreateRequest {
            schema: WIRE_SCHEMA_VERSION,
            action: WireFileCreateAction::Capture {
                scope: scope.clone(),
                parent_relative,
            },
        };
        request.validate()?;
        let reply: WireFileCreateReply = self
            .client
            .call(OPERATION_FILE_CREATE, serde_json::to_value(request)?)?;
        reply.validate()?;
        match reply.value {
            WireFileCreateValue::Captured {
                scope: captured,
                grant,
                authority,
            } if captured == scope => Ok(CapturedFileDirectory {
                lane: self.client.clone(),
                scope,
                grant,
                authority: authority.to_api()?,
                create_directory: self.supports_directory_create(),
            }),
            _ => Err(RemoteError::Closed(
                "directory capture reply differs from the original target".into(),
            )),
        }
    }
}
