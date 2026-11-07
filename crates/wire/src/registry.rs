//! Registry authority and captured removal, independent of a selected workspace.
use serde::{Deserialize, Serialize};

use crate::{
    WireBackendId, WireCapturedRegistryAuthority, WireProjectMetadata, WireWorkspaceDefinition,
};
pub const OPERATION_REGISTRY_AUTHORITY: &str = "registry.authority";
pub const OPERATION_PROJECT_VALIDATE: &str = "project.validate";
/// Side-effect-free folder validation; filesystem authority stays in daemon.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireProjectValidation {
    pub schema: u32,
    pub path: crate::WirePath,
}
pub const OPERATION_CLIENT_IMPORT: &str = "client.import";
/// A one-time transfer of the already-versioned client persistence artifact.
/// This is not a domain message: only the named client document codec may
/// interpret the bytes. Backend definitions remain separate registry DTOs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireClientImport {
    pub schema: u32,
    pub backend: WireBackendId,
    pub format: String,
    pub bytes: Vec<u8>,
}
pub const CLIENT_IMPORT_FORMAT: &str = "octarium-client-state-v4";
pub const MAX_CLIENT_IMPORT_BYTES: usize = 1024 * 1024;
pub const OPERATION_REGISTRY_REMOVE: &str = "registry.remove_captured";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireRegistryRemoval {
    pub schema: u32,
    pub authority: WireCapturedRegistryAuthority,
    pub workspaces: Vec<String>,
    pub project: Option<String>,
    /// Backend-issued preparations whose commits and physical progress the
    /// daemon independently verifies. Ordered exactly as `workspaces`.
    pub releases: Vec<crate::WireReleasePreparation>,
    /// The initiating client flushed its captured reference removals before
    /// requesting durable backend deletion. This is an ordering assertion, not
    /// permission to bypass the daemon's registry or runtime fences.
    pub client_state_flushed: bool,
    /// Remaining caller deadline, not a process-local clock value.
    pub timeout_ms: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireRegistryRemovalReceipt {
    pub schema: u32,
    pub backend: WireBackendId,
    pub generation: String,
    pub original_revision: u64,
    pub revision: u64,
    pub removed: Vec<WireWorkspaceDefinition>,
    pub project: Option<WireProjectMetadata>,
}
