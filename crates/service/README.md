# octarium-service

[Core index](../../docs/code-index/core/README.md)

The local service state machine behind `octarium_api::Backend`: request dispatch,
the owned queue, opening and release lifecycles, permission and inspection
custody, and the capability advertisement the desktop host and daemon publish.
Nothing here knows about GPUI, the desktop, PTYs, Git or the composition in
`octarium-backend`.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-service`; API, agent-protocol, domain, logging, sessions, store and telemetry dependencies, plus `test-support` |
| [src/lib.rs](src/lib.rs) | Crate facade: shared aliases, capacities, public re-exports and module mounts |
| [src/backend.rs](src/backend.rs) | Backend composition root: config, handle, worker, dispatch, snapshot and narrowed state |
| [src/backend/state.rs](src/backend/state.rs) | `BackendState` split into services, sessions, lifecycle, queue, history, interaction, outcomes and terminal sub-states |
| [capabilities](src/capabilities.rs) | Capabilities and local lifetime policy one local service advertises |
| [runtime](src/backend/runtime.rs) | Agent-neutral live-session names the state machine reads at `crate::runtime` |
| [test_support](src/test_support.rs) | Fake runtime adaptation, event injection and store fixtures for this crate's tests |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [session](src/backend/session.rs) | Session command/query routing and shared validation facade; [session/admission](src/backend/session/admission.rs) retains, creates and opens sessions, [session/settings_commands](src/backend/session/settings_commands.rs) applies settings, [session/close](src/backend/session/close.rs) and [session/workspace_release](src/backend/session/workspace_release.rs) stage close/release, [session/queries](src/backend/session/queries.rs) reads discovery, history and settings; [session/reading](src/backend/session/reading.rs) caches the durable read index and projects or persists service read positions without per-publish IO | [Pi boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [lifecycle/opening](src/backend/lifecycle/opening.rs) with [opening/start](src/backend/lifecycle/opening/start.rs), [opening/wait](src/backend/lifecycle/opening/wait.rs), [opening/complete](src/backend/lifecycle/opening/complete.rs) and [opening/history](src/backend/lifecycle/opening/history.rs), plus [history/preview](src/backend/history/preview.rs) | Retained opening state and producer accounting stay in the facade; start intake/registration, wait guards/workspace, completion fencing and history reads/retries are phase modules, and preview workers keep captured-source custody without canonical session registration | [Saved opening/history](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [session/prompt](src/backend/session/prompt.rs), [session/prompt/runtime_intent](src/backend/session/prompt/runtime_intent.rs) | Original prompt/attachment/rename/command-discovery continuations and retained-owner checks | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [retained owner](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [provisioning](src/backend/provisioning.rs), [fresh startup](src/backend/provisioning/startup.rs) | Consuming reserved intake, exact native-response custody and fresh Pathless retained-owner startup | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [dispatch custody](../../docs/spec/workspace/client-preference-persistence-contract.md#durable-dispatch-slot-marker) |
| [session/projection](src/backend/session/projection.rs), [session/settings](src/backend/session/settings.rs) | Correlated attached settings/history reads and settings-control projection | [Settings](../../docs/spec/sessions/session-settings-contract.md) |
| [history/source](src/backend/history/source.rs) | Metadata-only lease/owner/source fence shared by initial, deferred-retry and correlated-completion history admission, with exact per-request scope cleanup | [Settings](../../docs/spec/sessions/session-settings-contract.md) |
| [preview](src/backend/preview.rs) | One metadata-only blocked-FIFO pressure record and its finite admission WARN/resume INFO inventory; no event, body or suffix copy | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [queue/control](src/backend/queue/control.rs), [queue/reconciliation](src/backend/queue/reconciliation.rs), [queue/recovery](src/backend/queue/recovery.rs) | Queue phase observers, original outcomes, stable recovery transfers and independently revocable claim/ACK custody | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [queue/completion](src/backend/queue/completion.rs) | Timing custody for original command completions, never API constructors | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [session/interaction/extension](src/backend/session/interaction/extension.rs), [session/interaction/editor_text](src/backend/session/interaction/editor_text.rs) | Dialog incarnation authority and accepted editor-intent observation | [Extension reply/observation](../../docs/spec/sessions/extension-reply-contract.md) |
| [session/permissions](src/backend/session/permissions.rs) | Original permission completion, admission-time responding epoch and per-grant withdrawal custody, retained owner/lease/deadline, bounded unsent mutex-contention waits and no-replay settlement custody | [Session decisions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [subagents/inspection](src/backend/subagents/inspection.rs), [subagents/child_history](src/backend/subagents/child_history.rs), [child history watch](src/backend/subagents/child_history/watch.rs) | Hidden subagent inspection, read-only child history and native change invalidation. Withdrawn captures are retained under identity de-duplication, 8-per-parent/256-global count limits and a 64 MiB estimated-byte budget that evicts oldest-first | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [lifecycle/preparation](src/backend/lifecycle/preparation.rs), [lifecycle/release](src/backend/lifecycle/release.rs), [lifecycle/close_ownership](src/backend/lifecycle/close_ownership.rs) | Bounded preparation admission, connection-custodied uncommitted session closes, exact captured authority and retained release progress | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [lifecycle/retirement](src/backend/lifecycle/retirement.rs), [lifecycle/idle](src/backend/lifecycle/idle.rs) | Admission fencing, terminal handoff and injected idle-retirement seam | [Current continuation/lifetime scope](../../docs/spec/sessions/legacy-session-continuation-contract.md) |
| [session/interaction/native_commands](src/backend/session/interaction/native_commands.rs) | Agent compaction intent on the exact lease, with original completion and deadline custody; native encoding stays in the adapter | [Manual compaction](../../docs/spec/architecture/pi-rpc-gui-contract.md#manual-compaction) |
| [terminal/agents](src/backend/terminal/agents.rs) | Bounded observation ingress; only the worker reduces and publishes the resulting observations, and the PTY remains the physical owner | [Archived terminal agent plan](../../.archive/11-02-terminal-agent-adaptation/README.md) |

Terminal-agent activity ingress is bounded and lossy on overflow; names and
physical lifecycle use independent coalescing mailboxes. Started/Stopping/settled
observations survive a saturated activity queue, and a settled run never reopens
from stale evidence. Only the backend worker publishes these snapshots; it does
not probe PTYs or infer readiness from process presence. Unchanged runs reuse
their published snapshot Arc and revision in queries and aggregate events; only
changed runs publish, including final settlement before history eviction.

Session read projection requires the retained resource owner, its captured durable
membership epoch and its confirmed native identity to match the current read
source. Registry removal/re-admission cannot relabel an old resident branch.
An unproven or mismatched branch retains the durable cursor but reports unknown
unread and no latest message. Read publication performs no durable IO, but the
current canonical-branch proof still scans retained history on each publication;
this is not an O(delta) streaming implementation.

Event-driven ended-message catchup ([history/catchup.rs](src/backend/history/catchup.rs))
is admitted only after a routed `MessageEnd` reports `Applied`. It reuses the
existing read obligation: one pending read plus one coalesced refresh, anchored at
the latest confirmed cursor (`Head` when none, `After` otherwise). It does not
guess native identity, change settings, start or resume a runtime, retry on its
own, or rearm on settlement: a quiet idle or a bare `AgentSettled` is not an
ended-message trigger. If the last observation's reply is empty and no further
`MessageEnd` arrives, nothing schedules another observation; a bounded retry is
required to close that gap and is not part of this batch. Canonical-before-end
with no producing terminal event remains unresolved; P1 exact identity and B5
also remain open.

Accepted history reads are fenced by metadata captured at admission: the exact
runtime lease, retained resource owner and history-source marker. Initial sends,
deferred contention retries and receipt completion share that validation. The
source marker rotates on a real native/file change, including A→B→A, while equal
re-adoption or a title change does not. A correlated `get_entries` response whose
exact scope is missing or no longer current fails closed before recovery, body,
cursor, settings, bootstrap or new-read effects; it drops stale history
obligations without rearming idle. An accepted read keeps its original settings
context: old-context history may apply when the source is unchanged, but it never
confirms a newer settings operation. The fence is metadata-only; it does not
claim producer identity/custody or closure of late-canonical polling.

Native history pages use [history/pages](src/backend/history/pages.rs) for
view-local continuations, count limits and 120-second idle expiration, and
[opening/pages](src/backend/lifecycle/opening/pages.rs) for asynchronous admission,
original completion and captured identity fences. Catalog IO and reader destruction
run on accounted opening workers. Retirement waits for an empty registry and all
cleanup producers; page expiration never closes a session or drops input custody.
Daemon requests use host-local connection custody: each open gets its own view,
while cold reads and indexed bookmarks can share the validated native source.
An idle or revoked view is reclaimable, but capacity pressure cannot evict
another connection’s unexpired view. Native IO on a shared source can return
`Busy`, without consuming the other view’s cursors. An explicit strict anchor
requires an anchored open (no continuation); an unplaceable anchor returns an
error instead of reading the file tail. Legacy anchor hints may still fall back
to the tail.
Successful page, bookmark and preview bodies belong to the original handle;
`RequestOutcome` retains only `TransientCompleted`. Typed errors remain
recoverable. Completed query entries in the cancellation registry retain only
bounded request identities.
See [integration status and limits](../../docs/plans/11-14-scroll-memory/service-history-pages.md).

## Backend layout

Business modules are grouped by domain under [`src/backend/`](src/backend.rs):
`compose.rs`, `dispatch.rs`, `handle.rs`, `snapshot.rs`, `state.rs` and
`worker.rs` form the composition root; `session.rs` keeps routing, shared
session validation and the direct command/query facade, and owns the
`session/` admission/settings-command/close/workspace-release/queries and
prompt/projection/settings/permissions/interaction satellites;
`lifecycle/`, `queue/`, `history/`, `subagents/` and `terminal/` own the other
domains behind thin `lifecycle.rs`, `queue.rs`, `history.rs`, `subagents.rs` and
`terminal.rs` facades; `lifecycle/opening.rs` keeps opening state and producer
accounting while `lifecycle/opening/` owns the start/wait/complete/history
phases; the eight state sub-states stay in `state/`. Module names
equal file names; there is no `mod.rs`, no `#[path]`, and no old-path shim or
compatibility re-export.

