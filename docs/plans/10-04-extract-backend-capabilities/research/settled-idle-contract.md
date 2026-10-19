# Frozen settled idle

Authority: /Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/runtime-settled-idle-approved-scope.md.
The parent-consumed prerequisite audit has failures[] and productAcceptance:false.
This record defines implementation scope and makes no acceptance claim.

```rust
LocalBackendWorker::note_applied_settlement(
    &mut self, id: &SessionId, generation: u64, settled: bool, now: Instant,
);
LocalBackendWorker::tick_settled_idle(&mut self, now: Instant);
RuntimeService::note_settled(
    &mut self, lease: &RuntimeLease, now: Instant,
) -> Result<(), BackendError>;
RuntimeService::try_release_settled(
    &mut self, lease: &RuntimeLease, now: Instant, grace: Duration,
) -> Result<Option<IdleRelease>, BackendError>;
```

Reuse service host.idle_since/has_active_work/idle_release_generation and the
existing exact-stop owner. Quiet attachment never arms; actual fresh quiet
AgentSettled resets the origin. Repeated ticks/observers do not renew it. Active
events and semantic operations clear it. Stale/foreign/rejected events allocate
nothing; detach/exit/replacement retire old origins. Preparation preserves captured
settlement while freezing scheduling and cannot restore retired tokens.

Backend resource, settings/catalog, conversation, dialog/activity/queued text,
opening/prompt/queue and preparation owners remain authoritative. Service pending
intent/start/retry/retiring, settings receipts/history reads and owned event tails
must be reconciled before reservation. Hold actual active admission through the
check and stop scheduling; contention defers without changing the origin, poison
refuses WorkerFailed, and capacity is checked before marking. Real status/generation
and the existing worker mutex recheck prevent effects on replacements.

Scheduling is Pending authority. Only existing matching timely stop/drain or
permitted committed natural exit can detach. Preserve all original deadlines,
outcomes, completions, resource/history/source/root identities and saved bytes.
Public Host fixtures use captured RuntimeDependencies and isolated metadata stores;
private Backend time controls change only settled observation/maintenance samples.
No original helper migration, periodic expiry or broader acceptance is granted.

## Writer evidence

The final implementation observes settlement after service delivery and resource
application, then runs maintenance after the original run_once and returns its
original processing count. Service eligibility checks real pending intents,
settings/history receipts, start/retry ownership and current batch tails. The
Backend holds admission through the final semantic check and exact-stop scheduling.
The stop operation retains its existing real 750ms deadline and drain authority.

The 17 Backend controls cover the boundary/reset rules, independent origins,
semantic work, actual preparation/cancellation, admission/runtime contention and
poison, 1,024 real stop reservations at capacity, retirement, late activity after
reservation, replacement, timeout and foreign/undrained stop outcomes. The catalog
control holds the genuine offline catalog job before first prompt delivery, then
completes the original public request once. Starting is the public attachment
projection; the separate service-owner quiet control supplies no settlement or
timestamp. Both new Host controls use accepted RuntimeDependencies construction
with isolated stores and real worker-owned requests.

Full Backend455/API20 = 475 distinct writer cases passed on the final Rust inputs.
Strict three-package lib+tests Clippy and six-path read-only rustfmt passed.
The external runtime-settled-idle/writer directory retains the original capture,
genuine Host red, intermediate failed runs, command receipts and final verification.
These writer results do not establish an independent PASS or close periodic expiry,
detached physical-worker joining, typed owning UI, native/provider/remote or the
broader task gates.

## SI-1 and SI-2 repair evidence

The parent consumed both predecessor REWORK representations. SI-1 now reads the
actual issued get_entries receipt through the approved cfg(test) borrowed accessor
and compares every field across the unchanged real settings timeout. Public
request/query identities, resource address, exact lease and nonempty history
remain retained during due maintenance. The original held reply is correlated
once; its raw history marker and leaf advance through the normal projection.
Quiet completion cannot restore an origin. A fresh actual settlement restores
normal five-second scheduling and original stop/drain behavior.

The separate NotRunning and Stopping controls reach the real adapter status seam
under its runtime mutex, preserve authority/history without marking or dispatch,
then schedule at the same due instant when eligible status returns. They inject
neither lifecycle flags nor a second settlement. Default fixture behavior and
all 17 predecessor Backend and two Host controls remain unchanged.

The fresh writer ran Backend458/API20 = 478 distinct cases, strict three-package
lib+tests Clippy and six-path read-only rustfmt. Focused3 is a subset. The real
30-second wait is part of this executed coverage, without deadline shortening.
Exact body/prefix/mode/index and canonical delivery checks remain part of the
writer packet. A fresh independent review and parent consumption are still
required before acceptance documentation; broader task gates remain open.
