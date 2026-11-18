//! The live-session port.
//!
//! One host owns the sessions it started. Mutations require `&mut self`: there
//! is exactly one writer per host, and callers hold it behind a mutex or own it
//! on a worker thread.
//!
//! # Delivery obligations
//!
//! These are the behaviours the Pi adapter had to satisfy in practice. Every
//! implementation inherits them because the pump relies on them:
//!
//! 1. **Wake after enqueue.** An accepted event is drainable before the registered [`AgentWake`]
//!    runs, and the wake runs for every accepted event, including any terminal event that is
//!    enqueued. A coalesced signal is fine; losing the last one is not.
//! 2. **No interval.** Peers never learn about an event by waiting out a timer. An empty
//!    [`AgentRuntimeHost::poll`] means "nothing was pending", never "ask again later".
//! 3. **`poll` drains, it never waits.** It must not block on the agent.
//! 4. **`stop` is bounded and blocking.** It runs off the UI thread and reports the physical stop
//!    attempt. Terminal event delivery can remain pending until a subsequent drain; callers must
//!    retain exact-generation custody. Explicit successful stop may suppress an Exited event;
//!    physical outcomes do not replace queue drain barriers.
//! 5. **Reaping releases producers.** Output that can no longer be delivered is abandoned rather
//!    than blocking a reader thread forever.
//!
//! This revision models the long-lived sessions exercised by the current
//! implementation. A different process lifetime requires its own explicit
//! contract; it is not inferred from another tool's transport format.

use std::{sync::Arc, time::Duration};

use octarium_domain::SessionId;
use octarium_logging::{LogContext, Logger};

use crate::{
    AgentEnvelope, AgentLaunchRequest, AgentStartError, AgentStopOutcome, Generation, Receipt,
    SessionIntent, custody::QueueCustody, error::AgentCommandError, subagents::SubagentObserver,
};

/// Non-blocking wake attached to the event sink.
///
/// Implementations must return promptly and must not call into the UI directly.
pub type AgentWake = Arc<dyn Fn() + Send + Sync>;

/// Lifecycle of one session inside a host.
///
/// Deliberately narrower than the product's `RuntimeState`: crash/retry/idle are
/// projected from [`crate::AgentEvent`]s, not from this status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentStatus {
    NotRunning,
    Running { generation: Generation },
    Stopping { generation: Generation },
}

