# octarium-store

[Core index](../../docs/code-index/core/README.md)

Local state storage: UI metadata, client-owned draft persistence, workspace
registry state, and contained workspace filesystem access. These modules contain
no GPUI, agent runtime or desktop orchestration. A storage implementation does
not make the execution Backend the owner of client drafts.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-store`; API, domain, protocol, logging and filesystem dependencies |
| [src/lib.rs](src/lib.rs) | Public module declarations |
| [persistence](src/persistence.rs) | Metadata/draft/preference domains and split-store lifecycle |
| [persistence::client_store](src/persistence/client_store.rs) | New client-only presentation Store foundation; not wired into the product |
| [workspaces](src/workspaces.rs) | Workspace registry, mounts, dock snapshot adapter, restore and switch |
| [files](src/files.rs) | Workspace file service, resources, editor I/O, image previews and structure watch |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [persistence](src/persistence.rs) | Metadata generations, legacy migration and preference receipts | [Client preference](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [split_store](src/persistence/split_store.rs) | Activation, legacy migration, runtime coordination and finalization sharing the generation layout and write lock | [Client preference](../../docs/spec/workspace/client-preference-persistence-contract.md), [Workspace switch](../../docs/spec/workspace/workspace-switch-contract.md) |
| [metadata](src/persistence/metadata.rs), [state](src/persistence/state.rs), [preferences](src/persistence/preferences.rs) | `UiStateV3` metadata store and validation, backend/client state documents and client preference store | [Client preference](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [drafts](src/persistence/drafts.rs), [file_drafts](src/persistence/drafts/file_drafts.rs) | File editor draft format and scoped generation adapter; preserve migration/rollback input | [Workspace switch](../../docs/spec/workspace/workspace-switch-contract.md) |
| [session_drafts](src/persistence/drafts/session_drafts.rs) | Client-local composer payload plus import receipts through `api::SessionDraftPersistence`; not part of Backend metadata | [Late recovery custody](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| [workspace_drafts](src/persistence/drafts/workspace_drafts.rs) | Client-local pre-workspace draft and immutable first-Send custody | [Local workspace drafts](../../docs/spec/workspace/client-preference-persistence-contract.md#local-pre-workspace-drafts) |
| [file_operations](src/persistence/file_operations.rs) | Daemon effect journal, separate from live directory grants | [Client file creation](../../docs/spec/workspace/client-preference-persistence-contract.md#client-file-creation) |
| [private_directory](src/persistence/private_directory.rs) | Shared pinned-directory, stable-lock and bounded atomic-replacement IO; not operation policy | [Client file creation](../../docs/spec/workspace/client-preference-persistence-contract.md#client-file-creation) |
| [draft_scope](src/persistence/drafts/draft_scope.rs) | Shared backend/workspace key validation for both draft domains | [Typed identities](../api/README.md) |
| [workspaces](src/workspaces.rs) | Registry admission/removal and dock snapshot validation | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [switch](../../docs/spec/workspace/workspace-switch-contract.md) |
| [registry api](src/workspaces/api.rs) | Adapter facade over [removal](src/workspaces/api/removal.rs), [membership](src/workspaces/api/registry.rs) and [sessions](src/workspaces/api/sessions.rs) change domains | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [files](src/files.rs) | Contained reads/writes, revisions and watcher events | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [file service](src/files/service.rs) | Facade over [read](src/files/service/read.rs), [edit](src/files/service/edit.rs), [atomic write](src/files/service/atomic_write.rs), [snapshot](src/files/service/snapshot.rs) and [text](src/files/service/text.rs) domains | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md) |

## Rules

`octarium-store` must not depend on `octarium-backend`: consumers alias the modules
internally (`pub(crate) use octarium_store::persistence;`) and use the
`octarium-store` paths directly; there is no public facade. Workspace state is
owned by the local backend, so a module here may call another module in this
crate, never back into backend orchestration. Composer drafts use the single
`octarium_api::SessionDraftPersistence` port injected by the client shell;
`SessionDraftStore` implements it without a second Host-owned memory adapter.
File drafts retain their separate format, baseline/conflict semantics and
`FilesClientPersistence` adapter rather than sharing a generic draft store.
`ClientPreferenceStore::file_drafts` constructs that adapter from the existing
client paths/generation. Scoped workspace enumeration restores retained buffers
without requiring a live file-tree row; it does not import legacy host drafts
or move them into a different client namespace.

`WorkspaceRegistryAdapter::bind_new_session_with_project_agent` commits a fresh
session's membership, immutable owner and epoch together with its project default
in one backend-document mutation. Existing legacy owners are frozen in that same
transaction. Validation failure leaves the original document unchanged; ordinary
session binding does not mutate the default. See
[atomic registry tests](src/workspaces/api/tests.rs) and the composed
[service tests](../service/src/backend/tests/agent_creation.rs).

Workspace names use backend-owned provenance, a naming revision and a settled
flag in `BackendStateV5`. The shared strict [decoder](src/persistence/state/backend_state/codec.rs) reads v1–v4 without rewriting them;
legacy names remain settled and the next backend write publishes v5 at the
existing path. `WorkspaceRegistryAdapter::rename_workspace` is a name-only CAS
that preserves concurrent membership; full-definition updates reject changed
names. The API/wire/daemon name-only route publishes the exact committed naming
fence; the NSH shared naming dialog uses that route, while automatic-title production remains separate. See [schema and naming contract](../../docs/spec/workspace/client-preference-persistence-contract.md#backend-schema-and-workspace-naming)
and [durable naming tests](src/workspaces/api/tests/naming.rs). The atomic
Placeholder allocator and trusted accepted-text reducer preserve membership and
name fences; the shared pure candidate reducer keeps whole graphemes within the
32-grapheme source base and 256-byte persisted bound. It is not acceptance proof.

The client no longer persists a pre-workspace draft or window documents; the
former window-document and workspace-draft stores were removed. The first send is
an in-memory Reserve then Execute (see the client README).

`BackendStateV1` also carries additive, default-empty `sessionReadCursors`
(omitted when empty). Old empty documents stay readable; an old strict reader
refuses a nonempty new field rather than dropping it. Each cursor is validated
against the exact backend/workspace/session owner, nonzero membership epoch,
immutable native binding and a bounded 256-UTF-16-unit entry ID. Registry
mutations prune cursors that no longer match after membership, agent or native
binding changes. `session_read_cursor`/`session_read_scope` read the latest
durable state, and `compare_and_set_session_read_cursor` rejects a stale expected
value with `Conflict` before the normal atomic write; an identical retry is a
non-writing no-op. `session_read_registry` returns one durable snapshot of the
revision plus confirmed sources and cursors, omitting sessions without a
confirmed nonzero-epoch binding and its exact owning workspace.
`session_membership_epoch` also exposes unconfirmed membership for the service
resident-source fence; absence or failure grants no read authority. These methods do not
order branch entries and introduce no second metadata or draft file. See
[cursor regressions](src/workspaces/api/tests/session_read_cursors.rs).

Composer documents atomically replace all three text/image/UTF-8 file slots plus imported
queue-transfer receipts in a private client-local namespace, one JSON file per
backend/workspace/session. The client supplies its shared executor. Bounded
queues preserve load/commit order for the same destination across ports; up to
four document jobs can run on the blocking pool at once. Accepted commits
survive observer/port destruction. No format migration is required.
Revision CAS uses a stable process lock, and an identical transaction can retry
an uncertain post-rename receipt. Directory durability is retried even when mkdir
already succeeded. Sending/clearing payloads retains import proofs. Independent
client namespaces do not share proofs; non-Unix locking is currently unsupported.
The logical-window worker can append a `WorkspaceDraftHandoff` under the same
document lock. This upgrades the destination to session draft format v2 and
keeps the composer revision and all payload and queue receipt fields intact.
Version 2 requires one exact handoff. Revision zero is valid in v2 only for an
empty composer with no queue receipts. Ordinary composer loads and commits
expose the same draft model and preserve the handoff on disk. An identical
handoff append confirms directory durability, while a different proof conflicts.
See [store regressions](src/persistence/drafts/session_drafts/tests.rs) for process-lock,
kill/restart, retained-proof and directory-sync retry evidence.

Pre-workspace drafts use `WorkspaceDraftStore` in a separate private namespace.
Save and freeze reread under a stable process lock, apply revision CAS, and
atomically persist the complete document. The v6 writer retains required nullable
provisioning, reservation, execution and acceptance alongside the immutable intent.
The compact proposal
references that intent and stores its original operation/workspace/session IDs;
it does not duplicate the payload or authenticate a backend client.
`prepare_provisioning` checks the full frozen original, retains an exact proposal
before Reserve, and returns an identical retry before stale revision CAS without
overwriting later edits. Different intent or identities are refused. Neither a
proposal nor Missing after uncertainty permits execution or replacement IDs.
`retain_reservation` preserves the compact fully correlated reply; its identical
retry is a read-only observation. `begin_execution` appends the exact reserved
transport identity before consumption of the same live prepared request. Every
duplicate execution append conflicts, even with identical facts. Acknowledgement
loss, observer drop and restart cannot recreate a request or permit replay.
`retain_acceptance` requires a retained execution marker and validates the native
proof against the original reservation. Identical acceptance is a read-only
observation. Conflicting acceptance is refused. A separate settlement CAS archives
the exact active chain after the destination handoff is confirmed. It preserves
newer editable content and retires at most 64 originals within the same document
limit. All custody appends advance revision separately. The strict version dispatcher reads
v1–v5 without rewriting bytes or advancing revisions. A real mutation publishes v6. Older
readers fail closed on the new version. Editable project-only selection remains
separate from a complete target; mixed versions, duplicate/unknown fields and
competing selections fail closed. Frozen intent targets remain complete and
immutable.
Freeze retains the original selection,
ordered payload and operation through later edits/restarts; another Send cannot
replace it. Missing intent fields, corrupt/future/foreign documents and unsafe
roots fail closed, never hydrate defaults over input. Unix roots must be owned
by the current user with private permissions; private atomic temporaries/documents
use mode 0600. Ancestor permissions are not changed. Nonregular documents, including
symlinks, are refused; Unix no-follow/nonblocking open and descriptor checks keep
a FIFO replacement from blocking the sole worker. The bounded IO worker
validates payload limits before admission, drains accepted work after observers
are dropped, and never fabricates a backend resource identity. Reload resolves
uncertain local durability; no backend creation or first-input delivery is
implemented. See [draft regressions](src/persistence/drafts/workspace_drafts/tests.rs).

File-tree choices are an additive `ClientStateV4::file_tree` preference, defaulted
only when absent in a valid document. `load_file_tree`/`apply_file_tree` and
`ClientPreferenceCoordinator::schedule_file_tree` share the existing client
writer. Narrow patches reread and validate the document, preserving appearance,
fonts, syntax and workspace snapshots in either coalescing order. They do not
write backend authority or bypass corrupt/foreign input. See
[file-tree regressions](src/persistence/preferences/client_store/remote/tests/file_tree.rs).

## Client presentation Store foundation

[`persistence::client_store::ClientStore`](src/persistence/client_store.rs) opens one
writer per client data directory and is cloned into windows and Settings. Its
only document is `client-presentation/presentation.json` (schema 2); it takes
`presentation.lock` in that private namespace. Missing data reads as defaults.
Corrupt, foreign, duplicate-key, or oversized data fails closed. No legacy
state, drafts, history, or pending operations are read or rewritten.

`Selector` reads and watches one exact key (Settings, workspace layout, project
order, or logical window navigation). The atomic watch baseline and coalescing
updates are accepted memory values, not disk events. Layout stores split/pane/tab
identities, visible and parked tabs, region placement/order/visibility/preferred
size, Inspector page, and Files expansions. The controller assigns stable local
window/layout element IDs and submits only resolved layout changes with a revision
and epoch. Local archive clearance strips all tab references and affected window
selections, retains geometry, and fences further edits until explicitly reenabled.
The controller owns registry lifecycle correlation, resource cleanup, editor
confirmation, and current project membership/visibility; the Store does not infer
any of those facts. A window's accepted navigation revision can fence its own
pending navigation; it is not a service or observation generation.

`submit` accepts into memory immediately. Hosts can pre-lock and validate
via `ClientStore::prepare`, then attach the writer to their shared Tokio
runtime (`start_on` / `open_on`) so disk turns run on its blocking pool
without parking an idle thread. The single writer coalesces full snapshots
and confirms `SaveTicket` revisions only after successful atomic replacement
and sync. An older write cannot mark a newer revision durable.
A failure leaves accepted values dirty and pauses saves until explicit `retry`,
which saves the latest snapshot without resubmitting the patch. Stop submissions
before a deadline-bounded exit `flush`; timeout does not cancel accepted work or
confirm durability. The writer uses the existing Unix private IO and process lock,
with no weaker non-Unix fallback. No product route uses this foundation yet.

## Files original-operation journal

`FileOperationJournal` is a blocking daemon/worker API, not client persistence or
an execution grant. It requires a dedicated absolute private root, pins its
directory handle, uses no-follow private regular documents and stable process
locks, and persists the immutable intent before a fresh owner may begin. The
non-cloneable lease spans effects and receipt durability. Duplicate/recovered
Prepared records are query-only; abandoned InFlight becomes durable Unknown only
after exclusive acquisition proves there is no live executor. Failed writes
poison in-memory execution permission, including uncertain post-rename syncs.
Completed/Refused/Unknown are never reset or replayed. Existence/watch events do
not prove success. The current namespace is backend-wide shared-token authority,
not authenticated per-client isolation; raw credentials are never persisted.
Serialized directory evidence cannot recreate a live grant.
[Live directory captures](src/files/service/live_create.rs) retain the root and
parent handles, validate freshness before an exclusive regular-file create, and
bind the exact intent to the journal lease before effects. File and parent syncs
precede a Completed receipt; post-effect uncertainty remains Unknown, not a
cleanup/existence-based success claim. Directory intent is durably Unsupported
until exact-created-identity publication is available. Daemon origin/generation
grants and its typed route consume this service separately from editor Save;
the separate client custody store is implemented below, but feature/dialog
integration is still pending and creation controls stay unavailable.
See [journal regressions](src/persistence/file_operations/tests.rs) for killed
process recovery, Busy custody, strict damaged-input refusal and sync uncertainty.

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-store
cargo ckt -p octarium-store
cargo nextest run -p octarium-store --lib
```

