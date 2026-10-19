//! Shared session presentation values; no execution or release authority.
use std::time::Instant;

/// Delivery mode for the next queued prompt of one session.
///
/// This is per-session transient state, not conversation history: moving a panel
/// between panes must not reset it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComposerMode {
    #[default]
    Steer,
    FollowUp,
}

/// Lifecycle phase of the close state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosePhase {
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
    ForceStopping { generation: u64 },
    /// All owned state is released; remove the tab and drop the resource.
    Closed,
}

/// Outcome of a close request for one session resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseRequest {
    /// No runtime and no active work; release subscriptions and tasks, then
    /// remove the tab. This is the only request that becomes closed at once.
    ReleaseImmediately,
    /// An idle session still owns a live process. Release subscriptions and
    /// tasks, stop this generation, and acknowledge with the owning resource's
    /// note_stopped operation. The resource keeps ownership until
    /// that acknowledgement, so the child cannot be dropped silently.
    ReleaseRuntime { generation: u64 },
    /// Active work; the caller must ask for Stop and Close or Cancel.
    AwaitDecision,
    /// A close is already in progress; the request is a no-op.
    AlreadyClosing,
}

/// What the caller must do after the user confirms Stop and Close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopDirective {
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
