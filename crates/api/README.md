# octarium-api

[Core index](../../docs/code-index/core/README.md)

Transport-independent service contracts and shared request/observer machinery.
Read this crate before changing a typed client/Backend seam, resource identity,
admission outcome or snapshot delivery. Pi JSON and GPUI entities belong outside
this API.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-api`; domain and serde dependencies |
| [src/lib.rs](src/lib.rs) | Public module declarations and selected facade exports |
| [Backend trait](src/backend.rs) | Shared handle, command/query admission, snapshot subscription, cancellation and typed inspection/steering producers |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [backend](src/backend.rs), [capabilities](src/capabilities.rs) | Service interface, supported operations and local lifetime policy | [Ownership](../../docs/spec/architecture/directory-structure.md), [retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [session](src/session.rs) | Session-scoped contracts; private children group close custody, drafts, input policy and history reads | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md), [saved history](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [session/close](src/session/close.rs) | Host-local connection custody/revocation, serialized with close execution admission; not a wire or persisted identity | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [permission](src/permission.rs) | Nonblocking, cancellable response registration and host-local grant custody through queued/unsent decisions | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [permission/consumer](src/permission/consumer.rs), [permission/decision](src/permission/decision.rs) | Request-side polling/withdrawal and decision-side admission/withdrawal custody | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [identity](src/identity.rs) | Backend/service/resource keys, service-id allocation (time/pid prefix above a per-process sequence), runtime leases, cursors, preparation and version tokens | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md), [extension versions](../../docs/spec/sessions/extension-reply-contract.md) |
| [commands](src/commands.rs) | Typed command catalog; payload owners are [session](src/commands/session.rs), [queue](src/commands/queue.rs) and [workspace](src/commands/workspace.rs) | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [session/queue_recovery](src/session/queue_recovery.rs) | Independent recovery consumers and host-local revocable claim/ACK custody | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| [session/drafts](src/session/drafts.rs) | Shell-injected nonblocking client-local load/commit port; atomic composer payload and import receipts, not Backend runtime state | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| [session/input](src/session/input.rs) | Pure capability-aware editor slot, delivery mode and sendability policy shared by GPUI and NSH; not execution admission | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [workspace](src/workspace.rs) | Workspace-scoped contracts; the two children below own local drafts and trusted provisioning facts, and neither implies a daemon resource |
| [workspace/provisioning](src/workspace/provisioning.rs) | Trusted reservation/dispatch/native-ACK facts, exact correlation and side-effect-free host preflight; facts grant no execution authority | [First Send reservation](../../docs/spec/workspace/client-preference-persistence-contract.md#first-send-reservation-foundation) |
| [workspace/drafts](src/workspace/drafts.rs) | Local pre-workspace draft, logical-window/draft/operation identities and immutable first-Send intent; no runtime admission | [Local workspace drafts](../../docs/spec/workspace/client-preference-persistence-contract.md#local-pre-workspace-drafts) |
| [queries](src/queries.rs) | Registry/session/history/settings/file reads and retained outcome/progress reads | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [requests](src/requests.rs) | Bounded admission, shared request sequence, completion phases, cancellation and observer handles | [Queue sequence](../../docs/spec/sessions/queue-control-contract.md), [first-prompt ownership](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [observe](src/observe.rs) | Typed read-only interests, connection/service and subscription fences, cursor state machine; [demand](src/observe/demand.rs) owns local consumer lifetime, [summary](src/observe/summary.rs) owns workspace activity evidence and reduction, and [resources](src/observe/resources.rs) owns directory patches and Git overview facts |
| [events](src/events.rs) | Atomic bootstrap, bounded listener delivery, sticky resync and wake callbacks | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) |
| [snapshots](src/snapshots.rs) | Retained projections; children are [registry](src/snapshots/registry.rs), [session](src/snapshots/session.rs), [settings](src/snapshots/settings.rs), [backend](src/snapshots/backend.rs) and [controls](src/snapshots/controls.rs). `SessionSnapshot::windowed` selects the observer history suffix and its referenced metadata; policy is the caller's limit | [Settings](../../docs/spec/sessions/session-settings-contract.md), [editor observation](../../docs/spec/sessions/extension-reply-contract.md#fire-and-forget-editor-observation-boundary) |
| [terminal_agents](src/terminal_agents.rs) | Neutral managed-terminal lifecycle/work/coverage/turn, session-name display metadata and observed opaque restore locator; no ANSI or native CLI schema | [Archived terminal agent plan](../../.archive/11-02-terminal-agent-adaptation/README.md) |
| [files](src/files.rs), [original operations](src/files/operations.rs) | Contained file results, editable text, fingerprints and save targets; immutable original-operation/receipt facts and observations, not live directory grants | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md), [Files redesign](../../docs/plans/11-15-workspace-session-files/design.md#filesystem-authority-and-failure) |
| [git](src/git.rs) | Disk/index observations, raw path bytes, refs/worktrees/remotes and explicit local mutations; used by the separate headless controller, not yet Backend command/query variants | [Git controller](../git/docs/git-controller.md) |
| [session/history_preview](src/session/history_preview.rs) | Scoped immutable saved-history result, recorded selection and source provenance | [Saved-history boundaries](../../docs/spec/sessions/saved-opening-history-contract.md), [subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [session/history_page](src/session/history_page.rs) | Bounded read-only source-order history page and opaque continuation; never a complete-history claim | [Saved-history boundaries](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [session/history_retention](src/session/history_retention.rs) | Shared session count, concurrent read count and idle TTL for client page caches and service reader registries; payload and cursor budgets stay local | [Saved-history boundaries](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [session/reading](src/session/reading.rs) | Stable `MessageKey`, unknown-vs-counted `UnreadCount` and server-persisted read state projected to clients; no native path, offset or producer-response identity | [Saved-history boundaries](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [error](src/error.rs) | Structured service refusal/error vocabulary | Read the operation's specific contract above |

Published session versions are immutable `Arc<SessionSnapshot>` values shared
by hub state, `SessionChanged`, bootstrap and retained UI readers. The atomic
cursor/resync barrier is unchanged. Clients keep local draft state separately;
they must not clone the whole snapshot to change UI flags. `SessionReadState`
is the server-persisted read position projected to clients. `MessageKey`
identifies an entry by session, durable membership epoch, immutable native
session and native entry ID, never by raw JSON, timestamp, file offset or
producer response ID. `UnreadCount::Unknown` is distinct from zero.
Query projections remain owned values. Pointer identity and version separation
are covered by the Backend publication test and UI observation tests.

## Workspace naming authority

`RegistrySnapshot::workspace_naming` is captured atomically with workspace
definitions. It is a read-only observation of backend-owned provenance, naming
revision and automatic-name settlement, not client preference state.
`RenameWorkspace` targets a full `WorkspaceKey` and the observed naming revision.
Its `WorkspaceRenamed` receipt carries the exact committed name and naming fence
plus the independent global registry revision. Membership/project updates do not
replace names or invalidate a naming fence; a stale rename cannot overwrite them.
The current command is explicit user naming, not first-input acceptance or
automatic naming. See the [persistence contract](../../docs/spec/workspace/client-preference-persistence-contract.md#backend-schema-and-workspace-naming).

## File-create originals and receipts

`files::operations` defines immutable intents, daemon receipts and observations.
The client retains the original in memory for explicit inspection; an observation
is not a grant and does not authorize re-execution.


## Pre-workspace draft custody

`WorkspaceDraftPersistence` provides bounded, asynchronous local load/save/freeze
and `prepare_provisioning` without creating a backend service, workspace or session
resource. Its distinct logical
window, draft and provisioning IDs are not runtime request IDs. Payloads retain
mixed attachment order and duplicates; selection values are not capability grants.
Editable content may retain either a project-only `project_selection` or a complete
`target`, never both. An unavailable agent lookup does not erase the project
choice. A project-only choice cannot supply the complete target needed by freeze;
frozen intents retain their nonoptional original agent and settings.
Freeze captures one already-durable, nonempty revision and immutable original
operation/target/payload. Later edits cannot replace or clear that original.
`WorkspaceDraftProvisioningOriginal` validates the full frozen intent and proposed
workspace/session IDs without inventing an authenticated client correlation.
Preparation retains a compact `WorkspaceDraftProposal` referencing the existing
intent, not a third payload copy. The required nullable proposal field cannot be
silently omitted in the current local document. An exact retry observes the
original before stale CAS; changing intent or proposed IDs is refused. These
client-local facts grant neither Reserve nor execution or replay.
`retain_reservation` appends a compact `WorkspaceDraftReservation` only after the
producer compares the complete reply with that frozen original. `begin_execution`
then appends the exact prepared transport identity as `WorkspaceDraftExecution`
before its live request can be consumed. Only a newly acknowledged append paired
with that same non-Clone prepared request can precede sending; even an identical
execution append conflicts. Reload, Missing, Reserved and uncertain writes never
reconstruct execution authority. `retain_acceptance` appends a correlated
`WorkspaceDraftAcceptance` to an existing execution marker. The receipt retains
historical native service and request identities independently of the Execute
transport. Later edits preserve every fact. Full-range service epochs use strict
decimal strings, and each custody append requires its own revision.
Dropping an observation does not cancel admitted IO. This port does not create
resources, send input, establish agent acceptance or provide arbitrary-crash
exactly-once delivery. `WorkspaceDraftHandoff` binds the exact source and
acceptance to its destination document. Source settlement archives the original
after destination confirmation and clears editable content only when the edit
fence still matches.

## Session input authority

`session_delivery` resolves draft slot, available prompt mode and presentation
sendability from observed runtime/capability facts plus the caller's blocked flag.
Unknown capabilities do not authorize optional queue operations. GPUI's existing
input-policy wrapper and the isolated NSH adapter use the same pure resolver;
localized errors, editor state and execution admission remain with their owners.

`DiscoverSessionCommands` retains one original request through optional runtime
attachment and correlated catalog discovery, returning `SessionCommandsDiscovered`
with the exact lease. Clients do not synthesize an EnsureRuntime → query sequence.
`CreateSessionWithProjectAgent` atomically commits a new session and the project
agent default; its `SessionCreated` result is distinct from a preference receipt.
Ordinary initialized creation does not change that default. Both commands cross
the typed wire unchanged; unsupported peers must refuse, not emulate split writes.

Settings snapshots carry optional session-discovered availability, original
configuration revision, input policy and advertised selector/option metadata.
Mutations retain exact runtime-lease/revision fences; these facts are not project
preferences. Explicit connection uses the existing runtime-intent command and
creates no prompt. Permission decisions have a separate exact-request API and
consumer lifetime; they are not extension replies. Foreground clients retain a
[`PermissionConsumerRequest`](src/permission/consumer.rs) from
`Backend::request_permission_consumer`: polling and destruction do not wait for
remote IO. Pending interest is not authority; only a validated guard may respond.
Dropping an unclaimed result withdraws its custody, including a late registration.
Authenticated hosts use
[`PermissionDecisionOwner`](src/permission/decision.rs) and
`Backend::permission_decision_command` to retain each grant's independent
withdrawal custody through queued and unsent work. The owner is host-local,
never a client-supplied wire identity; unsupported implementations reject this
seam rather than discarding custody. Accepted decisions keep their original
receipt after withdrawal.

Prompt command targets preserve application versus Agent intent through draft,
queue and recovery. Live command snapshots retain revision and optional
`input_hint` display metadata. A command hint is never executable arguments.
`QueueItemAction::Resume` targets the exact paused head under the existing item
transaction owner; it is neither a new Send nor saved-session resume. Surviving
canonical queue IDs remain stable when transport receipts change during replay.
Snapshot, query and bootstrap share these authority-bearing facts.

`QueueControlReceipt::recovery` explicitly identifies `ControlClear` versus
`QueueItem` recovery ownership. Ordinary control clear payloads may be restored
once by stable operation/full lease; item-owned Stop receipts must not duplicate
the canonical `QueueItemReceipt.recovery`. Observer request IDs can differ from
stable operation IDs even without takeover, so ID inequality is not ownership
metadata. Each clear/abort phase result remains independently meaningful.

Late queue snapshots discover stable `(operation, full lease)` transfers; they
are not import authority. `Backend::queue_recovery_consumer` owns independent
claim/ACK custody. A successful claim returns the authoritative payload and a
stable claim token; ACK must match the transfer, consumer and token. Dropping
the consumer withdraws unacknowledged custody, unlike dropping a request observer.
Authenticated hosts use `QueueRecoveryOwner` and `queue_recovery_command` rather
than admitting an unowned recovery command. Unsupported backends fail closed.
Client draft owners retain import receipts; this service-lifetime protocol alone
does not supply durable cross-client or crash-safe exactly-once import.
`SessionDraftPersistence` is a separate shell-injected client-state port. Its
original asynchronous load/commit handles retain revision-fenced payload plus
import proofs; accepted writes survive observer destruction. Only a confirmed
local commit permits recovery ACK. Backend registry/runtime persistence and
independent client namespaces do not acquire this draft authority.

## Tests and check entrypoints

| Entry | What to inspect |
| --- | --- |
| [service_semantics integration target](tests/service_semantics.rs) | Public admission/cancellation, observer-drop retention, atomic bootstrap, overflow, identity and projection semantics |
| [settings_display integration target](tests/settings_display.rs) | Display selection eligibility follows the observed runtime lease |
| [requests unit tests](src/requests/tests.rs) | Bounded completion observers, notification and request sequencing controls |
| [events unit tests](src/events/tests.rs) | Hub/resync behavior beneath the public service seam |

Use the [root README](../../README.md) for command authority. Run from the
workspace root; package-scoped checks retain the locked/offline flags:

```sh
cargo check -p octarium-api --all-targets --locked --offline
cargo clippy -p octarium-api --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-api --all-targets --locked --offline -- --test-threads=1
```

For a public-semantics edit, the focused route is
`cargo test -p octarium-api --test service_semantics --locked --offline -- --test-threads=1`.
Formatting and combined workspace checks remain in the root README.

## Boundaries and related owners

[Domain](../domain/README.md) supplies neutral projections and workspace values;
[Service](../service/README.md) executes the local contract. Changes to command/query
types require following both consumers and service dispatch. New inspection and
steering requests are produced by the Backend, keeping wire validation and
identity allocation out of clients.

The API has concrete implementations for request/event primitives, but this
does not demonstrate production typed UI integration. Dropping a request
observer or subscription is distinct from an execution/close decision; follow
the lifetime and release contracts before changing that boundary.
`Backend::session_close_command` is a host-only optional seam: the daemon supplies
an authenticated connection's `SessionCloseOwner`, never a client-supplied wire
value. Its default rejects unsupported custody rather than admitting an unowned
preparation. Revocation abandons only uncommitted session-close work; already
executing commits and ordinary mutations retain their original ownership.

[Legacy continuation](../../docs/spec/sessions/legacy-session-continuation-contract.md)
preserves earlier controller evidence. Current typed continuation uses
[first-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md),
[composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md)
and [extension replies](../../docs/spec/sessions/extension-reply-contract.md).
Their bounded evidence is not whole-task or native acceptance.

## First-Send reservation foundation

`workspace::provisioning` defines a caller-trusted stable client correlation,
immutable original intent plus one retained workspace/session proposal, and a
Reserved-only immutable reservation record. A separate append-only
`WorkspaceDispatchArmed` records consumed dispatch slots; it is an observation,
not reconstructible execution authority. Parsing a client correlation does not authenticate
it: the daemon adapter binds it from authenticated shared-token context, never
from a client’s claimed wire identity. `WorkspaceReservationPreflight` is a trusted,
nonserializable, side-effect-free host policy, not a capability grant. It runs
outside registry locks, so it may read a snapshot or re-enter read-only
discovery; those observations are not authority. The committing transaction
revalidates backend/project registration, destination, duplicate/conflict and
capacity after the callback returns. It must refuse unknown/unavailable agents
and unsupported settings/attachments from cached/discovered facts. The host
composes a bounded explicit-discovery cache with static product input policy;
validation itself never discovers or spawns. Authenticated Reserve/Inspect are
served separately from this API module; neither grants execution. Reservation
sessions use the durable 1–512-byte/no-control rule (whitespace preserved), and
session agents use registered 1–128-byte ASCII alphanumeric/`-_.` keys. Request
and record validation share these rules; editable draft labels remain unchanged.

The store returns reservation facts only, including on the first admission.
No result authorizes startup, Send, replay, handoff, or downstream acceptance.
The immutable draft payload retains its existing 4 MiB/256-attachment budget;
the whole pretty-serialized backend registry is separately bounded at 32 MiB and
the retained-original ledger at 64 records, without eviction. The ledger bound is
not live membership: the existing 16-live-workspace limit still applies, so 64
retained originals are reachable only by removing destination workspaces while
their originals remain. The 64-record/32 MiB budget refusals are `Oversized`;
the existing live-workspace cap remains `Unsupported`. Exact duplicates remain
readable at either bound. Terminal reservations are unsupported.

The store-only arm seam persists a separate dispatch marker before returning a
private one-call winner. Duplicates, marker reads, winner drop and restart never
create another winner; any uncertain write acknowledgment supplies none. Exact
live membership/project/agent checks are performed in the same transaction. This
store seam does not itself implement runtime dispatch, native acceptance,
nondelivery retry, draft handoff or First Send; the Reserve/Inspect wire remains
reservation-only. A separate daemon Execute route uses the service-owned intake.

`WorkspaceNativeAckReceipt` is strict historical evidence, not reconstructible
execution authority. It binds the exact original dispatch marker and destination,
historical service epoch, runtime generation, opening incarnation, native request
and later commit revision. The full-range `u128` epoch serializes as a decimal
string to survive tagged JSON intermediates losslessly. Trusted positive native
correlation and private recording custody are required before durable publication;
deserializing these facts cannot record or send anything. A receipt does not
grant a current runtime lease, settle a client draft or authorize replay.
