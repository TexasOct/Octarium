# Backend capability source review

Reviewed 2026-10-08 against `main` commit
`8c659c50b852fc8458f0c9f180022a932c3ae30b`. This is planning evidence, not a
headless implementation or a new passing test result.

## Current owners

| Surface | Current source | Required handoff |
| --- | --- | --- |
| Runtime transport abstraction | `crates/minipi-ui/src/ui/sessions/controller/backend.rs:15` | Move internal runtime adapter seam into backend; expose service operations rather than Pi methods to UI |
| Start scheduling/reservations | `crates/minipi-ui/src/ui/sessions/controller/runtime.rs:286` | Backend-owned lifecycle coordination |
| Poll/burst drain scheduling | `crates/minipi-ui/src/ui/sessions/controller/runtime.rs:494` and `:541` | Backend-owned poll worker and event publication |
| Idle release predicate | `crates/minipi-ui/src/ui/sessions/controller/runtime.rs:16` | Preserve local policy in backend |
| Stop/generation acknowledgement | `crates/minipi-ui/src/ui/sessions/controller/lifecycle.rs:305` | Backend-owned exact receipts; UI observes them |
| Receipt/reservation state | `crates/minipi-backend/src/sessions/runtime/host.rs` | Reuse headless host; do not duplicate its pending bookkeeping |
| Retained session resource | `crates/minipi-backend/src/sessions/resource.rs:388` | Separate authoritative conversation/settings/lifetime from client presentation and unsubmitted state |
| Process slots/queues/drain | `crates/minipi-pi/src/process/supervisor.rs:302` | Keep Pi low-level owner underneath LocalBackend |
| Runtime instantiation | `crates/minipi-ui/src/ui/shell/persistence.rs:168`, `ui/workspace/switch.rs:171` | Desktop owns the service; mounting a view selects/subscribes to resources |
| Native close coordination | `crates/minipi-ui/src/ui/shell/close.rs:180`, `:254`, `:458` | Retain staged UI decisions and bounded finalization through service receipts |
| Workspace release | `crates/minipi-ui/src/ui/workspace/switch.rs:353`, `:492`, `:669` | Preserve preparation, revision/generation validation and partial-teardown errors |

The current `SessionRuntime` is UI-private and takes `&mut self` for all methods
except status. The UI therefore keeps it behind a mutex. Its `WorkerSpawner`
already has threaded production and queued deterministic-test implementations;
this is a useful extraction seam, not a reason to introduce an async runtime.

`SessionResource` is GPUI-free but currently combines conversation/settings,
runtime and close state with `PresentationState`. Moving a scheduler alone would
leave authority coupled to an entity; B2 must establish a backend authority and
a separate retained client projection.

## Persisted data

`crates/minipi-backend/src/persistence/schema.rs:13` defines `UiStateV3` with
appearance, theme, locale, selected workspace, project/workspace maps and order,
and snapshots. Drafts are separately persisted by `persistence/drafts.rs` under
`drafts-v1`. `persistence/validation.rs:507` accepts v3 GUI input and retires older
versions. `persistence/store.rs:186` and `:372` quarantine invalid input and disable
writes if preservation fails; `:214` restores the selected workspace transaction.

There is no existing reversible split. Preserve the original document/drafts,
validate both new owners and publish activation only after both are durable.
Do not treat client ordering, dock state or unsubmitted drafts as server records.
Do not change Pi JSONL ownership or unavailable-workspace selection behavior.

## Dependency and interface inventory

The root has six members. Backend is GPUI-free; UI still depends on backend and
Pi directly. Runtime coordination uses standard-library channels/threads and
GPUI background tasks; no Tokio dependency is declared. New member registration
changes local lock records only; registry GPUI and external resolution remain
the accepted source. The proposed API adds semantic request/receipt/subscription
handles, not a network protocol or exported raw Pi command surface.

## Evidence and entry limits

The preceding delivery has 839 passing workspace tests and independent review.
Its commit gate additionally passed 36 current protocol tests and 30 Node tests.
The archived workspace task explicitly retains unverified AC-W1 native launch
and AC-W6 native interactions. Starting this child requires review of the new
plan and its automated-baseline entry policy; archive status alone is insufficient.

Source navigation returned syntax for current files but a cross-file graph from
the older `e2e2964` commit. This review uses actual source reads and direct tracing;
stale cached references do not establish current dependency ownership.

Context validation warns that `ui-module-guidelines.md` exceeds the configured
32 KiB injection limit. Before editing a UI layer, read that source file in full;
its truncated automatic context is insufficient. This does not require changing
the spec or raising the shared injection limit.
