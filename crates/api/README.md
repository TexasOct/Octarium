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
| [identity](src/identity.rs) | Backend/service/resource keys, service-id allocation (time/pid prefix above a per-process sequence), runtime leases, cursors, preparation and version tokens | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md), [extension versions](../../docs/spec/sessions/extension-reply-contract.md) |
| [commands](src/commands.rs) | Typed mutations, preparation/results, delivery and queue-recovery receipts | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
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

Settings snapshots carry optional session-discovered availability, original
configuration revision, input policy and advertised selector/option metadata.
Mutations retain exact runtime-lease/revision fences; these facts are not project
preferences. Explicit connection uses the existing runtime-intent command and
creates no prompt. Permission decisions have a separate exact-request API and
consumer lifetime; they are not extension replies.

Prompt command targets preserve application versus Agent intent through draft,
queue and recovery. Live command snapshots retain revision and optional
`input_hint` display metadata. A command hint is never executable arguments.
`QueueItemAction::Resume` targets the exact paused head under the existing item
transaction owner; it is neither a new Send nor saved-session resume. Surviving
canonical queue IDs remain stable when transport receipts change during replay.
Snapshot, query and bootstrap share these authority-bearing facts.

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
