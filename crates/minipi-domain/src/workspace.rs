//! Workspace identities, registration values, and restoration contracts.
mod dock;
mod identity;
mod registry;
mod restore;

pub use dock::{
    AGENT_PANEL_NAME, DecodedPanelPayload, FILE_PANEL_NAME, KnownPanelPayloadWire,
    MAX_EXPANDED_PATHS, MAX_LAYOUT_DEPTH, MAX_LAYOUT_NODES, MAX_OPEN_TABS, MAX_PANEL_PAYLOAD_BYTES,
    PanelPayloadError, PanelPayloadWire, SESSION_PANEL_NAME, SUBAGENTS_PANEL_NAME,
    TERMINAL_PANEL_NAME, UnavailableResourceReason, WorkspacePanelPayload, decode_panel_payload,
    encode_panel_payload,
};
pub use identity::{
    IdentityError, ProjectId, WorkspaceFileId, WorkspaceId, WorkspaceTabKey, WorkspaceTerminalId,
};
pub use registry::{ProjectMetadata, WorkspaceDefinition};
pub use restore::{RestorePathError, RestoredPathStatus, WorkspaceRestoreResolver};