| State group | Owns |
| --- | --- |
| `services` | Workspace scope, runtime service, files, registry revision, catalog, offline reader and cached session read index |
| `sessions` | Retained session resources, opening state, pending prompts/runtime intents and child history |
| `lifecycle` | Preparation tokens, close/release preparations and preparation/release capacity |
| `queue` | Queue controls/admissions, reconciliation ledger, recovery publication error and terminal order |
| `history` | History refresh/recovery sets, deferred reads and bounded native page-reader custody |
| `interaction` | Extensions, editor text, command discoveries, native compaction, permission decisions and inspections |
| `outcomes` | Bounded retained request outcomes and eviction order |
| `terminal` | Terminal-agent runs owned by the worker |

Each group exposes narrow methods where the borrow checker permits; fields stay
`pub(in crate::backend)` so sibling phase modules keep disjoint borrows instead
of widening all state to `pub(crate)`.

## Rules

`octarium-service` must not depend on `octarium-backend`, `octarium-ui-*` or the apps.
Consumers alias the crate crate-privately (`pub(crate) use octarium_service as
backend;` inside [`octarium-host`](../host/README.md)) or import
`octarium_service::…` paths directly; there is no public re-export module. The
[`octarium-host`](../host/README.md) crate composes the state machine and hands it
its composed services, runtime adapter and host-owned identity.

