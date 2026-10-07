//! Retained state and lifecycle for one open Pi session.
//!
//! This resource stays free of GPUI. The session panel adapter
//! owns entities such as the message scroller, tasks, and `Subscription`s while
//! this resource owns the retained state those entities read and write.
//!
//! Exactly one [`SessionResource`] is retained per [`SessionId`] while that
//! session has an open tab. It owns everything that must survive focus changes,
//! pane moves, locale or theme changes, and suspended rendering:
//!
//! - the normalized [`ConversationState`]: timeline, drafts, steering and
//!   follow-up queues, activities, extension dialogs/widgets, model and
//!   thinking-level markers;
//! - the owned runtime generation and the catalog runtime state;
//! - [`PresentationState`]: active/inactive, composer delivery mode, expanded
//!   timeline rows;
//! - the close decision and the matching runtime generation; the controller
//!   owns bounded shutdown and its forced fallback.
//!
//! No type here is GPUI. It holds no entity, task, or `Subscription`. The
//! caller (a session panel or the shell) owns those and
//! drops them when the resource reports a close directive, which is why the
//! close API returns [`CloseRequest`] and [`StopDirective`]
//! instead of performing teardown itself.
//!
//! It also never parses Pi protocol payloads. Transport decoding stays in
//! `src/pi`; [`SessionResource::route_runtime_event`] consumes already
//! normalized [`RuntimeEvent`] values and applies only model-side effects.
//!

use std::collections::HashSet;
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::domain::{
    ConversationDrafts, ConversationState, RuntimeState, SessionId, SessionSummary,
};
use crate::pi::protocol::{DecodedRecord, PiEvent, RpcResponse};
use crate::pi::runtime::{RuntimeEvent, RuntimeEventKind};

/// Delivery mode for the next queued prompt of one session.
///
/// This is per-session transient state, not conversation history: moving a panel
/// between panes must not reset it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ComposerMode {
    #[default]
    Steer,
    FollowUp,
}

/// Permission token for the runtime generation currently owned by a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RuntimeLease {
    generation: u64,
}

impl RuntimeLease {
    /// Process generation reported by the runtime supervisor.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
}

/// Why a resource refused to attach another runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeAttachError {
    /// A live runtime is already attached. Focus the existing tab instead of
    /// starting a second runtime for the same session identity.
    AlreadyAttached { generation: u64 },
    /// A close decision or stop is in progress; it accepts no new runtime.
    Closing,
    /// The resource was released by a completed close.
    Disposed,
    /// The generation is not newer than one this resource already owned.
    ///
    /// Process generations only move forward, so reusing or stepping back to an
    /// older generation would let late events from the superseded runtime pass
    /// the generation check.
    StaleGeneration { generation: u64, latest: u64 },
}

impl fmt::Display for RuntimeAttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyAttached { generation } => {
                write!(
                    formatter,
                    "runtime generation {generation} is already attached"
                )
            }
            Self::Closing => formatter.write_str("session resource is closing"),
            Self::Disposed => formatter.write_str("session resource is disposed"),
            Self::StaleGeneration { generation, latest } => write!(
                formatter,
                "runtime generation {generation} is not newer than {latest}"
            ),
        }
    }
}

impl std::error::Error for RuntimeAttachError {}

/// Identity of the timeline row a scroll view is anchored to.
#[derive(Clone, Debug, PartialEq)]
#[cfg(test)]
pub(crate) struct ScrollAnchor {
    /// Stable identity of the anchored timeline item. Item identity is the
    /// authoritative part of the anchor.
    pub(crate) item_id: String,
    /// Offset of the anchored row from the top of the viewport, in pixels.
    ///
    /// This is a best-effort hint, not a restoration contract. Wrapped rows,
    /// font metrics, and a changed viewport can make the old pixel offset land
    /// somewhere else, so the panel's scroller is free to clamp or discard it
    /// and keep only the anchored row visible.
    pub(crate) offset: f32,
}

