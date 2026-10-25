#![recursion_limit = "512"]
//! Retained Sessions views, client drafts and typed service operations.
use minipi_domain as domain;
use minipi_i18n as i18n;
use minipi_ui_theme as theme;
mod controller;
pub use controller::{
    CloseDecisionStatus, CloseIntentKey, CommandFeedback, DrainResult, InspectionDispatchState,
    OpenResult, SubagentInspectionSink, TypedCatalogOutcome,
};
mod handle;
mod host;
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
use minipi_ui_message::transcript_input;
pub use panel::{
    ComposerSnapshot, FileOpenSink, FileTarget, RowRenderObserver, SessionPanel,
    StreamPresentationSnapshot, StreamScrollSnapshot,
};
pub use resource::{SessionResource, SessionsViewPolicy};

#[cfg(test)]
use minipi_test_support as test_support;

#[cfg(test)]
use minipi_backend::sessions;
#[cfg(test)]
use minipi_pi as pi;