`RenameWorkspace` validates the full service/workspace target before queue
admission and again at execution. It uses workspace-keyed queue ownership, obeys
host retirement, publishes the durable naming fence with `RegistryChanged`, and
retains the exact `WorkspaceRenamed` outcome. A later observer-publication failure
closes the failed event stream without discarding a committed registry receipt;
retained outcome reads remain independent of that stream. Membership is not
replaced and stale naming revisions publish nothing. Preselection daemon mutations use the same
store CAS without composing a workspace service.

Ordinary-session rename now retains process-local native response custody in
[session/rename](src/backend/session/rename.rs): full lease, retained owner, native
receipt, normalized verb and original deadline. Transport admission does not
change the name or complete Applied. Only the exact successful native ACK does;
a native rejection retains its actual reason. An accepted timeout returns
UnknownOutcome once and keeps bounded Busy custody until an exact late response
or lifetime invalidation, without replay. Late ACK can update the retained real
name but never rewrite a timed-out observer. Publication failure cannot undo an
acknowledged effect. This is not restart-durable operation custody or live-adapter
acceptance evidence; no Session rename UI is enabled by this service change.

Ordinary Pi/Codex user-text naming now captures a bounded source-derived
candidate with full workspace/session membership, retained owner and exact prompt
version/native receipt. Only the correlated positive native Prompt ACK can feed
the store one-shot reducer; transport Delivered and ACP synthetic replies cannot.
Automatic-idle retirement uses an explicit successful-stop-to-startup transfer,
not a relaxed run-lease comparison. Persistence uncertainty retains the first
accepted candidate as a process-local blocker; later text cannot overtake it or
replay a prompt. This remains process-local custody: a crash after ACK but before
name commit is not yet reconciled across restart. See
[accepted naming](src/backend/session/prompt/naming.rs) and its composed tests.
Cleanup never waits for the registry lock on the service pump: an empty inventory
returns immediately, and blocked originals use `try_snapshot`. Contention or a
read error retains the blocker; only an admitted current snapshot can establish
that its workspace is gone.

