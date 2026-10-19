# B0-A public interface freeze

The declaration source is `crates/minipi-api/src/lib.rs` and its public modules.
B1-E and B1-M implement this interface; B2-L supplies the desktop adapter.
This note freezes storage and feature interfaces before those owners start.
It does not activate migration, start Pi, or claim native/installed-SDK acceptance.

## Service and resource contracts

`BackendHandle = Arc<dyn Backend>` is shared. `Backend::{command, query}`
return typed `RequestHandle<CommandResult/QueryResult>` after admission.
`identity` returns a stable `BackendId` plus a fresh service `epoch`.
Backend storage creates the local identity once; reopening a store retains it.
Epochs must differ across service lifetimes, including rapid restarts. They are
not endpoint addresses. `WorkspaceKey`, `SessionKey`, `FileKey`, `RuntimeLease`,
`RequestId`, `PreparationToken` and `EventCursor` provide their respective scopes.
Validate the backend/epoch before resource lookup, cancellation, outcome lookup
or release validation. A stale generation cannot satisfy a release receipt.

The API covers the current operations in controller commands/settings/opening/
lifecycle, file service/editor I/O, and workspace registry/service. `OpenSession`
and dormant settings operations read history/catalogs without starting Pi.
`Prompt` captures effective selection at actual start; backend owns reservations,
deferred prompt versions, accepted receipts and history read coalescing.
`PromptMode` preserves Prompt/Steer/FollowUp intent. `Delivered` reports downstream
acceptance, not agent settlement. `StopWork` correlates clear-queue before abort.
`ReleaseSession` reports only exact-generation stop/drain completion.
Product tab close uses PrepareSessionClose/CancelSessionClose/CommitSessionClose;
preparation captures a generation or a dormant None without releasing resources.
These operations are distinct from dropping observation and from StopWork.
`RespondToExtension` has a typed Text/Confirm/Cancel answer and requires a current
lease and unexpired request. UI never constructs a command discriminator table.

`Settings` retains Refresh/Retry/Model/Thinking intents. The worker validates
capabilities, lifecycle and single-flight context, then sequences setter ack,
state, model-bound levels and history. Retry reads only after uncertain delivery.
Thinking names and model identities stay verbatim. Existing Pi DTO decoding,
unknown metadata/raw values, absent/null/wrong-type behavior and reducer defaults
remain in Pi/domain. API snapshots expose the typed domain projection, including
hidden/raw fallback data, through `ConversationSnapshot`; they exclude drafts.
`SessionSnapshot.transcript` carries the original source/stream revisions,
active/retained epoch semantics and verified sparse completion handoffs.
BlockIdentity, StreamEpoch and CompletionHandoff declarations now live in domain
with compatible backend re-exports. Backend retains the production tracker and
its existing tests; `TranscriptRevision::snapshot` copies its public projection
without exporting its private epoch allocator. B2/B3 must consume these stamps
when retaining disclosure and source/display identities.

`ResolveFile` performs live containment/canonical identity resolution before
panel lookup; lexical `WorkspaceFileId` alone never authorizes an open. Optional
directory path `None` means root. Saves retain expected fingerprints, newline
encoding and explicit confirmed recreation. Results echo file and generation.
Save failures after replacement must remain errors/uncertain outcomes; they
cannot be interpreted as an unmodified disk. `FileFingerprint` and `LineEnding`
now have one declaration in domain with the old backend service facade retained.
No original test moved or changed.

## Admission, cancellation and observation

`RequestQueue::admit` gives the backend an observer and a separate `Completion`.
Retain completion in the outcome/cancellation registry before returning the
observer to UI. `submit` is a convenience when that registry is unnecessary.
Queue-full/closed/busy admission returns an error with no public operation ID.
Sequence exhaustion closes admission. Requests are scoped to one service epoch.
`begin_execution` must succeed before effects; it returns false after queued
cancellation and prevents repeated execution. `downstream_accepted` changes the
cancellation response to TooLate. During execution cancellation reports
OutcomeUncertain without interrupting or undoing work. Terminal completion is
write-once. Retained outcomes must be bounded by the backend; eviction returns
Expired and never triggers replay. Shutdown resolves outstanding operations
with a structured failure/unknown outcome before dropping the owner.

`RequestHandle::try_poll` uses try-lock and returns Busy on contention.
`wait_timeout` is for headless/worker callers. Handle drop has no execution effect.
Only the worker/control side can complete an operation. Client `Backend::cancel`
routes to retained completion; explicit StopWork/ReleaseSession remain separate.

`EventHub` commits state and listener registration under one revision barrier.
`Bootstrap` provides the matching snapshot and cursor. Production composition
must use this barrier to form `BackendSnapshot.cursor`; never register listeners
after independently reading state. Backend resource filtering occurs within the
same barrier, and a global revision may have gaps for a filtered observer.
All emitted events carry an ordered service-scoped cursor and typed resource
identity. Buffers have nonzero finite capacity. Overflow discards queued deltas,
marks sticky ResyncRequired and suppresses further deltas for that observer.
Recover by dropping the old subscription and acquiring a new bootstrap.
Request outcomes are separately retained; an overflowing stream cannot erase
stop receipts. Wake callbacks run after locks are released. Drop unregisters
observation and does not close a product panel or release a runtime.

