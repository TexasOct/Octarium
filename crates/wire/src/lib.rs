//! Typed business vocabulary shared by a Octarium client and the local daemon.
//!
//! This crate is the versioned boundary between the process that owns the
//! backend and the process that presents it. It depends on `octarium-api` only to
//! convert: nothing here re-exports a backend trait, a handle, a GPUI type or a
//! transport object.
//!
//! Rules:
//! - Every request, result and event is a tagged enum with owned data. Unknown tags fail
//!   deserialization instead of being ignored.
//! - No `Arc`, `Instant`, `SystemTime`, `PathBuf` or owner token crosses the boundary. Paths are
//!   [`WirePath`], tied to UTF-8 user-visible strings.
//! - Conversions into the API validate. Conversions out of the API are total.
//! - The payload schema travels on every request and on the bootstrap. A peer refuses a schema
//!   outside `MIN_WIRE_SCHEMA_VERSION..=WIRE_SCHEMA_VERSION` instead of guessing; `Hello`/`Ready`
//!   negotiate the highest common schema.
//!
//! The catalog is intentionally a closed list. Adding a variant to
//! `octarium_api::Query`/`Command` does not add it here; the daemon refuses it as
//! unsupported until this crate and its conversions learn it.

mod catalog;
mod clock;
mod conversation;
mod error;
mod file_access;
pub use file_access::*;
mod files;
mod git;
mod ids;
pub use git::*;
mod lifecycle;
mod numeric_map;
mod registry;
pub use registry::*;
mod payload;
mod pty;
pub use pty::*;
mod session;
mod session_update;
mod subagents;

pub use catalog::{
    OPERATION_BOOTSTRAP, OPERATION_COMMAND, OPERATION_QUERY, OPERATION_REGISTRY_COMMAND,
    OPERATION_REGISTRY_REGISTER_PROJECT, OPERATION_REGISTRY_REGISTER_WORKSPACE,
    OPERATION_WORKSPACE_ACQUIRE, OPERATION_WORKSPACE_POLL, OPERATION_WORKSPACE_RELEASE,
    OPERATION_WORKSPACE_RESOLVE, OPERATION_WORKSPACE_RETIRE, WireAgentOption, WireBootstrap,
    WireCapabilities, WireCommand, WireCommandRequest, WireCommandResult, WireLifetimePolicy,
    WireProjectMetadata, WireProjectRegistered, WireQuery, WireQueryRequest, WireQueryResult,
    WireRegisterProjectRequest, WireRegisterWorkspaceRequest, WireRegistryCommandRequest,
    WireRegistrySnapshot, WireRetired, WireRuntimeState, WireSessionCommand, WireSessionRecord,
    WireSessionSummary, WireWorkspaceAcquireRequest, WireWorkspaceDefinition, WireWorkspacePoll,
    WireWorkspacePollRequest, WireWorkspaceRegistered, WireWorkspaceResolveRequest,
    WireWorkspaceRetireRequest,
};
pub use clock::{MAX_WIRE_ELAPSED_MS, MAX_WIRE_REMAINING_MS, WireElapsedMs, WireRemainingMs};
pub use conversation::*;
pub use error::{WireBackendError, WireErrorCode, WireLimit, WireLimitUnit};
pub use files::{
    WireDirectoryEntry, WireFileConflict, WireFileFingerprint, WireFileLoaded, WireFileStat,
    WireLineEnding, WirePreview, WireSaveTarget,
};
pub use ids::{
    WireBackendId, WireFileKey, WirePath, WirePreparationToken, WireRequestId, WireResourceKey,
    WireServiceId, WireSessionKey, WireTerminalAgentSnapshot, WireWorkspaceFileId,
    WireWorkspaceKey,
};
pub use lifecycle::{
    OPERATION_PERMISSION_ACQUIRE, OPERATION_PERMISSION_RELEASE, OPERATION_PROJECT_SELECT_AGENT,
    OPERATION_PROJECT_SETTINGS, OPERATION_RECOVERY_ACQUIRE, OPERATION_RECOVERY_RELEASE,
    OPERATION_REGISTRY_SNAPSHOT, OPERATION_REQUEST_CANCEL, OPERATION_REQUEST_OUTCOME,
    OPERATION_SUBSCRIBE, OPERATION_UNSUBSCRIBE, WireCancelReply, WireCancellation,
    WireCommandOutcome, WireModelChoice, WireModelOption, WireOutcomeKind,
    WirePermissionAcquireRequest, WirePermissionGrant, WirePermissionReleaseRequest,
    WirePermissionReleased, WireProjectAgentSelected, WireProjectAgentSelectionRequest,
    WireProjectAgentSettings, WireProjectSettingsRequest, WirePromptContentBudget,
    WirePromptInputPolicy, WireQueryOutcome, WireRecoveryAcquireRequest, WireRecoveryGrant,
    WireRecoveryReleaseRequest, WireRecoveryReleased, WireRegistrySnapshotRequest,
    WireRequestCancelRequest, WireRequestOutcomeRequest, WireRequestPhase, WireResync,
    WireRetainedOutcome, WireRuntimeLease, WireSelectedModel, WireSelection, WireSessionOption,
    WireSessionOptionChoice, WireSessionOptionKind, WireSessionSettingsAvailability,
    WireSettingAction, WireSettingChoice, WireSettingConnection, WireSettingControl,
    WireSettingsControls, WireSettingsProgress, WireSettingsSnapshot, WireSettingsStage,
    WireSubscribeReply, WireSubscribeRequest, WireSubscribeResult, WireSubscriptionEvent,
    WireSubscriptionEventBody, WireSubscriptionResource, WireSubscriptionSnapshot,
    WireThinkingChoice, WireUnsubscribeRequest, WireUnsubscribed,
};
pub use payload::*;
pub use session::{
    WireDeliveryReceipt, WireEditorTextObservation, WireExtensionAnswer, WireInputCapabilities,
    WireOpeningSnapshot, WirePermissionDecision, WirePromptMode, WireQueueItemAction,
    WireQueueItemId, WireQueueItemSnapshot, WireQueueRecoveryKey, WireReleasePreparation,
    WireReleaseProgress, WireSelection as WireDecisionSelection, WireSessionCommandInventory,
    WireSessionSnapshot,
};
pub use session_update::*;
pub use subagents::*;

