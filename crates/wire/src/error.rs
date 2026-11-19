//! Structured backend failures on the wire.
//!
//! The code enum mirrors `octarium_api::ErrorCode`, with `StaleEpoch` added for a
//! request addressed to another daemon epoch; it maps to `StaleService` in the
//! API. A client branches on the code, never on the detail string.

use octarium_api as api;

use crate::{files::WireFileConflict, ids::WireResourceKey};

/// Every code the daemon can report. One spelling per concept, stable strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireErrorCode {
    QueueFull,
    Closed,
    Busy,
    InvalidInput,
    Unsupported,
    WrongBackend,
    StaleService,
    /// The request named another daemon epoch than the one now serving.
    StaleEpoch,
    StaleGeneration,
    StaleRevision,
    NotFound,
    /// Adapter-confirmed absence of the exact native session source.
    SourceMissing,
    Denied,
    NotOpen,
    NotRunning,
    Starting,
    Stopping,
    Backpressure,
    Cancelled,
    DeadlineExceeded,
    Rejected,
    ReadFailed,
    WriteFailed,
    SynchronizationFailed,
    UnknownOutcome,
    /// A one-time capability was returned only to the original request.
    ResultNotRetained,
    ExpiredExtension,
    Conflict,
    ChangedDuringOperation,
    PartialTeardown,
    WorkerFailed,
    HistoryResetRequired,
    UnsupportedEncoding,
    Binary,
    Oversized,
    TooManyLines,
    NotRegularFile,
}

impl WireErrorCode {
    /// Parse a stable wire spelling. Unknown codes are not guessed.
    pub fn from_name(name: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
    }
}

impl From<api::ErrorCode> for WireErrorCode {
    fn from(value: api::ErrorCode) -> Self {
        use api::ErrorCode as E;
        match value {
            E::QueueFull => Self::QueueFull,
            E::Closed => Self::Closed,
            E::Busy => Self::Busy,
            E::InvalidInput => Self::InvalidInput,
            E::Unsupported => Self::Unsupported,
            E::WrongBackend => Self::WrongBackend,
            E::StaleService => Self::StaleService,
            E::StaleGeneration => Self::StaleGeneration,
            E::StaleRevision => Self::StaleRevision,
            E::NotFound => Self::NotFound,
            E::SourceMissing => Self::SourceMissing,
            E::Denied => Self::Denied,
            E::NotOpen => Self::NotOpen,
            E::NotRunning => Self::NotRunning,
            E::Starting => Self::Starting,
            E::Stopping => Self::Stopping,
            E::Backpressure => Self::Backpressure,
            E::Cancelled => Self::Cancelled,
            E::DeadlineExceeded => Self::DeadlineExceeded,
            E::Rejected => Self::Rejected,
            E::ReadFailed => Self::ReadFailed,
            E::HistoryResetRequired => Self::HistoryResetRequired,
            E::WriteFailed => Self::WriteFailed,
            E::SynchronizationFailed => Self::SynchronizationFailed,
            E::UnknownOutcome => Self::UnknownOutcome,
            E::ExpiredExtension => Self::ExpiredExtension,
            E::Conflict => Self::Conflict,
            E::ChangedDuringOperation => Self::ChangedDuringOperation,
            E::PartialTeardown => Self::PartialTeardown,
            E::WorkerFailed => Self::WorkerFailed,
            E::UnsupportedEncoding => Self::UnsupportedEncoding,
            E::Binary => Self::Binary,
            E::Oversized => Self::Oversized,
            E::TooManyLines => Self::TooManyLines,
            E::NotRegularFile => Self::NotRegularFile,
        }
    }
}