/// Logical scroll intent for one session timeline.
///
/// This test-only logical anchor checks that resource identity survives focus
/// changes. The retained panel's `MessageScrollerState` owns the live viewport;
/// this model does not restore a row or promise any pixel-offset persistence.
#[derive(Clone, Debug, PartialEq)]
#[cfg(test)]
pub(crate) struct TimelineScrollState {
    follow_tail: bool,
    anchor: Option<ScrollAnchor>,
}

#[cfg(test)]
impl Default for TimelineScrollState {
    fn default() -> Self {
        Self {
            follow_tail: true,
            anchor: None,
        }
    }
}

#[cfg(test)]
impl TimelineScrollState {
    /// True while the viewport tracks new timeline items.
    pub(crate) fn is_following_tail(&self) -> bool {
        self.follow_tail
    }

    /// The anchored row, if the viewport is detached from the tail.
    pub(crate) fn anchor(&self) -> Option<&ScrollAnchor> {
        self.anchor.as_ref()
    }

    /// Detaches from the tail and pins the viewport to one timeline row.
    ///
    /// `offset` is a soft hint for the row's on-screen position. The row
    /// identity decides which item is kept in view.
    pub(crate) fn anchor_to(&mut self, item_id: impl Into<String>, offset: f32) {
        self.follow_tail = false;
        self.anchor = Some(ScrollAnchor {
            item_id: item_id.into(),
            offset,
        });
    }
}

/// Transient per-session presentation state.
///
/// `PresentationState` never mirrors conversation content; it only records how
/// this session is currently presented.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PresentationState {
    active: bool,
    composer_mode: ComposerMode,
    expanded_items: HashSet<String>,
}

impl PresentationState {
    /// True while this session is the mounted foreground tab.
    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn composer_mode(&self) -> ComposerMode {
        self.composer_mode
    }

    pub(crate) fn set_composer_mode(&mut self, mode: ComposerMode) {
        self.composer_mode = mode;
    }

    /// Whether one timeline row is expanded in the conversation view.
    pub(crate) fn is_expanded(&self, item_id: &str) -> bool {
        self.expanded_items.contains(item_id)
    }

    /// Records the expansion state of one timeline row.
    pub(crate) fn set_expanded(&mut self, item_id: impl Into<String>, expanded: bool) {
        let item_id = item_id.into();
        if expanded {
            self.expanded_items.insert(item_id);
        } else {
            self.expanded_items.remove(&item_id);
        }
    }

    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
}

/// Owned runtime generation. `attached` is false before the first start, after a
/// process exit, and after a completed close.
///
/// `latest` is the high-water mark of generations this resource has owned. It
/// survives detach and release, so a reused or backward generation can be
/// rejected instead of quietly re-authorizing stale events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RuntimeSlot {
    generation: u64,
    attached: bool,
    latest: u64,
}

impl RuntimeSlot {
    fn lease(&self) -> Option<RuntimeLease> {
        self.attached.then_some(RuntimeLease {
            generation: self.generation,
        })
    }
}

/// Lifecycle phase of the close state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClosePhase {
    /// The tab is open and no close has been requested.
    Open,
    /// An active session waits for the user to choose Stop and Close or Cancel.
    ///
    /// The generation is the runtime this close would have stopped when the
    /// request was recorded, or `None` when the remaining work owned no live
    /// process. It is a record of the decision, not an authority: the process
    /// can exit while the user decides, so confirmation re-reads the live lease
    /// and falls back to an immediate release when there is nothing left to
    /// stop.
    Decision { generation: Option<u64> },
    /// Stop and Close was accepted and the graceful deadline is still open.
    Stopping { generation: u64, deadline: Instant },
    /// The graceful deadline elapsed; the caller must force-kill the process.
    /// Retained for the shell's in-flight close-state matcher; the supervisor
    /// owns forced shutdown rather than transitioning this resource in product.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "shell close matcher still names this phase")
    )]
    ForceStopping { generation: u64 },
    /// All owned state is released; remove the tab and drop the resource.
    Closed,
}

