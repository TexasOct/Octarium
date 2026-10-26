pub mod display;
pub mod files;
pub mod session;
pub mod settings;
pub mod workspace;

pub use session::{
    activity::{ActivityItem, ActivityKind, ActivityState},
    catalog::{RuntimeState, SessionCatalog, SessionSummary},
    command::CommandKind,
    conversation::{
        ConversationDrafts, ConversationPhase, DiagnosticOrigin, ExtensionWidgetState,
        HistoryApplyMode, HistoryEffect, MarkerKind, TimelineItem, TimelineMarker, TimelineSource,
        UnknownTimelineItem,
    },
    identity::SessionId,
    projection::{ConversationSnapshot, ConversationState, StreamingMessage},
};
