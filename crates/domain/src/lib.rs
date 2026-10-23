pub mod display;
pub mod files;
pub mod session;
pub mod settings;
pub mod workspace;

pub use session::activity::{ActivityItem, ActivityKind, ActivityState};
pub use session::catalog::{RuntimeState, SessionCatalog, SessionSummary};
pub use session::command::CommandKind;
pub use session::conversation::{
    ConversationDrafts, ConversationPhase, DiagnosticOrigin, ExtensionWidgetState,
    HistoryApplyMode, HistoryEffect, MarkerKind, TimelineItem, TimelineMarker, TimelineSource,
    UnknownTimelineItem,
};
pub use session::identity::SessionId;
pub use session::projection::{ConversationSnapshot, ConversationState, StreamingMessage};