impl AgentStatus {
    pub fn generation(&self) -> Option<Generation> {
        match self {
            Self::NotRunning => None,
            Self::Running { generation } | Self::Stopping { generation } => Some(*generation),
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

/// Successful startup confirms native identity before any prompt is admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AgentStartResult {
    pub generation: Generation,
    pub native: crate::NativeSessionIdentity,
}

impl AgentStartResult {
    pub fn new(generation: Generation, native: crate::NativeSessionIdentity) -> Self {
        Self { generation, native }
    }
}

/// Opt-in partial drain bounded by source records examined, not by output size.
///
/// [`Self::max_envelopes_per_record`] is the conservative number of envelopes
/// the implementation's normalization can emit for one examined source record
/// (Pi declares 2 because one tool record also emits its presentation/output
/// annotation). Callers reserve
/// `max_records.saturating_mul(max_envelopes_per_record())` envelope slots
/// before accepting a batch. An odd spare envelope slot cannot admit another
/// source record safely; the implementation must not split an event pair to
/// fill it.
///
/// Every examined source record consumes one unit of `max_records`, including
/// stale or rejected records, and each deferred completion is itself a record.
/// A returned batch therefore contains at most
/// `max_records.saturating_mul(max_envelopes_per_record())` envelopes. The
/// implementation may not overread, run a hidden unbounded drain, retain an
/// internal remainder or truncate a normalized group.
///
/// `poll(0)` is a strict no-op: it returns empty before any reaping,
/// correlation or normalization mutation. A call with a positive quota may
/// still return empty, for example when it only examined stale records while
/// valid records remain queued. Such a partial or stale-only batch is not the
/// ordinary [`AgentRuntimeHost::poll`] emptiness guarantee and proves neither
/// exhaustion nor queue custody. Consumers must retain readiness and actively
/// continue the bounded drain without waiting for another wake.
///
/// Availability and `max_envelopes_per_record` stay stable throughout the
/// exclusive borrow returned by [`AgentRuntimeHost::bounded_poll`], including
/// repeated polls and runtime liveness changes caused by those polls. Wrappers
/// may rely on that stability while forwarding. After other host operations,
/// callers reacquire the port and its multiplier; neither may be cached across
/// lifecycle mutations such as a multiplexer creating another child host.
///
/// This is an opt-in partial-drain contract. The required ordinary
/// [`AgentRuntimeHost::poll`] keeps its full-drain contract. This port does not
/// itself reserve queue space or provide backpressure, producer progress
/// control or durable custody.
pub trait BoundedPoll {
    /// Conservative envelope count one examined source record can produce.
    fn max_envelopes_per_record(&self) -> usize;

    /// Examine at most `max_records` source records and return their normalized
    /// envelopes. See the trait contract for the zero, emptiness and quota
    /// rules.
    fn poll(&mut self, max_records: usize) -> Vec<AgentEnvelope>;

    /// Examine at most `max_records` source records and report whether this
    /// call actually observed the port's current source queues empty and its
    /// retained completion output drained.
    ///
    /// The default is conservative: it reports [`BoundedPollBatch::drained`]
    /// as `false` even for an empty batch, because [`Self::poll`] carries no
    /// exhaustion evidence. `drained` is a point-in-time observation, not a
    /// physical producer join, perpetual quiescence, source commit or consumer
    /// custody drain. A future enqueue or wake still needs consumer epoch
    /// fencing. `poll_with_status(0)` is a strict no-op returning the default
    /// batch.
    fn poll_with_status(&mut self, max_records: usize) -> BoundedPollBatch {
        if max_records == 0 {
            return BoundedPollBatch::default();
        }
        BoundedPollBatch {
            envelopes: self.poll(max_records),
            drained: false,
        }
    }
}

/// Result of one bounded drain with conservative exhaustion evidence.
///
/// [`Self::drained`] is true only when this call observed the port's current
/// source queues empty and any retained completion output drained. It never
/// implies producer join or custody.
#[derive(Debug, Default)]
pub struct BoundedPollBatch {
    pub envelopes: Vec<AgentEnvelope>,
    pub drained: bool,
}

/// Ownership and transport for a set of live sessions.
pub trait AgentRuntimeHost: Send {
    /// Optional safe logger. Bounded emission only; never raw protocol bytes.
    fn set_logger(&mut self, _logger: Option<Logger>) {}

    /// Canonical logging identity applied to the matching process start.
    /// Old events keep the identity they were emitted with.
    fn bind_session_identity(&mut self, _session: &SessionId, _context: LogContext) {}

    /// Attach the wake this host must signal once an event is drainable.
    ///
    /// Signalling before the event is enqueued lets an empty `poll` swallow it;
    /// signalling only for some events starves the pump. See the module
    /// delivery obligations.
    fn set_event_ready_wake(&mut self, _wake: Option<AgentWake>) {}

    /// Explicit responding client interest. Absence must fail closed; dropping
    /// the last guard cancels old requests rather than reviving them on reconnect.
    fn set_permission_consumer(
        &mut self,
        _consumer: octarium_domain::session::permission::PermissionConsumer,
    ) {
    }

    fn status(&self, session: &SessionId) -> AgentStatus;

    /// Bring a session up and return its generation. The implementation owns
    /// discovery, argv, environment, storage layout and handshake, and may block
    /// on any of them: callers run this off the UI thread.
    /// The complete captured request is authoritative. Implementations interpret
    /// their own native resume references and explicitly refuse unsupported ones.
    fn start(&mut self, request: AgentLaunchRequest) -> Result<AgentStartResult, AgentStartError>;

    /// Deliver one intent. Returns a receipt for intents whose answer arrives
    /// asynchronously ([`crate::AgentEvent::Response`]); other intents may return
    /// a receipt that nothing correlates to.
    fn send(
        &mut self,
        session: &SessionId,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError>;
    /// Dialog replies have no ordinary asynchronous command receipt.
    fn extension_response_typed(
        &mut self,
        session: &SessionId,
        reply: crate::ExtensionReply,
    ) -> Result<(), AgentCommandError>;

    /// Blocking, bounded shutdown. Callers run this off the UI thread. The
    /// outcome describes the physical stop attempt, not delivery of an Exited
    /// envelope. Terminal I/O and exit delivery can remain pending for poll;
    /// consumers retain exact-generation custody until their lifecycle checks pass.
    fn stop(&mut self, session: &SessionId, timeout: Duration) -> AgentStopOutcome;

    /// Drain already-produced envelopes without waiting.
    ///
    /// Callers reach this method because a wake fired or a write completed, never
    /// because an interval elapsed.
    fn poll(&mut self) -> Vec<AgentEnvelope>;

    /// Optional bounded neutral drain, when the implementation can honor the
    /// [`BoundedPoll`] source-record quota. `None` means unsupported; callers
    /// must not silently fall back to unbounded [`Self::poll`] while claiming
    /// bounded operation.
    fn bounded_poll(&mut self) -> Option<&mut dyn BoundedPoll> {
        None
    }

    /// Queue-response custody, when the agent can protect accepted responses
    /// through physical stop and prove their eventual drain. This port remains
    /// available while reservations outlive the current runtime generation.
    /// `None` supplies neither reservation authority nor drain proof; callers
    /// keep their conservative barrier.
    fn queue_custody(&mut self) -> Option<&mut dyn QueueCustody> {
        None
    }

    /// Subagent inspection/steering, when [`crate::Capability::SubagentControl`]
    /// is declared. `None` means the capability must not be declared.
    fn subagents(&mut self) -> Option<&mut dyn SubagentObserver> {
        None
    }
}

#[cfg(test)]
mod tests;