Composer documents keep text-file attachments in the existing session-drafts-v1
namespace, with additive default-empty `prompt_files`, `steer_files` and
`follow_up_files` fields. Missing fields hydrate old documents unchanged; empty
fields are omitted. A document containing files requires the new reader (older
strict readers refuse unknown fields rather than dropping payload). File contents,
duplicate order and queue-import proofs participate in the same CAS/immutable
transaction and durable receipt; no second draft store is introduced.

Queue imports additionally retain `receipt_imported` (canonical direct item/Stop
receipt) and `claimed_imported` (late claim) proof namespaces, each default-empty
and omitted when empty. The legacy `imported` list is retained without inventing
an origin. `SessionDraftPersistence::commit_document` atomically commits the
complete document and fails closed on unsupported custom ports. Older ordinary
payload commits preserve both proof sets; old strict readers refuse nonempty
new fields rather than dropping them. No wire schema or second store is added.

## First-Send reservation foundation

The canonical registry document is `BackendStateV5`; `BackendStateV2`,
`BackendStateV3` and `BackendStateV4` remain source-compatible aliases, not old
serializers. Strict v1–v4 readers reject mixed/new fields and preserve names,
bindings, membership epochs, generation and revision without writing. Every
subsequent backend write emits v5 at the same `backend-state-v1.json` path.
Required `provisioning`, `provisioningDispatch` and `provisioningNativeAcks` lists
cannot default away originals, consumed dispatch slots or native evidence. Only
v1/v2 documents retain their 1 MiB read limit; v3–v5 use a separate 32 MiB budget
(client/activation budgets are unchanged),
including complete pretty-serialized overhead.

