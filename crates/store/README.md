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
[service tests](../service/src/tests/agent_creation.rs).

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
queue-transfer receipts in a private client-local namespace. The bounded worker
performs IO off the caller; accepted commits survive observer/port destruction.
Revision CAS uses a stable process lock, and an identical transaction can retry
an uncertain post-rename receipt. Directory durability is retried even when mkdir
already succeeded. Sending/clearing payloads retains import proofs. Independent
client namespaces do not share proofs; non-Unix locking is currently unsupported.
See [store regressions](src/persistence/drafts/session_drafts/tests.rs) for process-lock,
kill/restart, retained-proof and directory-sync retry evidence.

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