The composed worker mirrors the same retained resource's settled settings into
the sessions crate's reserved-prompt dispatcher and withdraws eligibility on close
preparation even without an ordinary pending prompt. The concrete, non-wire
[reserved intake](src/backend/provisioning.rs) consumes a newly won durable slot.
Its attached path requires the exact Pi/text lease and opening incarnation and
never opens, creates, reconnects or retries a session. The separate local
[fresh-start continuation](src/backend/provisioning/startup.rs) admits only a new
Pathless retained owner for the existing reserved member. It captures exact
settings and membership epoch, reuses the runtime-intent startup owner, and waits
for the original attachment, correlated bootstrap and confirmed synchronized
settings before entering the same dispatcher. It cannot substitute a saved source,
join another generation or transfer continuation to a replacement owner. Failure
cancels only the captured owner; preparation and late producer cleanup retain
their own custody. Up to 64 original attempts retain
independent custody after observer drop. Transport admission does not complete
the observer: only an exact positive native Prompt response does. A timeout
notifies once but retains bounded original-response custody while the same
attachment exists; a late matching response may settle runtime bookkeeping, not
rewrite that observer. Pending native uncertainty continues to prevent idle
release. Foreign verbs, malformed success payloads and replaced owners cannot
consume that correlation. The host forwards a consuming original only through
its exact acquired, ready workspace owner; it does not acquire, open, start or
replay a session on this path. An exact positive response returns privately
constructed `ReservedPromptAccepted`, retaining the original recorder. Its
consuming `record_native_ack` is blocking and must run on a trusted IO worker,
not the service pump. The daemon executor uses this proof and persists historical
native evidence before returning success. Observation or transport alone cannot
produce it. First-Send UI orchestration and durable client draft handoff remain
pending; native acceptance is not task completion.