[`reserve_workspace_original`](src/workspaces/api/provisioning.rs) commits the
original/client correlation, placeholder name, workspace/session membership,
epoch, immutable agent and requested/effective settings in one existing adapter
transaction. The trusted host preflight runs outside both registry locks and may
read a snapshot; those observations are not authority. After the callback, the
committing transaction revalidates backend/project registration, destination,
duplicate/conflict and capacity before admission. The lane does not mutate the
project agent default. The ledger holds at most 64 originals, never evicted.
Those are separate from the existing 16-live-workspace bound: each reservation
also inserts a live Placeholder, so reaching 64 requires removing destination
workspaces while retaining originals. The 64-record/32 MiB budget refusals are
`Oversized`; the existing live-workspace cap remains `Unsupported`. Exact
duplicates return the original without a registry write or new permission; any
changed intent/proposal conflicts. Deleted destinations do not erase originals
or make duplicate reservation recreate them.

Caller-proposed workspace/session IDs must be allocated once and retained with
the immutable original through uncertain IO. Missing observations never authorize
new IDs, automatic retry/reconciliation or Execute. The atomic writer's synced
temporary file, rename and platform-supported generation-directory sync are the
durability receipt; exact duplicates reread the retained record without a second
write or directory sync.
The existing process write mutex is NOT cross-process locking: this foundation
requires the existing exclusive backend registry-owner premise; independent
processes must not write the same generation concurrently. Reservation itself
performs no startup or delivery; the separate daemon executor consumes a newly
won slot. Client draft handoff and first-Send UI wiring remain pending.
See [reservation tests](src/workspaces/api/tests/provisioning.rs).

