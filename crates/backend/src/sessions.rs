//! Per-session runtime coordination and retained state, independent of GPUI.

pub(crate) mod resource;
pub(crate) mod runtime;

pub mod service;

pub use resource::settings::{
    SessionSettings, SettingsFailure, SettingsFailureKind, SettingsIntent, SettingsOperation,
    SettingsStage,
};
pub use resource::{
    BlockIdentity, ClosePhase, CloseRequest, CloseStateError, ComposerMode, EventRejection,
    RoutedEvent, RuntimeAttachError, RuntimeLease, SessionResource, StopDirective,
    TranscriptRevision, WorkspaceSwitchCommit, WorkspaceSwitchError, WorkspaceSwitchPrepare,
};
pub use runtime::host::{
    AcceptedPrompt, DeferredIntent, PendingCommand, PendingIntent, PromptReceipt,
    SessionRuntimeHost,
};
pub use service::{
    DrainResult, ExecutionFeedback, ExecutionReady, IdleRelease, RetiringStart,
    RoutedExecutionEvent, RuntimeAdapter, RuntimeService, StartOutcome, WorkerJob, WorkerSpawner,
};
