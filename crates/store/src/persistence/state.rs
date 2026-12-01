//! Split-generation documents of the activated pair.
//!
//! The backend document owns project/workspace definitions, the client document
//! owns preferences, navigation and neutral dock snapshots. Both are stored in
//! the same published generation and validated against each other.

pub(super) mod backend_state;
pub(super) mod client_state;

pub use self::{
    backend_state::{
        AcceptedWorkspaceUserText, BACKEND_STATE_VERSION, BackendStateError, BackendStateV2,
        BackendStateV3, BackendStateV4, BackendStateV5, BackendStateV6, SessionBinding,
        WorkspaceAutoNameOutcome, WorkspaceUserTextCandidate, decode_backend_state,
        workspace_user_text_candidate,
    },
    client_state::{
        CLIENT_STATE_VERSION, ClientBackendState, ClientStateError, ClientStateV4,
        valid_workspace_reference,
    },
};