### Durable dispatch-slot consumption

`WorkspaceRegistryAdapter::arm_workspace_dispatch` requires the exact retained
reservation and revalidates its live project, workspace ownership, session
membership epoch and effective agent in the same locked transaction. Unrelated
registry writes and naming do not invalidate the membership fence. A new
append-only `WorkspaceDispatchArmed` observation preserves the original immutable
Reserved record. Only the call that receives a successful NEW durable write
acknowledgment returns a private, non-Clone/nonserializable
`WorkspaceDispatchWinner`; it is not reconstructed by Inspect, a duplicate call
or restart. It is dispatch-slot custody, not a runtime lease, acceptance or Send.

`AlreadyArmed`, winner drop, deleted destinations and uncertain write receipts
never reset the marker or create another winner. `workspace_dispatch_armed` is
read-only; Missing after uncertain I/O is not permission to automatically arm or
send. The store implements no nondelivery retry, runtime executor, draft handoff
or UI Send. The daemon executor consumes the private winner through the service
and independently fences the current service/member/runtime before any effect.
`WorkspaceDispatchWinner::with_current_member` consumes the winner against its
original registry adapter. It rereads activation, the exact original/marker and
live membership under the process writer lock, holding that authority through
one callback. This blocking disk operation belongs on a trusted background
worker, never a UI/service event pump. The callback must be bounded, nonblocking
and non-reentrant into registry IO, and must still fence its own service/runtime
lease. Callback error, refusal or panic cannot return another winner. This is
connected to the sessions dispatcher through the service-owned intake. Markers
retain strictly increasing commit revisions; read-only v3 migration supplies an
empty marker list. Old strict readers refuse newer versions instead of discarding
them: binary rollback requires the retained
pre-upgrade document, never an automatic downgrade or ledger reset. See
[dispatch controls](src/workspaces/api/tests/provisioning/dispatch.rs).