/// Outcome of a close request for one session resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseRequest {
    /// No runtime and no active work; release subscriptions and tasks, then
    /// remove the tab. This is the only request that becomes closed at once.
    ReleaseImmediately,
    /// An idle session still owns a live process. Release subscriptions and
    /// tasks, stop this generation, and acknowledge with
    /// [`SessionResource::note_stopped`]. The resource keeps ownership until
    /// that acknowledgement, so the child cannot be dropped silently.
    ReleaseRuntime { generation: u64 },
    /// Active work; the caller must ask for Stop and Close or Cancel.
    AwaitDecision,
    /// A close is already in progress; the request is a no-op.
    AlreadyClosing,
}

/// What the caller must do after the user confirms Stop and Close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StopDirective {
    /// Issue a graceful stop or abort for this runtime generation.
    Stop { generation: u64 },
    /// A stop was already issued for this close.
    AlreadyStopping,
    /// No live process owns the remaining work; release the tab directly.
    ///
    /// Only returned when the resource holds no attached runtime at the moment
    /// the decision is confirmed, so it never drops a running child.
    ReleaseImmediately,
}

/// Invalid close-state transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseStateError {
    /// Stop and Close was confirmed without a pending close request.
    NoDecisionPending,
    /// Stop and Close was confirmed after the resource was released.
    Released,
}

impl fmt::Display for CloseStateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NoDecisionPending => "no close decision is pending",
            Self::Released => "the session resource is already released",
        })
    }
}

impl std::error::Error for CloseStateError {}

/// Result of preparing one retained session for a workspace switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceSwitchPrepare {
    Ready { generation: Option<u64> },
    NeedsDecision { generation: Option<u64> },
}

/// Generation-bound result of committing a prepared workspace release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceSwitchCommit {
    Released,
    Stop { generation: u64 },
}

/// A workspace-switch token or captured generation no longer matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceSwitchError {
    NoPreparation,
    StalePreparation,
    DecisionRequired,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WorkspacePreparation {
    token: u64,
    generation: Option<u64>,
    needs_decision: bool,
    approved: bool,
}

/// Test-only progress simulation; the controller uses supervisor stop outcomes.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseProgress {
    NotClosing,
    Stopping { remaining: Duration },
    ForceStopRequired { generation: u64 },
    Released,
}

pub(crate) const DEFAULT_STOP_GRACE: Duration = Duration::from_millis(750);

/// Why a routed runtime event was rejected by its intended resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventRejection {
    /// The event names a different session; it belongs to another resource.
    ForeignSession,
    /// The event generation is not the attached generation: it is a late event
    /// from a superseded runtime, or no runtime is attached.
    StaleGeneration,
    /// The resource was released by a completed close.
    Disposed,
    /// The resource accepted Stop and Close; late events no longer mutate it.
    Closing,
}

/// Model-side result of routing one normalized runtime event.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RoutedEvent {
    /// Applied to this resource's conversation and runtime state.
    Applied,
    /// An RPC response belongs to the session controller, not to the session
    /// model. Boxed for the same reason as [`DecodedRecord::Event`].
    ///
    /// The controller correlates the response id with the command it issued and
    /// projects the payload: history batches from `get_entries`, `get_state`
    /// snapshots, session-name changes, model and thinking-level changes, and
    /// the `clear_queue`/`abort` acknowledgements. This resource only hands the
    /// raw response back, so there is a single response decoder in the process.
    RpcResponse(Box<RpcResponse>),
    /// The Pi process exited; the caller must release the runtime handle.
    RuntimeExited { code: Option<i32> },
    /// Nothing changed.
    Rejected(EventRejection),
}

/// All retained state for one open Pi session.
#[derive(Debug)]
pub(crate) struct SessionResource {
    pub(crate) settings: settings::SessionSettings,
    summary: SessionSummary,
    runtime: RuntimeSlot,
    conversation: ConversationState,
    transcript_revision: provenance::TranscriptRevision,
    presentation: PresentationState,
    #[cfg(test)]
    scroll: TimelineScrollState,
    close: ClosePhase,
    workspace_preparation: Option<WorkspacePreparation>,
    stop_grace: Duration,
}

mod provenance;
mod routing;
pub(crate) mod settings;
pub(crate) use provenance::{BlockIdentity, TranscriptRevision};
mod state;
mod workspace;
