# Retained runtime owner identity

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope / Trigger

Use this contract when an asynchronous command must survive ordinary startup
transitions of one retained session and reject a newly opened owner with an
equal `SessionKey`. It covers the private canonical resource identity used by
`EnsureSessionRuntime`, `RenameSession` and `DiscoverSessionCommands` continuations.
Broader B5, failure, timeout, replacement, publication,
UI and desktop acceptance are not established by the historical receipts below.
The bounded attachment, failure,
timeout and attached-close/reopen controls below do not accept those broader
paths.

## 2. Signatures

The selected public command and terminal result are:

```rust
Command::EnsureSessionRuntime { session: SessionKey }
CommandResult::RuntimeAttached { lease: RuntimeLease }
Command::RenameSession {
    session: SessionKey,
    name: String,
    expected_service: ServiceId,
    expected_opening_incarnation: u64,
}
CommandResult::Applied { revision: u64 }
Command::DiscoverSessionCommands { session: SessionKey }
CommandResult::SessionCommandsDiscovered { lease: RuntimeLease, commands: Vec<SessionCommand> }
```
Persistent rename retains its original request through opening reads and exact
runtime attachment; UI submits no follow-up command. Validate the name, scope,
capability and lifecycle before starting. Unlike explicit Connect, rename requires
successful history/catalog reads. Each rename keeps its own payload and original
startup deadline, even when sharing an attachment attempt. Before dispatch,
revalidate the exact lease, capability and release/queue guards. Failure,
retirement or deadline settles that original outcome; late startup cannot replay
it. `Applied` requires the exact native success acknowledgment and retained title
publication. Native rejection preserves its actual reason; unknown-outcome timeout
retains exact receipt custody without replay, and a late acknowledgment cannot
rewrite the timed-out observer. Dormant unsaved display metadata continues to use
`SetSessionTitle` without startup.

Ordinary rename checks its captured service and exact public
`OpeningSnapshot.incarnation` once, before admission-side effects or startup,
against current session membership and canonical retained opening. A changed
incarnation refuses with `StaleRevision`; a stale service refuses with
`StaleService`. Opening tokens are servicewide monotonically nonreusing, including
a same-key close/reopen. No new public owner token is introduced. Auto-idle may
retain the same public incarnation and canonical owner: such a capture remains
eligible despite generation becoming `None`. After acceptance, normal startup
incarnation/generation changes use the private retained-owner, attempt, worker
and exact-lease fences, not a second check of the captured public incarnation.
This adds no queue, retry or automatic replay.

Command discovery may start or join a dormant runtime. One original request owns
opening reads, attachment and the correlated command-inventory response; attachment
is not its terminal result. Its admission deadline spans both phases (the 60-second
startup budget plus the 10-second discovery budget), without reset on handoff.
Already-attached discovery does not require successful unrelated opening reads.
Before transport admission and reply adoption, validate the exact lease and retained
owner. Unsent mutex contention may retry within that original deadline; an accepted
receipt is not resent. Timeout or service retirement settles the original retained
outcome, and late replies cannot change it. Legacy catalog queries remain
attached-runtime reads, not a client-side startup continuation.

The Backend keeps identity private to its crate:

```rust
pub(crate) struct RetainedOwner(std::sync::Arc<()>);

// SessionResource
pub(crate) fn retained_owner(&self) -> RetainedOwner;

// RetainedOwner: Clone + Debug; deliberately no value PartialEq
pub(crate) fn same_owner(&self, other: &Self) -> bool;
```

`same_owner` uses `Arc::ptr_eq`. The normal `SessionResource::new` constructor
allocates a fresh marker. No UI API, snapshot field or environment key exposes
the marker.

## 3. Contracts

Capture the marker from the actual canonical resource at semantic admission.
Each pending cohort retains only its identity allocation, not the resource,
runtime adapter, worker or mutable execution capability. While that marker is
retained, a newly constructed resource cannot reuse its identity allocation.
History, settings, title and runtime updates mutate the retained resource in
place and leave its marker unchanged. A close followed by a fresh construction
creates a different marker even for the same session key.

`opening::invalidate_opening_transitions` advances `open_epochs` and
`RetainedOpening.incarnation` on normal Starting/attached-generation transitions
and preparation/close transitions. Registration equality does not make either a
stable owner identifier. Preserve these public opening fences and their existing
invalidation behavior.

Keep the pre-attempt opening/catalog fence, scope and lifecycle guards, exact
startup-attempt identity and worker token, and exact service/canonical lease
checks. Compare the current canonical marker before accepting a pending
attempt's outcome. Matching identity alone neither attaches a runtime nor proves
semantic Running, settings confirmation or future transport readiness.

### Close before attachment and late startup outcomes

Preserve two distinct completion boundaries. An accepted generation-None close
may remove the retained session and return `Applied { revision: 0 }` immediately;
it need not keep the close observer Pending until a captured startup producer
finishes. Applied establishes the immediate logical close, not physical runtime
absence or a completed exact stop. An attached close instead retains its
observer through exact release and returns `Released { lease }` only at that
boundary. Existing preparation/lifecycle refusals remain authoritative; this
distinction cannot bypass Starting or a stale approval.

An outstanding producer and its eventual cleanup remain service-owned after
logical close. Validate the original attempt/token and canonical ownership before
attachment. An ineligible late result cannot attach to a reopened resource with
the same SessionKey; cleanup targets only its exact generation. Share an already
pending exact stop, never reattach a generation with a retained stop record, and
do not introduce a new acknowledgement wait for a generation already proved
reaped by a successful exact stop. A terminal failure is not that proof. Preserve
an original timeout/refusal and retain uncertain cleanup custody rather than
rewriting it as success.

