#![recursion_limit = "512"]
//! Retained Sessions views, client drafts and typed service operations.
use minipi_domain as domain;
use minipi_i18n as i18n;
use minipi_ui_theme as theme;
mod controller;
pub mod draft_image;
pub use controller::{
    CloseDecisionStatus, CloseIntentKey, CommandFeedback, DrainResult, InspectionDispatchState,
    OpenResult, SubagentInspectionSink, TypedCatalogOutcome,
};
mod handle;
mod host;
mod input_policy;
pub use handle::{
    ObservationRefreshReceipt, SessionMount, SessionObservation, SessionsHandle, SessionsOwnerId,
    SessionsRead, WeakSessionObservation, WeakSessionsHandle,
};
pub use host::{register_session_kind, session_key, session_registration};
mod panel;
mod resource;
pub use minipi_domain::session::presentation::{
    ClosePhase, CloseRequest, ComposerMode, StopDirective,
};
#[cfg(test)]
use minipi_pi as pi;
#[cfg(test)]
use minipi_sessions as sessions;
#[cfg(test)]
use minipi_test_support as test_support;
use minipi_ui_message::transcript_input;
pub use panel::{
    ComposerSnapshot, FileOpenSink, FileTarget, NewAgentSessionSink, NewSessionCompletion,
    NewSessionSink, RowRenderObserver, SessionPanel, StreamPresentationSnapshot,
    StreamScrollSnapshot,
};
pub use resource::{SessionResource, SessionsViewPolicy};
