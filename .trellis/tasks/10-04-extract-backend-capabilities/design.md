# Headless services and UI capabilities

## Baseline and change boundary

Plan against `main` at `8c659c5`, as described in
[the source review](./research/main-8c659c5-boundary-review.md).
`SessionRuntimeHost`, session state and `RuntimeSupervisor` are already headless;
GPUI still schedules their start/poll/stop work and close/switch acknowledgements.
Move that authority into one local service owner, then migrate UI consumers and
their crates. Preserve the already accepted Serde behavior and module layout.

Introduce `minipi-api` with domain/Serde and standard-library dependencies only.
It must not depend on backend, Pi, GPUI or a network adapter. `LocalBackend`
implements its contract; desktop owns the service lifetime. UI controllers own
retained view entities and client presentation, not process drivers or mutable
authoritative backend state.

```text
crates/
├── minipi-api/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── backend.rs
│       ├── commands.rs
│       ├── queries.rs
│       ├── events.rs
│       ├── snapshots.rs
│       ├── capabilities.rs
│       └── error.rs
├── minipi-backend/
│   └── src/
│       ├── backend.rs
│       ├── sessions.rs
│       ├── sessions/
│       ├── files.rs
│       ├── files/
│       ├── workspaces.rs
│       ├── workspaces/
│       ├── persistence.rs
│       └── persistence/
├── minipi-sessions-ui/
├── minipi-files-ui/
├── minipi-workspace-ui/
└── minipi-ui/                      # only actual shared components/theme
```