Local lifetime policy is explicit in `Capabilities::lifetime` and
`LocalLifetimePolicy::desktop()`: 5-second idle grace, 750 ms stop timeout,
30-second settings deadline, 300 ms persistence coalescing and one 2-second
finalization deadline. The sources are shell/background, controller,
resource/settings and shell/close. B1-E retains the existing idle predicate and
protects prepared sessions from idle release. No remote retention policy
is selected here. Prepare/approve/validate/cancel/commit release operations retain
the exact token, revision and captured generations. Commit is non-cancellable;
failed stops after another resource releases report PartialTeardown.

## Metadata schema for B1-M

Storage retains the existing v3 document and `drafts-v1` byte-for-byte.
New documents live under `generations/<generation>/`; generation names are
nonempty ASCII letters/digits/hyphen only, at most 128 bytes. They cannot be
absolute paths or contain separators. Use fresh names, never overwrite an
activated generation. All new wrappers use camelCase with deny_unknown_fields.
Schema versions are explicit required integers. Validate versions, generation,
backend identity, bounded reads, registry invariants and snapshots before hydration.

| File | Required concrete fields |
| --- | --- |
| `backend-state-v1.json` | `version: 1`, `generation: String`, `backendId: BackendId`, `revision: u64`, `projects: HashMap<ProjectId, ProjectMetadata>`, `workspaces: HashMap<WorkspaceId, WorkspaceDefinition>` |
| `client-state-v4.json` | `version: 4`, `generation: String`, `appearance: AppearancePreference`, `themePreset: ThemePreset`, `localeOverride: Option<String>`, `activeWorkspace: Option<WorkspaceKey>`, `backends: Vec<ClientBackendState>` |
| `activation-v1.json` (store root) | `version: 1`, `generation: String`, `backendId: BackendId` |

`ClientBackendState` has required `backendId: BackendId`,
`projectOrder: Vec<ProjectId>`, `workspaceOrder: Vec<WorkspaceId>` and
`snapshots: HashMap<WorkspaceId, WorkspaceSnapshot>`. Retain the existing neutral
`WorkspaceSnapshot`/dock schema and its validation, including original leaf bytes,
f32 geometry and missing/null/default distinctions. Client entries are unique by
backend ID. The initially local backend document matches the activation identity;
other client backend namespaces may be retained but are not hydrated from it.
No order, selection, dock, runtime state or drafts enter backend metadata.

Migration supplies current defaults for missing optional v3 preference values;
the new schema writes complete required fields, including explicit null options.
`activeWorkspace = None` stays unselected. Unavailable roots preserve their
selection and metadata and never fall back to cwd. V1 backend storage does not
revive retired V1 GUI input. Pi JSONL/history remains unchanged and Pi-owned.

Draft copies belong under
`generations/<generation>/client-drafts/<backend-digest>/<workspace-digest>/`,
where each digest is lowercase hex SHA-256 of the exact identity UTF-8 bytes.
This bounds namespace segments to 64 ASCII bytes. Retain existing hashed file
names, draft identity payload/validation and original
`drafts-v1`; do not move or delete it. The generation's client draft namespace
must be copied durably before activation. Backend records never contain draft text.

Write and sync both documents and copied drafts, sync the generation directory,
then publish the root activation manifest by synced temp-file rename and sync
the root directory. Until publication the original v3 input is selected. After
publication validate the complete pair before applying either owner; incomplete
or invalid activated pairs follow preservation/quarantine and write-disable
policy, with no partial hydration. Repeat startup is idempotent. Client writes
depend on durable backend registry changes. Flush both owners under the existing
single total finalization deadline and report partial failure. Preserve original
v3/drafts for older-binary rollback; later state is not synchronized back to v3.

## Feature handles for B3

These signatures belong to the future owning UI facades, not minipi-api. GPUI
entities, dialogs, selection, scroll anchors and subscriptions stay private.
The handles are retained per backend/workspace, supplied by desktop/workspace.
They never import desktop/workspace implementation modules.

Both facades export `SessionFeatureHandle` / `FilesFeatureHandle` with
`new(backend: BackendHandle, workspace: WorkspaceKey, persistence: Arc<dyn
SessionClientPersistence/FilesClientPersistence>, window: &mut Window, cx: &mut App) -> Self`.
The constructor creates retained feature state without starting Pi. Desktop
implements each owning feature's persistence trait; it accepts scoped typed
client draft values and provides asynchronous load/store/flush tickets. It does
not expose a server document or arbitrary filesystem path to a feature.