### Durable historical native acknowledgement

`WorkspaceDispatchWinner::with_current_member_recording` returns original-adapter-
and generation-bound, non-Clone/nonserializable `WorkspaceNativeAckRecorder`
custody after a live-fenced transport send. This is not acceptance proof. Only
the trusted service’s exact positive native Prompt correlation may produce the
private proof whose consuming `record_native_ack` calls the blocking recorder on
an IO worker. Recording rereads activated state and atomically appends the
validated `WorkspaceNativeAckReceipt`; transport admission, decoding a receipt,
marker observation and restart cannot mint recording custody.

The required v5 `provisioningNativeAcks` ledger is append-only, bounded by the
existing originals/dispatch and whole-document budgets. Historical backend,
destination, full-range decimal-string service epoch, runtime generation, opening
incarnation, native request and both original/dispatch revisions must correlate.
An identical receipt is a no-write read; conflicting evidence cannot overwrite it.
History survives resource removal and reopening without granting a current lease.
Read-only v1–v4 migration supplies an empty ACK list; uncertain writes remain
Unknown and never permit replay. Execute/Inspect prefer durable history over
process-local Pending/Unknown and marker-only fallback, including after restart.
This does not settle the client draft or prove whole-task completion. See
[native ACK controls](src/workspaces/api/tests/provisioning/native_ack.rs).
