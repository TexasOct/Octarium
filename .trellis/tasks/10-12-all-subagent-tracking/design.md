# All-subagent observation design

## Decision and scope

Use one typed observation module for every execution path. Extend the execution owner to expose complete run identity and inspection, then load a small MiniPi-owned bridge in the parent Pi runtime. Rust and GPUI consume the normalized result. Keep existing async-v1 support as a compatibility adapter.

This document records the original observation design. The current-workspace selector and child-agent window/steering addition is specified separately in [the source-backed supplement](research/workspace-agent-window-design.md). Its explicit control path is additive; the observe/inspect methods below remain read-only. Current integration evidence is in [the current-checkout receipt](research/integration-current-checkout.md).

The new producer methods and wire names below are proposed contracts. They do not exist in installed `pi-subagents` 0.77.0. Ship the producer change through a reviewed upstream release or a pinned maintained fork. Never patch the user's installed `node_modules` in place.

This design adds to [the original panel design](../10-12-native-subagent-panels/design.md). It does not accept or replace that task's outstanding native acceptance.

## Alternatives

| Interface | Coverage and trade-off |
| --- | --- |
| Extend Rust tool-progress decoding alone | Can recover structured foreground `(runId, index)` when present, but misses non-tool delegation, ownership after interrupted responses and nested/private lifecycle. Useful for legacy evidence; insufficient for full acceptance. |
| Add a companion extension using only current public status/Fleet interfaces | Avoids producer changes and provides async identity. Public Fleet keys are opaque and cannot target a selected foreground child. Its display rows cannot be joined by agent name or parsed into run IDs. |
| Extend the execution owner's public observation contract, with a host bridge | Covers identities at their allocation site and details at their canonical owner. Adds a producer delivery dependency, while concentrating mode-specific behavior outside Rust/UI. Selected approach. |

The producer owns execution facts. The bridge transports them. The domain reducer owns retained observation. The view consumes typed rows. None of these adapters creates a second launcher or control authority.

## Ownership and flow

```mermaid
flowchart LR
    E[Execution owner: foreground, async, workflow, nested and provider runners] --> O[Proposed observe and inspect interface]
    O --> B[MiniPi-owned Pi bridge]
    B --> P[minipi-pi typed wire adapter]
    P --> D[minipi-domain retained observation]
    D --> U[Existing Dock / sidebar / floating surface]
    E --> H[Compact observer index and canonical artifacts]
    H --> R[minipi-pi saved observation reader]
    R --> D
    L[Existing authoritative liveness provider] --> D
```

- Producer: collect all foreground controls/runs, async jobs, workflow host records, structured delegation and retained nested routes. Normalize external-job/remote observations at their owning runner. Persist compact attributable references.
- `minipi-pi`: inject and lease the app-owned bridge, validate wire frames, construct observational commands and read saved artifacts off the UI thread. Reuse the existing argv extension seam in `process/supervisor.rs` and temp-file lifetime in `process/liveness_bridge.rs`.
- `minipi-domain`: neutral run/node identities, capabilities, freshness, reducer, inspection correlation and bounded history. Preserve existing provider-derived liveness semantics.
- `minipi-backend`: expose the retained observations through existing session ownership/query mechanisms. Keep artifact writer coordination out of Dock metadata persistence.
- `minipi-ui`: retained tree/inspector state and placement. `minipi-i18n`: all user-facing labels. No rendering code parses extension JSON or reads artifact files.

## Run identity and topology

An observation key is `(ownerSessionUuid, providerId, runId, nodeId)`. Runtime delivery additionally requires the host's current runtime lease/generation and producer epoch. Filesystem session paths are validated input associations, not public node IDs.

- `runId` is allocated by the execution owner before the first child progress. Foreground rows use the producer's stable numeric `index` until it provides a stronger child identity. Async/workflow children use scoped workflow keys/run IDs. Repeated `step:0` IDs are scoped under their parent.
- Roots record `mode: single | parallel | chain | workflow | delegated`, `execution: foreground | async`, and `detached`. Context (`fresh | fork`) and runner kind are metadata, independent of mode. Counted parallel uses the same sibling identity contract as explicit tasks.
- Nodes distinguish agent execution, grouping, workflow host monitor and external monitor. Preserve `subagent/workflow/step/host-step` compatibility in the legacy adapter. Workflow parent progress is not inferred by dividing visible children.
- Nesting uses explicit parent execution identity, including the parent child index/key. Never infer a parent from a matching agent name or output path. Retain a routing record while descendants remain active after a direct parent settles.
- Detaching a foreground child changes scheduling ownership and `detached`; it does not allocate a second execution. Resume creates a separately owned attempt with explicit predecessor lineage when the producer supplies it. Fresh/fork choice and an LLM retry within the same execution do not independently create new agents.
- Same-name wrappers may fold visually. Counts use execution identities rather than painted rows. Host steps and peer project panes do not increment child-agent counts.

