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
| [session_close](src/session_close.rs) | Host-local connection custody/revocation, serialized with close execution admission; not a wire or persisted identity | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [permission_consumer](src/permission_consumer.rs), [permission_decision](src/permission_decision.rs) | Nonblocking, cancellable response registration and host-local grant custody through queued/unsent decisions | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [identity](src/identity.rs) | Backend/service/resource keys, service-id allocation (time/pid prefix above a per-process sequence), runtime leases, cursors, preparation and version tokens | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md), [extension versions](../../docs/spec/sessions/extension-reply-contract.md) |
| [commands](src/commands.rs) | Typed mutations, preparation/results, delivery and queue-recovery claim/ACK receipts | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [queue_recovery](src/queue_recovery.rs) | Independent recovery consumers and host-local revocable claim/ACK custody | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| [session_drafts](src/session_drafts.rs) | Shell-injected nonblocking client-local load/commit port; atomic composer payload and import receipts, not Backend runtime state | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| [session_input](src/session_input.rs) | Pure capability-aware editor slot, delivery mode and sendability policy shared by GPUI and NSH; not execution admission | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [queries](src/queries.rs) | Registry/session/history/settings/file reads and retained outcome/progress reads | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [requests](src/requests.rs) | Bounded admission, shared request sequence, completion phases, cancellation and observer handles | [Queue sequence](../../docs/spec/sessions/queue-control-contract.md), [first-prompt ownership](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [events](src/events.rs) | Atomic bootstrap, bounded listener delivery, sticky resync and wake callbacks | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) |
| [snapshots](src/snapshots.rs) | Retained session/opening/settings/queue/editor projections and release progress | [Settings](../../docs/spec/sessions/session-settings-contract.md), [editor observation](../../docs/spec/sessions/extension-reply-contract.md#fire-and-forget-editor-observation-boundary) |
| [terminal_agents](src/terminal_agents.rs) | Neutral managed-terminal lifecycle/work/coverage/turn, session-name display metadata and observed opaque restore locator; no ANSI or native CLI schema | [Archived terminal agent plan](../../.archive/11-02-terminal-agent-adaptation/README.md) |
| [files](src/files.rs) | Contained file results, editable text, fingerprints and save targets | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [git](src/git.rs) | Disk/index observations, raw path bytes, refs/worktrees/remotes and explicit local mutations; used by the separate headless controller, not yet Backend command/query variants | [Git controller](../git/docs/git-controller.md) |
| [history_preview](src/history_preview.rs) | Scoped immutable saved-history result, recorded selection and source provenance | [Saved-history boundaries](../../docs/spec/sessions/saved-opening-history-contract.md), [subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [error](src/error.rs) | Structured service refusal/error vocabulary | Read the operation's specific contract above |

Published session versions are immutable `Arc<SessionSnapshot>` values shared
by hub state, `SessionChanged`, bootstrap and retained UI readers. The atomic
cursor/resync barrier is unchanged. Clients keep local read/unread and draft
state separately; they must not clone the whole snapshot to change UI flags.
Query projections remain owned values. Pointer identity and version separation
are covered by the Backend publication test and UI observation tests.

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
[`PermissionConsumerRequest`](src/permission_consumer.rs) from
`Backend::request_permission_consumer`: polling and destruction do not wait for
remote IO. Pending interest is not authority; only a validated guard may respond.
Dropping an unclaimed result withdraws its custody, including a late registration.
Authenticated hosts use
[`PermissionDecisionOwner`](src/permission_decision.rs) and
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