Late recovery snapshots are discovery only. An independent `QueueRecoveryOwner`
is checked at admission and worker execution; competing live consumers cannot
claim one transfer. A consumer's retries keep its original claim token. Matching
ACK removes the payload and retains a bounded idempotency record; a withdrawn
unacknowledged claim becomes available during worker maintenance, without command
queue capacity or UI cleanup retries. Editor flush, draft-slot selection, import
and draft persistence remain client-owned. The service protocol itself supplies no
durable import proof; a shell may inject client-local persistence. Independent
client namespaces do not share proofs, and unimported service ledger payloads are
not durable across service/process restart.

The capability advertisement lives here, and every consumer calls
[capabilities::desktop](src/capabilities.rs) directly. Test-only hooks are
compiled under `cfg(test)` or the `test-support` feature; the production build
never sees them.

## Tests

| Entry | What to inspect |
| --- | --- |
| [backend tests root](src/backend/tests.rs) | Composed typed API behaviors; mounted children group opening, initialization, projection, requests, queues and inspection |
| [prompt ownership](src/backend/tests/prompt_ownership.rs), [runtime intent](src/backend/tests/runtime_intent.rs), [command discovery](src/backend/tests/runtime_intent/command_discovery.rs) | Original request and retained-owner lifecycle controls, single-intent attachment/discovery, original deadlines and no replay |
| [atomic agent creation](src/backend/tests/agent_creation.rs) | One durable default/membership/owner transaction, refusal without partial state and no runtime startup |
| [reserved intake](src/backend/tests/provisioning.rs), [intake capacity](src/backend/provisioning/tests.rs) | Real durable winners, exact native acceptance, early/late ACK ordering, bounded timeout custody, close/reopen and retirement without replay |
| [fresh reserved startup](src/backend/tests/provisioning/startup.rs) | Original settings/epoch, competing-intent refusal, timeout/late-generation cleanup and replacement-owner isolation |
| [close custody](src/backend/tests/close_ownership.rs) | Revoked connection preparation/parked admission cleanup without queue capacity, foreign-token isolation and committed-release survival |
| [inspection tests](src/backend/tests/inspection.rs), [observation recovery](src/backend/tests/inspection/observation_refresh.rs), [watch tests](src/backend/subagents/child_history/watch/tests.rs), [retention tests](src/backend/subagents/child_history/tests.rs) | Composed observation routes, own recovery completion/deadlines/retirement, watcher invalidation/failure controls and retained-capture eviction |
| [permission tests](src/backend/tests/permissions.rs) | Exact original outcomes, mutex contention without duplicate delivery, unsent owner/request/deadline/epoch and independent-grant revalidation, no-replay custody and final idle-settlement admission |
| [queue tests](src/backend/tests/queue_items.rs), [queue control](src/backend/tests/queue_control.rs), [recovery ledger](src/backend/queue/reconciliation/tests.rs) | Owned queue custody, phase observers, exclusive stable claims, exact ACK and withdrawn-consumer takeover |
| [preview lane tests](src/backend/tests/preview_lane.rs), [custody](src/backend/tests/preview_lane/custody.rs), [preview tests](src/backend/preview/tests.rs) | Real composed pump keeps every original body owned once under count/byte pressure, a later barrier cannot overtake, same-source capacity retries exactly once, source ABA/close never reinterprets, and lifecycle release acknowledges while the FIFO head is blocked |
| [idle tests](src/backend/lifecycle/idle/tests.rs), [host retirement](src/backend/tests/host_retirement.rs) | Injected idle retirement, admission fencing and terminal handoff |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-service
cargo ckt -p octarium-service
cargo nextest run -p octarium-service
```

Test-support changes also need the feature build:

```sh
cargo ck -p octarium-service --features test-support
```
