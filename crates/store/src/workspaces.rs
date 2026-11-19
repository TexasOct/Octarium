//! Workspace orchestration and the v3 GPUI dock wire adapter.
pub(crate) mod api;
pub mod dock;
pub mod layout;
pub mod mount;
pub mod registry;
pub mod restore;
pub mod service;
pub mod switch;

pub use api::{
    CapturedRegistryRemoval, RegistryAccess, RegistryRemovalFailure, RegistryRemovalReceipt,
    SessionReadRegistry, SessionReadSource, WorkspaceDispatchAdmission, WorkspaceDispatchWinner,
    WorkspaceNativeAckRecorder, WorkspaceRegistryAdapter, WorkspaceRegistryKey,
};