`FilesClientPersistence: Send + Sync` has
`load(&FileKey) -> Result<RequestHandle<Option<FileDraft>>, BackendError>`,
`store(&FileKey, FileDraft) -> Result<RequestHandle<u64>, BackendError>`,
`remove(&FileKey) -> Result<RequestHandle<u64>, BackendError>` and
`flush(Duration) -> Result<RequestHandle<u64>, BackendError>`.
`FileDraft` and `DraftSourceState` retain the exact declarations currently in
backend persistence/drafts, including workspace/file identity, revision, text,
optional baseline pair, line ending and source state. Move their neutral
declarations to domain/client ownership with compatible facades before a feature
uses them; validation and storage remain with their owner. Backend-scoped key
validation happens in the adapter. Do not add a files-to-backend dependency to
recover these types.

`SessionClientPersistence: Send + Sync` has
`load(&SessionKey) -> Result<RequestHandle<Option<ConversationDrafts>>, BackendError>`,
`store(&SessionKey, ConversationDrafts) -> Result<RequestHandle<u64>, BackendError>`,
`remove(&SessionKey) -> Result<RequestHandle<u64>, BackendError>` and
`flush(Duration) -> Result<RequestHandle<u64>, BackendError>`.
`ConversationDrafts` is the existing domain Prompt/Steer/FollowUp value. Existing
session drafts remain transient unless already persisted by an accepted path;
the desktop adapter may retain them in memory. This interface does not authorize
new disk persistence. Presentation/disclosure/viewport state stays in retained
feature entities; it is not newly serialized through these adapters.

| Handle | Public methods |
| --- | --- |
| Session | `open_or_focus(SessionKey, OpenIntent, &mut Window, &mut App)`, `prepare_close(CloseBatchId, &mut App)`, `approve_close(CloseBatchId, SessionKey, CloseDecision, &mut App)`, `cancel_close(CloseBatchId, &mut App)`, `validate_close(CloseBatchId, &App)`, `commit_close(CloseBatchId, &mut App)`, `release_progress(CloseBatchId, &App)` |
| Files | `open_or_focus(FileKey, OpenIntent, &mut Window, &mut App)`, `begin_close_batch(CloseBatchId, &mut App)`, `next_batch_close(CloseBatchId, &mut Window, &mut App)`, `batch_close_approved(CloseBatchId, &App)`, `cancel_close_batch(CloseBatchId, &mut App)`, `validate_close_batch(CloseBatchId, &App)`, `commit_close_batch(CloseBatchId, &mut App)` |

Open methods return `Result<(), FeatureError>` and schedule retained opening.
`OpenIntent::{Explicit, Restore}` preserves saved-slot selection semantics.
Preparation/validation/commit return `Result<(), FeatureError>`; approval queries
return bool; next-file decision returns `Option<FileKey>`; release progress
returns the API `ReleaseProgress`. `CloseBatchId` is service/workspace-scoped with
a monotonic sequence. File approvals retain edit revision and reject in-flight
writes. Session approvals retain exact generation and API preparation token.
Cancellation keeps resources; commit occurs only after all owners validate.

Each handle supplies `subscribe(Arc<dyn Fn(FeatureEvent, &mut Window, &mut App)>)`
returning a retained GPUI subscription. Feature event variants are
`PanelOpened { key, panel: Entity<SessionPanel/FilePanel>, intent }`,
`PanelClosed { key }`, `Changed { key }`, and `ReleaseChanged { batch }`.
Panel types are public opaque facade types implementing the dock-facing trait;
their nested view models/controllers remain private. Workspace composes these
events into dock and navigation; saved-slot arrival never forces Restore focus.
Client persistence concrete DTOs remain owned by feature/client adapters and
must preserve existing draft format and presentation identities when moved.

## Test inventory and remaining acceptance

The new API integration suite owns admission/full/closed, pre-execution cancel,
too-late/uncertain cancellation, write-once completion, dropped-ticket retention,
bounded wait, bootstrap barrier, overflow/resync, independent outcomes,
out-of-lock wake, unsubscription, scoped identity and close/drain controls.
Original tests remain in their current owners with all assertions unchanged;
test move inventory: zero moves. B1/B2 must test real service operation paths;
these API primitive tests do not establish runtime ownership, filesystem work,
migration durability, UI routing, native interaction or actual installed SDK behavior.

The B0-A gate passed with 14 API tests, 157 backend tests, 14 domain tests and
22 existing Pi/domain projection tests. Workspace all-target check, touched-crate
strict Clippy, workspace formatting and headless dependency inspection passed.
The lock comparison retained all 880 external records and six existing local
records; only the new API local record was added. Complete logs, actual exits,
source fingerprints and staging preservation are recorded outside the checkout
under `/Users/texas/Workspace/.minipi-ui-recovery/b0-a-evidence/`.
The added backend test
`api_transcript_snapshot_preserves_sparse_production_completion_and_epoch`
drives the existing event path and checks generation, epoch, sparse block index
and snapshot retention. All original provenance assertions remain unchanged.