## Proposed producer interface

Advertise `ping.capabilities.runObservation: { version: 1 }`. Add read-only `observe` and `inspect` to the public in-process RPC. Preserve the existing `status`, `data.fleet`, `data.asyncSnapshot` and async inspection command unchanged.

`observe` returns a complete bounded live projection for the current owner plus a cursor into terminal history. `subagents:observer:v1:changed` is a coalesced invalidation hint; consumers still obtain authoritative observations. An empty projection is authoritative only for its declared owner, epoch and coverage. The producer must expose overflow counts and an aggregate active-work fact independent of visible nodes.

Sequence revisions are monotonic within an epoch and never wrap. A cursor from another owner/epoch returns a typed stale-cursor error and requires a fresh snapshot. Snapshot omission/removal records loss of visibility; only an explicit terminal observation changes execution outcome. The current liveness interface remains the retirement authority even when the observer reports aggregate activity.

Proposed semantic shape, subject to producer contract tests:

```typescript
type ObservationSnapshot = {
  version: 1;
  ownerSessionUuid: string;
  epoch: string;
  revision: number;
  coverage: { complete: boolean; modes: string[]; limitations: string[] };
  roots: ObservedRun[];
  omitted: { roots: number; nodes: number; history: number };
  historyCursor?: string;
};

type InspectionTarget = {
  ownerSessionUuid: string;
  epoch: string;
  providerId: string;
  runId: string;
  nodeId: string;
};
```

Each run/node carries stable identity, explicit parent association, lifecycle state, last activity, timestamps and independently advertised detail capabilities. Foreground/async/provider differences stay behind the producer interface. Opaque Fleet keys are never converted into `runId`.

`inspect` takes the exact target, requested field and bounded cursor/limit. It returns target identity, request ID, content revision, task attribution, transcript/output data and explicit absent/truncated/stale/unsupported/error fields. Task attribution follows existing fresh-versus-fork rules. Host monitor detail uses its own capability rather than an agent session lookup. Native controls use only observation methods; no control method is routed through this interface.

Proposed limits: 64 KiB serialized per wire frame, 1,024 visible nodes, depth 16, at most 200 messages per detail page and one active detail request per retained inspector. Preserve omission markers and cursors when a limit is reached. Retained rows must have an explicit finite storage policy; history pages remain available rather than implying the visible window is exhaustive.

## Host bridge and wire compatibility

The app-owned bridge talks to `subagents:rpc:v1:request` and request-specific replies after readiness/capability discovery. It must handle either extension load order, unavailable owners, timeouts and replacement; every listener/timer is disposed with its exact runtime context. Loading the bridge through `--extension` must not modify global/project settings.

Proposed host wire:

- Snapshot widget `minipi-subagents`, prefix `MINIPI_SUBAGENTS_JSON:`, kind `minipi.subagents.snapshot`, version 1.
- Detail widget `minipi-subagents-inspect`, prefix `MINIPI_SUBAGENTS_INSPECT_JSON:`, kind `minipi.subagents.inspect-reply`, version 1; emit then retract.
- Read-only commands `/minipi-subagents-observe` and `/minipi-subagents-inspect`. The latter transports a bounded encoded request generated at the Pi seam. The exact parser/encoding is fixed by contract tests before implementation.

Dedicated widgets are intercepted before generic Stream cards. Buffer detail replies through emit/retract batching. Validate owner, epoch, revision, target and request ID before adopting content. Stale snapshots cannot replace newer ones; unknown fields remain compatible and unsupported versions produce bounded diagnostics.

When the new capability is present, its owner-scoped snapshot is the authoritative feed. Legacy async snapshots are retained for compatibility but do not create duplicate roots. If capability discovery fails, preserve the existing async-v1 tree, mark coverage limited, and use only validated structured tool/custom-message evidence for legacy foreground records. Never label that fallback as A1 full coverage.

## Refresh and lifetime

The producer invalidates on launch, meaningful progress, child lifecycle, detach, settlement and restoration. The bridge coalesces invalidations with a proposed 100 ms debounce, refreshes active observations with a proposed 1 s fallback and bounded timeout, and stops timers on shutdown. These are design targets, not existing package guarantees. Unchanged snapshots do not publish new native revisions merely to tick a duration label.

Observation stays session-owned while panels are hidden. Transcript/output reads occur on selection or explicit refresh; live tree updates do not repeatedly read all child messages. A selected live inspector may offer explicit follow mode with bounded incremental pages, without replacing a user's scrolled history.