The [parent target tree](../10-04-workspace-remote-refactor/design.md#later-target-tree)
expands the feature modules and desktop shell. All four added members own their
manifests and tests. Preserve `foo.rs` module entries and the root desktop target.

## Service requests, subscriptions and receipts

The service contract uses these responsibilities; B0 compiles and tests their
concrete payloads before any consumer migrates:

- `Backend` is a shared, transport-independent handle. It exposes identity,
  capabilities, typed command/query submission, snapshot-plus-subscription and
  cancellation. The caller never acquires the supervisor mutex.
- Submission is nonblocking and returns a `RequestHandle` only after admission
  to the bounded service queue. Full/closed queues return structured errors;
  they are not accepted operations. Handles support nonblocking result polling
  and bounded waiting off GPUI. No public Pi request envelope is exposed.
- Backend owns request correlation, runtime generations, start reservations,
  deadlines, accepted-command receipts, deferred prompts and terminal outcomes.
  Dropping a request handle does not replay or cancel an admitted mutation.
- Cancellation before execution reports cancellation without effects. Once an
  operation has been accepted downstream, cancellation reports too-late or
  uncertain outcome as appropriate. Stopping execution is a separate explicit
  operation; generic cancellation cannot claim to undo a prompt or disk write.
- Snapshot/subscription bootstrap occurs at one service revision so updates
  cannot disappear between the initial snapshot and listener registration.
  Subscription events carry stable resource identity and an ordered cursor.
- Subscription buffers are bounded. Overflow marks the subscriber as requiring
  a fresh snapshot rather than silently presenting stale state. Request outcomes
  remain separately correlated; stream overflow cannot erase stop acknowledgements.
- Subscription drop unregisters observation. It does not become a product tab
  close or stop the last process. Wake callbacks run outside service locks and
  only schedule the GPUI adapter; they cannot mutate entities from workers.

Use the current standard-library channels and worker seams. Do not introduce
Tokio or a wire protocol to solve this local ownership problem. Reuse domain
models and the accepted Pi decoding inside backend; relocate neutral public
payloads only where the API dependency direction requires it, with compatible
facade re-exports. UI consumes service/domain values, not `RpcResponse`,
`RuntimeSupervisor` or raw Pi discriminator tables.

## State and local lifetime

Backend owns authoritative conversations/settings, resource generations,
reservations, queues, draining and contained file/workspace operations. Extract
client presentation and unsubmitted drafts from the current combined retained
resource. UI maintains a retained projection, with selections, disclosure and
scroll anchors preserved; it is not a second authority for backend mutations.

Keep local behavior explicit:

- Opening saved history and changing dormant model/thinking selection do not
  start Pi. First prompt captures the selected argv and is sent once.
- Product close still asks Stop and Close or Cancel for active work. Idle
  release follows the existing grace predicate. View disappearance alone does
  not execute either decision.
- Workspace/native close prepares all owners, collects decisions, revalidates
  tokens/generations/revisions, captures outgoing state, then commits teardown.
  Stop failure after commit remains partial teardown; it is not rollback.
- Backend retains ownership until the exact generation stop/drain receipt is
  observed. Desktop shutdown uses the existing bounded finalization policy;
  missing workers, failed schedules and timeouts cannot become success.
- Persisted identity is independent of an endpoint or process address. Create
  the local `BackendId` once and retain it in backend state. Public resource
  references include `(BackendId, WorkspaceId, SessionId/FileId)`; each service
  lifetime also scopes request/subscription revisions so stale results fail.

## Client/backend metadata split

The old `UiStateV3` reader remains an explicit migration input reader. New
client/backend documents have separate schema versions and filenames; a v1
backend document does not re-enable retired v1 GUI metadata.

| Existing data | New owner |
| --- | --- |
| appearance, theme preset, locale | Client state v4 |
| active workspace selection | Client backend-scoped reference; valid None remains unselected |
| project/workspace ordering | Backend-scoped client navigation preferences |
| project/workspace definitions and contained roots | Backend state v1 |
| dock, navigator and expanded-directory snapshots | Backend-scoped client snapshots, preserving neutral dock payloads |
| unsubmitted file/composer drafts and presentation | Client feature state; existing draft input retained |
| Pi JSONL/history | Pi-owned input; backend reads it and never rewrites it |

Migration writes a new generation containing client and backend documents,
syncs both and their directory, then atomically publishes an activation manifest.
Before that publication the valid original v3 document remains the selected
input. Crash/failure before publication must not adopt a half-migrated state.
After publication validate the pair, schema versions and backend identity before
hydration. Preserve unavailable selected workspaces; do not fall back to cwd.

Keep the original v3 bytes and `drafts-v1` data readable for rollback. New writes
go to the new owners, not back to the old document. An older binary sees the
original snapshot; synchronizing later changes back to v3 is outside B4's
rollback-input requirement. Draft migration copies validated data into a
backend-scoped client namespace and retains the original; do not rename or
delete the rollback input during activation. Repeat startup is idempotent.

Preserve bounded reads, validation, quarantine, write-disable-on-quarantine-
failure and 300 ms coalescing. Backend registry mutations must durably complete
before client preferences rely on them. Flush both relevant owners during close
within one total deadline; partial persistence is reported, never hidden.

## Feature handles and dependency direction

Freeze narrow session/file handles before B3. Handles accept a backend service
handle, workspace identity and client persistence adapters, expose panel
open/focus and staged close coordination, and publish feature events. Keep their
entities, view models, dialogs and subscriptions inside their owning crate.
Client draft/presentation persistence adapters belong to the feature/client
boundary, not the server API. Desktop supplies their storage implementations.

Workspace UI composes these handles and owns dock/navigation/switch views.
Session/file features never import workspace or desktop. Shared `minipi-ui`
owns reused components and themes; it must not depend back on a feature. Desktop
composes all features and chooses `LocalBackend`.

```text
desktop -> workspace-ui, sessions-ui, files-ui, shared-ui, backend
workspace-ui -> sessions-ui, files-ui, shared-ui, api, domain, i18n
sessions-ui/files-ui -> shared-ui, api, domain, i18n
backend -> api, domain, pi
api -> domain, serde
shared-ui -> domain, i18n, GPUI
pi/i18n -> domain
```

Retain restricted visibility inside each moved tree. Add selected public
facades instead of exposing nested implementation modules. Move tests, catalogs
and fixture registrations with their owners; do not recover dependency
`cfg(test)` items using a hidden production feature.

## Rollout and rollback

Approve the refreshed plan before `task.py start`. First establish the API and
headless service tests, then integrate the local lifetime and metadata handoff.
Move session/file UI only after the integrated adapter passes, and move
workspace/shell last. Keep one writer for shared registration and one Cargo
owner per target. Component parallelism is an execution option, not authority
to launch workers before activation.

Capture source, lock resolution and isolated data before implementation. Only
the integration owner updates local Cargo package records; external versions,
checksums and registry GPUI remain unchanged. Rollback restores task-owned
source and selects the preserved input; it does not revive processes already
stopped or undo an explicitly completed disk write.

Automated acceptance uses Rust/GPUI TestPlatform windows under the current
quality contract. Native launch/interactions remain separately unverified unless
explicitly exercised; the archived predecessor is not relabeled as fully accepted.