/// Lowest payload schema this build can decode.
///
/// Schema 13 requires subscription-local session field updates. Older peers
/// cannot merge them; keep the paired client/daemon upgrade explicit.
pub const MIN_WIRE_SCHEMA_VERSION: u32 = 13;

/// Highest payload schema this build can decode.
///
/// Version 13 separates settings, slash inventory and history event payloads.
/// Version 12 added optional notice display metadata.
pub const WIRE_SCHEMA_VERSION: u32 = 13;

/// Whether this build accepts `schema` as a payload schema.
pub const fn schema_is_supported(schema: u32) -> bool {
    schema >= MIN_WIRE_SCHEMA_VERSION && schema <= WIRE_SCHEMA_VERSION
}

/// Refuse a schema outside this build's window before decoding the payload.
pub fn check_schema(schema: u32) -> Result<(), WireBackendError> {
    if schema_is_supported(schema) {
        Ok(())
    } else {
        Err(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!(
                "wire schema {schema} is not supported; this build speaks \
                 {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}"
            ),
        ))
    }
}

/// A request whose schema a peer must recognize before interpreting it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireEnvelope<T> {
    pub schema: u32,
    pub request: T,
}

impl<T> WireEnvelope<T> {
    pub fn new(request: T) -> Self {
        Self {
            schema: WIRE_SCHEMA_VERSION,
            request,
        }
    }

    /// Refuse a schema this build does not speak before decoding the payload.
    pub fn check_schema(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_window_accepts_its_bounds_and_refuses_adjacent() {
        assert!(schema_is_supported(MIN_WIRE_SCHEMA_VERSION));
        assert!(schema_is_supported(WIRE_SCHEMA_VERSION));
        assert!(!schema_is_supported(MIN_WIRE_SCHEMA_VERSION - 1));
        assert!(!schema_is_supported(WIRE_SCHEMA_VERSION + 1));

        assert!(check_schema(MIN_WIRE_SCHEMA_VERSION).is_ok());
        assert!(check_schema(WIRE_SCHEMA_VERSION).is_ok());
        assert_eq!(
            check_schema(WIRE_SCHEMA_VERSION + 1)
                .expect_err("future schema")
                .code,
            WireErrorCode::Unsupported
        );
    }

    #[test]
    fn capabilities_round_trip_the_schema_window() {
        let capabilities = WireCapabilities::catalog();
        assert_eq!(capabilities.wire_schema_min, MIN_WIRE_SCHEMA_VERSION);
        assert_eq!(capabilities.wire_schema_max, WIRE_SCHEMA_VERSION);

        let value = serde_json::to_value(&capabilities).expect("serialize capabilities");
        let decoded: WireCapabilities =
            serde_json::from_value(value).expect("deserialize capabilities");
        assert_eq!(decoded, capabilities);
    }
}