Direct generation-None close and late-producer cleanup still need dedicated
end-to-end controls for that accepted immediate branch. This is a coverage
obligation, not a requirement to replace Applied with a physically waiting close
or a claim that source-bound attachment controls establish the whole chain.

## 4. Validation & Error Matrix

| Condition | Required behavior |
| --- | --- |
| No canonical resource at admission or advance | `NotOpen`, `"session is not open"`; no implicit creation. |
| Initial opening/catalog fence changes before attempt capture | Retain the existing `StaleRevision`, `"opening incarnation changed"` refusal. |
| Normal runtime transition after attempt capture, same canonical marker | Continue existing attempt/lease validation; an epoch change alone cannot reject this owner. |
| Canonical marker differs when the owner comparison is reached | `StaleRevision`, `"canonical session owner changed"`; never settle from the replacement's lease. |
| Preparation, close, service retirement or other earlier guard refuses | Preserve that guard's structured refusal; marker equality cannot bypass it. |
| A close preparation captured before an opening transition is committed afterward | Preserve `StaleRevision`, `"retained session identity or opening changed"`; cancellation remains a separate public operation. |
| Fresh attached close completes after exact-generation physical release | Preserve `CommandResult::Released { lease }` with the original exact lease. The generation-None immediate path instead returns `Applied { revision: 0 }`. |

## 5. Good/Base/Bad Cases

- Good: Hold genuine opening jobs, admit duplicate original requests, join the
  native start job, and settle both requests with the exact attached lease while
  the same resource's opening epoch advances.
- Base: Ordinary dormant opening allocates a resource marker; unchanged retained
  opening keeps the existing resource and its marker.
- Bad: Compare unchanged `open_epochs` after starting; erase opening invalidation
  to force success; use `Arc<()>` value equality; copy owner identity from a UI
  snapshot; retain execution ownership inside the marker.

## 6. Tests Required

`runtime_intent_public_duplicates_attach_without_prompt_or_name` has a bounded
whole-owning compile and actual focused pass. Its assertions cover held genuine
history/catalog jobs, original Pending/Executing requests, real joined job
execution, one exact selected start tuple, both original completions and retained
outcomes, exact canonical/service lease, no Prompt/name command, Starting without
fabricated confirmation, and unchanged saved bytes/root-inclusive filesystem.

`runtime_intent_public_failure_retains_unicode_native_detail` has a separate
bounded focused pass. It checks the original complete request errors, verbatim
Unicode/newline native failure, preserved catalog ReadFailed/settings fields,
one Crashed/Diagnostic pair, exact start tuple and unchanged command/stop/file
effects. The actual executor can queue a poll before a start; capture and join
the existing batch rather than assuming its first opaque job is the start.

`runtime_intent_public_timeout_preserves_failure_before_late_success` also has
a bounded focused pass. It holds actual jobs through the original startup
deadline, checks the terminal timeout before executing them, and joins the late
start and exact-generation stop. The original error remains terminal, the
runtime is absent, and settings, diagnostics and filesystem checks still hold.
These passes bind separate source points; they are not a combined/full suite
execution or acceptance of the UI facade.

`runtime_intent_public_close_reopen_never_attaches_old_observer_to_new_owner`
has a separate whole-owning compile and focused native pass. It asserts the
stale preparation refusal and complete retained error, cancels that actual
token, and joins the original startup. The canonical marker remains identical
while the previously refused observer remains terminal. A fresh preparation
captures the actual attached lease. Close remains Pending until joined physical
stop and returns Released with that exact lease. Canonical/service/native and
fresh public snapshot absence precede same-key reopening, which creates a new
marker and lease. Both complete start tuples, both normal correlated bootstrap
reads, exact old stop and root-inclusive filesystem equality are checked.

This control preserves the earlier lifecycle guard's refusal; it does not force
the marker-mismatch branch. It also does not cover direct generation-None
pending-start close physically waiting for a late producer. Preserve that
accepted immediate branch and opening invalidation rather than changing them
to fit a test's stronger assumption. Read the deferred release terminal path
when asserting attached close results; the immediate branch's Applied variant
cannot stand in for Released.

Required additional controls remain open: stale owner/attempt/token/lease
rejection, wider failure/timeout cases, Busy publication retention, genuine
retirement and direct pending-start cleanup under the immediate-close contract.
Preserve original observers and cleanup receipts; do not substitute a direct map
replacement for an actual producer or exact stop.
Focused source-bound passes require separate combined
regression and strict receipts before claiming those gates.

The combined Backend source subsequently passed all693 library tests, including
all four named controls, with0failed/ignored/filtered, and all-target strict
Clippy with `-D warnings`. Both completed gates bind148 unchanged Backend/API/
Cargo inputs. This is Backend regression coverage; the wider matrix above and
the UI facade/owning/desktop gates remain separate. The first full attempt was
interrupted by a60s tool timeout and has UNKNOWN outcome; the completed full2
used a180s tool timeout without changing test deadlines or filters.

## 7. Wrong vs Correct

Wrong: Save `open_epochs[id]` as a lifetime identity and refuse after it changes
during a successful startup. Comparing two `Arc<()>` values is also wrong:
distinct unit values compare equal.

Correct: Capture the actual resource's private marker, compare with
`Arc::ptr_eq`, and separately validate opening eligibility, lifecycle, the
captured attempt/token and exact attached lease. Keep normal opening counters
unchanged.

Sources: [resource marker](../../../crates/sessions/src/resource.rs),
[normal constructor](../../../crates/sessions/src/resource/state.rs),
[canonical retain/remove](../../../crates/service/src/session.rs),
[opening transitions](../../../crates/service/src/opening.rs),
[pending runtime intent](../../../crates/service/src/runtime_intent.rs),
and [public controls](../../../crates/service/src/tests/runtime_intent.rs).
