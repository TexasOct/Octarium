# minipi-backend

[Core index](../../docs/code-index/core/README.md)

Headless local service implementation: typed Backend composition, retained
session/runtime state, contained filesystem operations, durable state,
workspace policy, startup dependencies and PTYs. Read the relevant branch below;
private implementation paths are navigation targets, not cross-crate APIs.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `minipi-backend`, headless dependencies and `test-support` feature |
| [src/lib.rs](src/lib.rs) | Public app/backend/files/git/persistence/sessions/settings/terminal/workspaces facades |
| [backend facade](src/backend.rs) | LocalBackend handle and mutable worker composition behind `minipi_api::Backend` |

## Construction and host ownership

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [app facade](src/app.rs), [config](src/app/config.rs), [services](src/app/services.rs) | Startup configuration, store/service construction and captured runtime policy | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| [backend_host](src/app/backend_host.rs) | Stable local identity, split-store activation, host worker and shutdown | [Client persistence](../../docs/spec/workspace/client-preference-persistence-contract.md), [host binding](../../docs/spec/workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass) |
| [binding](src/app/backend_host/binding.rs), [runtime_dependencies](src/app/backend_host/runtime_dependencies.rs) | Staged host replacement/recovery and lazy injected adapter/offline reader | [Host binding](../../docs/spec/workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| [owner](src/app/backend_host/owner.rs), [execution](src/app/backend_host/execution.rs) | Application-owned workspace slots and shared execution admission | [Workspace policy/status](../../docs/spec/workspace/workspace-switch-contract.md) |
| [execution_reservations](src/app/execution_reservations.rs) | Separate reservation seam; its source explicitly records that RuntimeService start/send paths are not wired to it | [Ownership boundaries](../../docs/spec/architecture/directory-structure.md) |

`LocalBackendOwner::project_settings_reader` exposes the captured session-free SDK
reader restricted to registered project roots. Call it off the foreground thread;
it does not acquire a workspace slot, construct a runtime, or register a session.
The UI/desktop caller owns asynchronous request/page identity and publication.
`project_agent_settings_reader` is side-effect-free; `project_agent_selection`
is a separate explicit durable mutation. Workspace-scoped `Query::ProjectAgentSettings`
runs through retained background opening producers, never on the event pump.

## Typed Backend

The [backend worker](src/backend.rs) owns mutable service
state and request pumping; the [API](../api/README.md) owns public operation vocabulary.
These children are private to that implementation.

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [session](src/backend/session.rs) | Session command/query dispatch into real composed services | [Pi boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [opening](src/backend/opening.rs), [history_preview](src/backend/history_preview.rs) | Dormant history/catalog workers and captured-source previews without canonical session registration | [Saved opening/history](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [prompt](src/backend/prompt.rs), [runtime_intent](src/backend/runtime_intent.rs) | Original prompt/attachment/rename continuations and retained-owner checks | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [retained owner](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [session_projection](src/backend/session_projection.rs) | Correlated attached settings/history reads | [Settings](../../docs/spec/sessions/session-settings-contract.md) |
| [queue_control](src/backend/queue_control.rs), [queue_reconciliation](src/backend/queue_reconciliation.rs) | Queue phase observers, original outcomes and recovery ledger | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [extension](src/backend/extension.rs), [editor_text](src/backend/editor_text.rs) | Dialog incarnation authority and accepted editor-intent observation | [Extension reply/observation](../../docs/spec/sessions/extension-reply-contract.md) |
| [permissions](src/backend/permissions.rs) | Original permission decision completion, retained owner/lease/deadline, bounded unsent mutex-contention waits and no-replay settlement custody | [Session decisions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [inspection](src/backend/inspection.rs), [child_history](src/backend/child_history.rs), [watch](src/backend/child_history/watch.rs) | Hidden subagent inspection, read-only child history and native change invalidation. Withdrawn captures are retained under identity de-duplication, 8-per-parent/256-global count limits and a 64 MiB estimated-byte budget that evicts oldest-first | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [preparation_admission](src/backend/preparation_admission.rs), [release](src/backend/release.rs) | Bounded preparation admission, exact captured authority and retained release progress | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [retirement](src/backend/retirement.rs), [idle](src/backend/idle.rs) | Admission fencing, terminal handoff and injected idle-retirement seam | [Current continuation/lifetime scope](../../docs/spec/sessions/legacy-session-continuation-contract.md) |
| [native_commands](src/backend/native_commands.rs) | Agent compaction intent on the exact lease, with original completion and deadline custody; native encoding stays in the adapter | [Manual compaction](../../docs/spec/architecture/pi-rpc-gui-contract.md#manual-compaction) |

## Retained session state and runtime

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [sessions facade](src/sessions.rs), [resource](src/sessions/resource.rs) | Retained conversation, presentation, generation and close state owned by the headless Backend worker | [UI/resource boundary](../../docs/spec/ui/ui-module-guidelines.md), [retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [resource routing](src/sessions/resource/routing.rs), [state](src/sessions/resource/state.rs), [settings](src/sessions/resource/settings.rs) | Generation admission, state transitions and separate local/recorded/confirmed selection | [Settings](../../docs/spec/sessions/session-settings-contract.md) |
| [resource observation](src/sessions/resource/observation.rs), [provenance](src/sessions/resource/provenance.rs), [workspace](src/sessions/resource/workspace.rs) | Typed presentation adoption, transcript invalidation and retained switch/close transitions | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite), [workspace switching](../../docs/spec/workspace/workspace-switch-contract.md) |
| [runtime host](src/sessions/runtime/host.rs) | Per-session accepted receipts, unsent prompts and reservations | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [service](src/sessions/service.rs), [adapter](src/sessions/service/adapter.rs), [neutral vocabulary](src/runtime.rs) | Headless scheduling, exact-generation stops, enqueue wake/nonwaiting drain and injectable `AgentRuntimeHost`; `RuntimeAdapter` is its compatibility name | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md), [release](../../docs/spec/workspace/workspace-switch-contract.md) |

The native session startup budget is 60 seconds from admission, including worker
scheduling, filesystem/SDK discovery and the adapter handshake. Adapter-specific
handshake deadlines still apply within that outer budget. Expiry retires the
original attempt; a late generation cannot attach and must be stopped. The
separate 10-second stop budget is unchanged.

## Files, persistence and workspaces

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [files facade](src/files.rs), [service](src/files/service.rs), [api](src/files/api.rs) | Containment, canonical identity, staged writes and API result generations | [Filesystem boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [image snapshots](src/files/service/image.rs) | Verified bounded raster byte reads and format routing; no image decoding or GPUI dependency | [File authority](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [structure watch](src/files/watch.rs) | Native structural invalidations, bounded mailbox/debounce/retry and asynchronous native cleanup; notifications never grant read authority | [Filesystem boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [file resource](src/files/resource.rs), [tree](src/files/tree.rs), [editor I/O](src/files/editor/io.rs) | Retained text/readonly image policy, lazy tree state and background I/O tokens | [Workspace close](../../docs/spec/workspace/workspace-switch-contract.md), [syntax preferences](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [persistence facade](src/persistence.rs), [schema](src/persistence/schema.rs), [store](src/persistence/store.rs), [validation](src/persistence/validation.rs) | Legacy v3 metadata values, atomic store and validation retained alongside split storage | [Persistence boundary](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [activation](src/persistence/activation.rs), [migration](src/persistence/migration.rs), [backend_state](src/persistence/backend_state.rs), [client_state](src/persistence/client_state.rs) | Validated split generations and publication; registry/client ownership separation | [Activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [client_store](src/persistence/client_store.rs), [coordinator](src/persistence/coordinator.rs), [finalization](src/persistence/finalization.rs) | Shared preference/dock writer, background coordination and bounded close flush | [Activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md), [syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [drafts](src/persistence/drafts.rs), [client_drafts](src/persistence/client_drafts.rs) | Legacy draft store and split-generation client draft adapter | [Ownership](../../docs/spec/architecture/directory-structure.md), [composer continuity](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| [workspaces facade](src/workspaces.rs), [api](src/workspaces/api.rs), [registry](src/workspaces/registry.rs), [service](src/workspaces/service.rs) | Durable registry mutations, canonical project roots, tab deduplication and registered-target lookup | [Workspace switching](../../docs/spec/workspace/workspace-switch-contract.md) |
| [dock](src/workspaces/dock.rs), [restore](src/workspaces/restore.rs), [mount](src/workspaces/mount.rs), [switch](src/workspaces/switch.rs) | Neutral saved layout validation, prepared mount descriptors and retained switch phase | [Dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [settings](../../apps/minipi-desktop/src/locale.rs) | Moved out: preference/OS locale resolution policy lives in the desktop, its only consumer | [Locale boundary](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [terminal](src/terminal.rs), [managed](src/terminal/managed.rs), [environment](src/terminal/environment.rs), [wait](src/terminal/wait.rs) | Retained PTY process/I/O ownership, managed adapter/observer cleanup custody, coalesced readiness wake and login environment | [Terminal tabs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| [terminal_agents](src/backend/terminal_agents.rs) | Bounded observation ingress and single-writer terminal-agent state/name projection; names do not change activity, and the PTY remains the physical owner | [Terminal agent plan](../../docs/plans/11-02-terminal-agent-adaptation/README.md) |

Unix PTY I/O waits for input wake or PTY readiness rather than a fixed 8 ms
poll. Enqueue precedes wake; bounded command/read turns, FIFO partial writes and
input backpressure remain in the same physical worker. VTE synchronized-update
deadlines also run without subsequent output and during continuous output;
EOF flushes a final buffered frame. Child-status checks, close escalation and
reaping remain independent obligations. Closing wakes even a saturated input
queue; persistent poll failure retires that wait path, and shutdown lock
contention is included in the caller's deadline. See the
[real-PTY latency/lifecycle controls](src/terminal/tests/latency.rs) and
[scroll latency evidence](../../docs/plans/11-02-terminal-agent-adaptation/scroll-latency.md).

`StructureWatch` is an owned, active-tree-only service. Its worker uses the
existing `notify = 7.0.0`; `take_changes` only drains memory. FSEvents and Windows
subscribe recursively at the canonical pinned project root without a user-space
full-tree walk; inotify/kqueue register only root and UI-requested expanded
directories without walking descendants. Contained aliases deduplicate by canonical
target; escaping targets are rejected. Scope replacement is memory-only; new
registrations publish a reconciliation barrier. Registration and recovery are
background I/O. A coalesced publication wake replaces consumer polling timers.
Events coalesce in a fixed 80 ms window; >256 dirty paths collapse to one rescan
signal. Renames/removals reconcile cached UI branches, not the entire project.
Three retry delays are bounded; unsupported/failed monitoring never becomes a
filesystem polling loop. Drop revokes callback authority immediately and wakes
the worker to dispose native subscriptions asynchronously. On slow filesystems,
an already-running listing/syscall may finish after Drop; no closed mailbox or
new tree can adopt it. Full behavior/lifecycle limits are documented by the
[Files owner](../ui-files/README.md#active-project-structure-monitoring).

## Git controller

[GitController](src/git.rs) is a blocking, headless local service over installed
Git, using neutral [API values](../api/src/git.rs). See the
[controller contract and usage](docs/git-controller.md) for scope, worker ownership,
capabilities, safe mutations and error handling. It is not yet wired into
`Backend::command/query`, snapshot subscriptions or a UI refresh scheduler.

| Source | Responsibility |
| --- | --- |
| [git facade](src/git.rs) | Canonical workspace/repository binding, observation incarnation/revision and Busy admission |
| [process](src/git/process.rs) | Argument-array subprocesses, deadline/cancel/output bounds and Unix process-group cleanup |
| [parse](src/git/parse.rs) | Porcelain v2/NUL status, worktree and config parsing; byte-preserving paths |
| [mutation](src/git/mutation.rs) | Explicit file stage/unstage, branch create/switch, safe linked-worktree CRUD and locks |
| [public tests](tests/git_controller.rs), [parser tests](src/git/tests.rs) | Isolated real repositories, containment, unusual paths, conflicts, process controls and no-fetch reads |

## Tests and scoped checks

| Entry | Coverage route |
| --- | --- |
| [backend tests root](src/backend/tests.rs) | Composed typed API behaviors; mounted children group opening, initialization, projection, requests, queues and inspection |
| [prompt ownership](src/backend/tests/prompt_ownership.rs), [runtime intent](src/backend/tests/runtime_intent.rs) | Original request and retained-owner lifecycle controls |
| [inspection tests](src/backend/tests/inspection.rs), [observation recovery](src/backend/tests/inspection/observation_refresh.rs), [watch tests](src/backend/child_history/watch/tests.rs), [retention tests](src/backend/child_history/tests.rs) | Composed observation routes, backend-owned recovery completion/deadlines/retirement, watcher invalidation/failure controls and retained-capture eviction |
| [permission tests](src/backend/permissions/tests.rs) | Exact original outcomes, mutex contention without duplicate delivery, unsent owner/request/deadline revalidation, no-replay custody and final idle-settlement admission |
| [runtime service tests](src/sessions/service/tests.rs), [capability admission](src/sessions/service/tests/capabilities.rs), [resource tests](src/sessions/resource/tests.rs) | Scheduling/adapter controls, optional-feature refusal before effects and pure retained-state trees |
| [host tests](src/app/backend_host/tests.rs), [binding](src/app/backend_host/binding/tests.rs), [owner](src/app/backend_host/owner/tests.rs), [services](src/app/services/tests.rs) | Actual construction, replacement, ownership and captured dependency policy |
| [file service tests](src/files/service/tests.rs), [resource tests](src/files/resource/tests.rs), [file API tests](src/files/api/tests.rs), [watch tests](src/files/watch/tests.rs) | Filesystem safety, retained policy, typed adaptation, real create/delete/rename/deep events, bounded errors and worker retirement |
| [persistence tests](src/persistence/tests.rs), [client writer](src/persistence/client_store/tests.rs), [coordinator](src/persistence/coordinator/tests.rs) | Split migration, durable writes, validation and shared coordination |
| [dock tests](src/workspaces/dock/tests.rs), [registry API tests](src/workspaces/api/tests.rs), [terminal tests](src/terminal/tests.rs) | Restoration, durable registry operations and headless PTY lifecycle |

Commands below scope the [root README](../../README.md) gates to this package:

```sh
cargo check -p minipi-backend --all-targets --locked --offline
cargo clippy -p minipi-backend --all-targets --all-features --locked --offline -- -D warnings
cargo test -p minipi-backend --all-targets --locked --offline -- --test-threads=1
```

For Git, use
`cargo test -p minipi-backend --test git_controller --locked --offline -- --test-threads=1`
and `cargo test -p minipi-backend --lib git::tests --locked --offline -- --test-threads=1`.

For the typed worker branch, use
`cargo test -p minipi-backend --lib backend::tests --locked --offline -- --test-threads=1`.
Choose the owning module filter for narrower work; follow the root README for
formatting and combined gates. Offline commands require the locked cache.

## Status and neighboring owners

The [API](../api/README.md), [domain](../domain/README.md) and [Pi](../pi/README.md) pages cover the adjacent
headless seams; [test support](../test-support/README.md) composes controlled services.
The [typed worker](src/backend.rs) owns the retained
headless resources. [Sessions](../ui-sessions/README.md) keeps a
[separate GPUI client resource](../ui-sessions/src/resource.rs)
and uses Backend commands/snapshots; its
[Backend dependency](../ui-sessions/Cargo.toml) and
[direct resource fixture](../ui-sessions/src/resource/fixture.rs)
are test-only. Source presence alone does not establish production/native acceptance.

[Legacy continuation](../../docs/spec/sessions/legacy-session-continuation-contract.md)
is historical for typed prompt/restore/expiry behavior. Use its linked successors
for current authority. Implemented ordinary selection retention is recorded in
[current B3 status](../../docs/plans/current-status.md#后端当前完成到哪里), with
[application residents](../ui-app/src/app/navigation.rs) and
[desktop retained selection](../../apps/minipi-desktop/src/app/startup/navigation.rs)
as source routes. The [workspace-switch contract](../../docs/spec/workspace/workspace-switch-contract.md)
records the older proposal and stop-before-mount/rebind evidence; its pending-policy
wording predates the implemented selection route. Exact-release/host-binding and
runtime-composition receipts retain their original source and integration limits.

## Safe instrumentation (candidate)

`RuntimeDependencies::with_logger` injects an optional clone; no Domain/API logging
dependency is added. Owner inventories: `src/instrumentation.rs`,
`files/instrumentation.rs`, `persistence/instrumentation.rs`, and
`terminal/instrumentation.rs`. Original request call sites inspect the winning
completion boolean before terminal evidence; retained polls are not terminal.
Producer observations survive service/worker/resource/correlation rejections;
direct local synthetic application keeps its original distinct admission rules.
`instrumentation/tests.rs`, `backend/tests/logging.rs`, physical-save and writer
retirement tests cover privacy, quiet INFO, actual EOF/stdout routes, stale/cancel,
late results and bounded capture. Catalog detail gaps are explicit in the
[coverage matrix](../../.archive/unified-client-logging/instrumentation.md#12-current-r7-branch-reconciliation--review-pending).

Milestone-B instrumentation keeps original completion timing and a shared once-attempt
marker together, marks known preexecution/preflight no-effect outcomes, and preserves
superseded operation/result/phase/duration. Typed nested queue receipt errors are not
misclassified as confirmed total success; outer business results remain unchanged.
Real deferred attachment/compaction/inspection/opening/release controls assert terminal
identity/fields; query/refresh paths remain quiet. `TerminalStartFailure` preserves
original Display while carrying known account/environment/setup/process-identity/worker
metadata. Private cfg(test) PTY faults are checked at actual worker I/O calls and
cleanup; real PTYs exercise read/write/wait/resize failure, original context, once-only
cleanup/panic/deadline and late physical join. These controls do not establish native
UI/provider behavior or acceptance of the broader logging catalog.

Live-session sends now use `minipi_agent_protocol::SessionIntent`; runtime intake carries
normalized domain events and typed correlated results. Pi owns their wire codecs.
Saved opening, discovery, captured history previews and retained selection now use
`minipi_agent_protocol::AgentCatalog` and semantic settings values. Discovery stages
full native provenance with stable local IDs in OpeningState, without durable
membership writes or confirmed routing-cache mutation. Retaining a discovered
session atomically claims only that exact candidate; the 512 membership cap does
not limit enumeration. Confirmed native bindings reopen without discovery. See
[discovery/retention regressions](src/agents/tests/discovery_retention.rs). `RuntimeDependencies::from_catalog`
injects the same catalog into host storage policy, worker reads and project defaults;
Pi composition owns the concrete implementation. Active child commands use the
optional `SubagentObserver` port and typed discovered capabilities; passive facts
remain session events. Child locators are adapter-normalized facts; complete
captured bytes decode through `AgentCatalog::read_child_history`, with containment,
commit-boundary checks, exact reader/lease admission, retention and watches still
owned here. Retained-history reconstruction remains a transitional catalog seam;
source admission is now catalog-interpreted, with generic execution claims retained.

Runtime hosts implement only canonical `start(AgentLaunchRequest)` and
`send(SessionIntent) -> Receipt`. Boxed composition forwards both unchanged;
ReservedRuntime validates its captured catalog admission policy and shared
file/root/inode or opaque conflict authority, then forwards the original request.
Queue-response reservation/drain/release use only the optional
`AgentRuntimeHost::queue_custody` port. Boxed composition preserves absence;
ReservedRuntime guards new reservations with the exact execution claim while
forwarding old-generation drain/release after claim loss. Missing custody never
authorizes a destructive send or settles an unknown flight. Service producer and
extracted-batch accounting still precedes physical drain adoption; original
semantic outcomes and deadlines remain independently owned.

## Session-discovered input controls

The existing settings owner adopts optional neutral session facts: dynamic
model/reasoning availability, advertised primary metadata and additional options,
configuration revision and input policy. Exact lease/revision and membership are
revalidated before mutation; cached discovery cannot resolve an uncertain setter.
Explicit connection and first-send bootstrap reuse runtime-intent and original
prompt ownership, never render-time process creation. Internal runtime-mutex
contention retains only known-unsent selection/levels/history reads under their
original lease, selection context and absolute deadline. Bootstrap receipts are
stamped only on actual acceptance. Adapter refusals are not retried; accepted
reads, setters and prompts are not replayed by this mechanism.

Catalogs can declare `requires_runtime_history` when native loading activates a
conversation. Opening then skips offline hydration without creating a read error;
explicit reserved runtime admission owns load and correlated bootstrap. An empty
unattached resource returns NotRunning, while already-retained history remains
queryable after release. Adapters decode their own retained metadata. Exact
`HistoryEntryUpdated` observations use existing owner/generation fences and replace
message evidence without append/cursor/leaf advancement. Bounded pending versions
survive stale bootstrap reads, including final facts delivered before exit. See the
[saved-opening contract](../../docs/spec/sessions/saved-opening-history-contract.md)
and [historical ACP controls](../acp/tests/backend_registration/history.rs).

`SessionResource` owns the normalized live command inventory. Query, event and
bootstrap replacements share revision/size validation; stale queries cannot
restore retired definitions. Explicit application/Agent targets retain their
lease/inventory provenance through queued input and recovery and are revalidated
before effect. Optional hints remain display-only metadata.

Host-managed queues use response custody, transaction dispatch holds and a
synchronously revocable generation/settings gate. Exact dispatch receipts consume
one original occurrence. Item replay preserves canonical IDs while changing
transport receipts. Paused-head Resume uses the original clear/replay/Ack owner,
deadline and Stop takeover, never retries accepted-unknown work. Ordinary Prompt
retains its strict history fence; queued input has a separate destructive-source
fence so normal appends do not supersede it. See the
[queue contract](../../docs/spec/sessions/queue-control-contract.md) and
[ACP integration controls](../acp/tests/backend_registration/queue.rs).

## Agent dependency boundary

Production depends on [minipi-agent-protocol](../agent-protocol/README.md); Pi is an explicit dev
fixture dependency only. Desktop supplies `RuntimeDependencies::from_registry`
with Pi/Codex registrations and an explicit legacy key; single-registration
composition remains supported. [AgentDirectory](src/agents.rs) owns access,
project defaults, immutable session bindings, model conversion and dispatch. `AppServices`, direct Host constructors
and `RuntimeService::with_catalog_runtime` require captured dependencies; none
selects Pi or probes Node. Private unit fixtures compose Pi deliberately; test
and integration dependencies on a concrete adapter are allowed and are not a
production coupling to remove.

The dependency graph is `Backend -> minipi-agent-protocol <- concrete adapter`. Desktop
injects registrations; Backend selects the session owner. `minipi-agent-protocol` never selects or depends on
Pi (or another concrete implementation). Backend owns policy, adapters own native
commands, decoding, process model and storage layout.

`RuntimeService::validate_intent` checks declared optional capabilities before
transport, including ordinary sends, manual compaction, destructive queue phases,
queue replay and deferred prompt flush. Product rename/setter/queued-prompt paths
also preflight before startup or payload mutation. Typed `Unsupported` remains
Unsupported through the API, not an invented startup failure. Dedicated extension
replies check `ExtensionUi` after lifecycle/generation and before expiry/transport;
refusal creates no ordinary receipt and does not consume a pending dialog.

Registered agents without `ThinkingLevels` skip reasoning reads and satisfy the
optional levels synchronization obligation without inventing `off`. Model
confirmation remains required when ModelSwitch or ThinkingLevels is declared;
a fixed/model-less minimal agent may omit both. Dormant model choice only needs
an available catalog model, not the capability to switch a running session.
Legacy direct hosts with no profile retain adapter-owned command refusal and
mandatory model/thinking bootstrap; missing profile is not advertised support.

Prompt delivery trims outer text whitespace as product policy at every transport
entrance; original drafts/recovery payloads retain their bytes. Accepted-payload
matching reads only normalized User/Text/Image blocks, never native `raw` JSON;
incomplete or unknown blocks do not prove consumption. The established equal
payload order (prompt, steer, follow-up) remains unchanged.

Native source interpretation belongs to the captured catalog. Production shared
reservations accept catalog-owned opaque conflict keys, retain exact claims and
lifecycle authority, and keep canonical file/inode exclusion for file policies.
The separate legacy reservation helper is file-only and delegates candidate
selection/prefix interpretation to the catalog. Unsupported SavedFile locators
are refused before opening/start; explicit Pathless remains fresh.

Only normalized `AgentEnvelope` and local `SessionEvent` enter resource routing;
public Pi compatibility entrances have been removed. Retry instrumentation consumes
`RetryInfo`, never native `attempt`/`maxAttempts`/`delayMs` keys. Unknown event
origins are forwarded as supplied metadata, not recovered from raw JSON. Title,
context occupancy, streaming slot and history-reconciliation facts are owned by
the source adapter before Domain projection; raw is retained inspection evidence. Typed selection projects
name/file as well as model/thinking; supplemental metadata still independently
fences foreign identity on malformed responses. A confirmed absent name clears
the title, while absent file retains the known file.

The [non-Pi Owner flow](src/app/backend_host/owner/tests/neutral.rs) exercises real
registration, scoped reservations, saved opening, prompt, stop/release, shared
opaque conflict/retry and Pathless behavior. [Typed summary projection](src/backend/tests/projection_history/neutral_runtime.rs)
checks stale context/generation fences; [dependency architecture](../agent-protocol/tests/architecture.rs)
checks production dependency graphs. These are scoped tests, not whole-workspace
or native/provider acceptance.