impl From<WireErrorCode> for api::ErrorCode {
    fn from(value: WireErrorCode) -> Self {
        use WireErrorCode as W;
        match value {
            W::QueueFull => Self::QueueFull,
            W::Closed => Self::Closed,
            W::Busy => Self::Busy,
            W::InvalidInput => Self::InvalidInput,
            W::Unsupported => Self::Unsupported,
            W::WrongBackend => Self::WrongBackend,
            W::StaleService => Self::StaleService,
            W::StaleEpoch => Self::StaleService,
            W::StaleGeneration => Self::StaleGeneration,
            W::StaleRevision => Self::StaleRevision,
            W::NotFound => Self::NotFound,
            W::SourceMissing => Self::SourceMissing,
            W::Denied => Self::Denied,
            W::NotOpen => Self::NotOpen,
            W::NotRunning => Self::NotRunning,
            W::Starting => Self::Starting,
            W::Stopping => Self::Stopping,
            W::Backpressure => Self::Backpressure,
            W::Cancelled => Self::Cancelled,
            W::DeadlineExceeded => Self::DeadlineExceeded,
            W::Rejected => Self::Rejected,
            W::ReadFailed => Self::ReadFailed,
            W::HistoryResetRequired => Self::HistoryResetRequired,
            W::WriteFailed => Self::WriteFailed,
            W::SynchronizationFailed => Self::SynchronizationFailed,
            W::UnknownOutcome => Self::UnknownOutcome,
            W::ResultNotRetained => Self::Unsupported,
            W::ExpiredExtension => Self::ExpiredExtension,
            W::Conflict => Self::Conflict,
            W::ChangedDuringOperation => Self::ChangedDuringOperation,
            W::PartialTeardown => Self::PartialTeardown,
            W::WorkerFailed => Self::WorkerFailed,
            W::UnsupportedEncoding => Self::UnsupportedEncoding,
            W::Binary => Self::Binary,
            W::Oversized => Self::Oversized,
            W::TooManyLines => Self::TooManyLines,
            W::NotRegularFile => Self::NotRegularFile,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireLimitUnit {
    Bytes,
    LogicalLines,
}

impl From<api::error::LimitUnit> for WireLimitUnit {
    fn from(value: api::error::LimitUnit) -> Self {
        match value {
            api::error::LimitUnit::Bytes => Self::Bytes,
            api::error::LimitUnit::LogicalLines => Self::LogicalLines,
        }
    }
}

impl From<WireLimitUnit> for api::error::LimitUnit {
    fn from(value: WireLimitUnit) -> Self {
        match value {
            WireLimitUnit::Bytes => Self::Bytes,
            WireLimitUnit::LogicalLines => Self::LogicalLines,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireLimit {
    pub actual: u64,
    pub limit: u64,
    pub unit: WireLimitUnit,
}

/// One failure, complete enough that a client does not need the daemon's logs.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireBackendError {
    pub code: WireErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Box<WireResourceKey>>,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<Box<WireFileConflict>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Box<WireLimit>>,
}

impl WireBackendError {
    pub fn new(code: WireErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            resource: None,
            detail: detail.into(),
            conflict: None,
            limit: None,
        }
    }

    pub fn invalid(detail: impl Into<String>) -> Self {
        Self::new(WireErrorCode::InvalidInput, detail)
    }

    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::new(WireErrorCode::Unsupported, detail)
    }

    pub fn to_api(&self) -> api::BackendError {
        api::BackendError {
            code: self.code.into(),
            resource: self
                .resource
                .as_ref()
                .and_then(|resource| resource.to_api().ok())
                .map(Box::new),
            detail: self.detail.clone(),
            conflict: self
                .conflict
                .as_deref()
                .map(|conflict| Box::new(conflict.to_api())),
            limit: self.limit.as_deref().map(|limit| {
                Box::new(api::error::LimitExceeded {
                    actual: limit.actual,
                    limit: limit.limit,
                    unit: limit.unit.into(),
                })
            }),
        }
    }
}

impl From<&api::BackendError> for WireBackendError {
    fn from(value: &api::BackendError) -> Self {
        Self {
            code: value.code.into(),
            resource: value
                .resource
                .as_deref()
                .map(|resource| Box::new(WireResourceKey::from(resource))),
            detail: value.detail.clone(),
            conflict: value
                .conflict
                .as_deref()
                .map(|conflict| Box::new(WireFileConflict::from(conflict))),
            limit: value.limit.as_deref().map(|limit| {
                Box::new(WireLimit {
                    actual: limit.actual,
                    limit: limit.limit,
                    unit: limit.unit.into(),
                })
            }),
        }
    }
}

impl std::fmt::Display for WireBackendError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}: {}", self.code, self.detail)
    }
}

impl std::error::Error for WireBackendError {}