Use the current registered liveness provider for runtime retention. Do not sum displayed counts or infer retirement from omitted nodes, quiet file timestamps or a terminal parent with active descendants. Observer timers, cached terminal rows and inspector requests must not keep a settled session alive by themselves. The existing ownership of notification wakes and supervisor channels remains authoritative.

On parent runtime exit, invalidate live request authority and mark retained observations disconnected. Async work can survive; do not mark every child stopped. Foreground termination requires the owner's terminal observation or appropriate canonical evidence. Reconnection adopts a new epoch and reconciles by retained execution identity; it cannot replay a launch.

## Detail admission and content semantics

Extend the existing controller inspection facade. Live queries require an attached usable runtime and current generation; discover the appropriate extension command before sending it. Do not use `submit_prompt`, `deliver_prompt`, or `ensure_runtime_inner`. A command acknowledgement confirms query acceptance only; the correlated reply supplies data.

The inspector binds `(session, runtime lease/generation, epoch, target, requestId)`. Selection change, close, owner removal and runtime replacement invalidate the binding. A bounded reply retained in domain history is not authority to reopen a closed inspector. Missing output while a child runs is an absent-yet state, not failure.

Detail pages have exact source bytes and content revision. Copy copies the displayed/received source. Truncated content must carry a visible incomplete marker and continuation path; it must not claim to be full original output. Selecting a forked child cannot attribute the parent's first user message as that child's task.

## History and reopening

Add a compact producer-owned observer index at `<session-root>/subagent-artifacts/observer/<owner-session-uuid>/`. The proposed `index-v1.json` records identity, topology, last-known outcome, timestamps, coverage and references to producer-owned segments/canonical artifacts. Store paths internally; host detail replies use opaque references and validated cursors.

The producer serializes and atomically writes bounded index/segment updates off the event callback. Keep one writer per owner, an explicit revision, bounded retention and diagnostic failure. Preserve terminal transitions when active rows leave a live snapshot. Existing canonical child session/output files remain the content owner; do not duplicate complete transcripts into GUI metadata.

Retain the launching parent entry/leaf association when the producer has it. Reading a branched parent session must not silently attribute another branch's runs to the current leaf. Records with unavailable branch association keep that provenance limitation rather than being joined by task text.

The Pi saved-observation reader validates the session header association, index owner/version and contained artifact references. Opening the panel for a dormant saved session reads this history without starting Pi. Historical inspection reads retained canonical artifacts with bounded I/O and exact owner checks. Live query and historical-read authority are separate.

An old session without an observer index can seed attributable records from structured parent results/completion details and child metadata. For the referenced session, reconstruct the known workflow and its five completed children. Missing artifacts, absent launch details and incomplete task attribution remain explicit. Widget absence in saved JSONL says nothing about past live delivery.

Persisted running rows are last-known records. Reopening labels them stale/disconnected until authoritative live reconciliation; it neither stops them nor resumes them. GUI Dock persistence still contains only logical panel identity. Corrupt observer history is isolated from the Pi session and other GUI state, and its read error is surfaced.

## Delivery prerequisite and rollback

No maintained local source checkout for the producer was located during this research. Obtain a reviewed producer checkout/release or pinned fork before implementing full coverage. Producer observation tests must prove foreground and mixed nesting rather than substitute the bundled example extension.

Roll out capability-gated decoding and the bridge after the producer contract passes. Removing the bridge or selecting an old producer restores async-v1 behavior. Observer history remains optional and versioned; it must not alter existing Pi session JSONL, settings or Dock snapshots. An incompatible producer is a visible coverage limitation, never a reason to redispatch work.

## Acceptance

Use [the coverage matrix](research/coverage-matrix.md), [the PRD criteria](prd.md#acceptance-criteria) and [the implementation order](implement.md). This design is ready for review; it does not claim producer delivery, all-mode runtime acceptance or desktop visual acceptance.

## Docked conversation selector refinement

The UI workspace coordinator filters active-workspace membership through the
current Dock's exact `WorkspaceTabKey::Session` registration or saved slot.
Reuse this source projection for history hydration. Auxiliary Agent/Subagents
owners remain retained independently and cannot expand the selector's scope.

The retained browser owns the combined selector/placement toolbar. Placement
transfers update its captured toolbar owner and placement while retaining its
scope, SelectState and scrolling. One toolbar supplies `spacing::SM` padding and
gaps; the selector is flexible and minimum-zero, and the action row cannot shrink.
Dock, sidebar and floating hosts mount that same browser. Existing observation,
steering, runtime lifetime and Dock wire contracts are unchanged.
