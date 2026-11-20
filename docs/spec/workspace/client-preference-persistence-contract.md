# Activated client preference persistence

[Workspace contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Apply this contract to appearance, preset and locale changes, split-store adoption,
worker failure reporting, workspace dock closure and final close. The live owners are backend
`persistence/preferences/client_store.rs` and `persistence/split_store/coordinator.rs`, and UI
`ui/shell/persistence.rs`, `ui/shell/close.rs`, `ui/settings/appearance.rs` and
`ui/settings/locale.rs`. Activated workspace dock snapshots share the client
writer; drafts retain their existing path. This seam does not complete B4.
The original v3 input remains rollback-readable.

## 2. Signatures

These are existing signatures, with receiver types shown explicitly:

```rust
ClientPreferenceStore::new(paths: SplitStorePaths, generation: impl Into<String>) -> Self
ClientPreferenceStore::load(&self) -> Result<ClientPreferences, ClientPreferenceError>
ClientPreferenceStore::apply(&self, preferences: &ClientPreferences)
    -> Result<ClientPreferences, ClientPreferenceError>
ClientPreferenceCoordinator::new(store: ClientPreferenceStore) -> Self
ClientPreferenceCoordinator::schedule(&mut self, preferences: ClientPreferences)
    -> Result<u64, String>
ClientPreferenceCoordinator::schedule_workspace_snapshot(&mut self,
    snapshot: WorkspaceSnapshot, owned_sessions: Vec<SessionId>) -> Result<u64, String>
ClientPreferenceCoordinator::try_recv(&self) -> Option<PersistenceEvent>
ClientPreferenceCoordinator::flush(&self, timeout: Duration) -> Result<u64, String>
ClientPreferenceCoordinator::finalize(self, timeout: Duration)
    -> ClientPreferenceFinalizeOutcome
AppView::schedule_client_preferences(&mut self) -> Result<(), String>
AppView::poll_client_preference_events(&mut self) -> bool
AppView::schedule_final_close_snapshot(&mut self) -> Result<(), String>
```

The resolver supplies exact paths and generation. Recovery after resolver failure
uses successful `LocalBackendHost::open`'s actual `host.paths()` and
`host.generation()`, then requires `ClientPreferenceStore::load()` validation.
The store validates its addressed pair; startup/host adoption owns activation
manifest validation. Never fabricate a generation or hydrate defaults over invalid bytes.

## 3. Data and lifecycle contracts

### Local startup before daemon admission

The native client first performs a bounded, read-only load of its existing
`client-state-v4.json` on a background worker. `read_local_document` validates
its v4 envelope, detached generation and global preference values without RPC,
creating directories, importing or writing. A missing file uses in-memory
defaults; corrupt, future or foreign bytes remain untouched and surface an error.
Only appearance, accent preset, locale, all font targets, syntax-theme choices
and material preferences are projected offline. Backend/workspace references
are not admitted by this read.

Local projection readiness is distinct from validated writer readiness. The
shell applies those global projections, including queued native theme tokens,
then releases both the runtime connection and preference opener after its next
answer commit. Even a queued reconnect cannot bypass this barrier. Online
registry validation, missing-only import and the single coordinator retain
their existing authority; early explicit choices win over both hydration phases.

### Persisted categories

`ClientPreferences` contains `appearance: AppearancePreference`,
`theme_preset: ThemePreset` and `locale_override: Option<String>`; `None` means
System. Scheduling accepts a revision, not a durable write. The worker performs
encoding and disk I/O after the existing 300 ms coalescing interval.

Syntax themes and canonical file-language overrides are additive independent
patches on this same writer, outside the unchanged three-field
`ClientPreferences` API. Follow [Syntax Resource Binding](../ui/syntax-resource-binding-contract.md)
for their read/patch signatures, pending-intent adoption, canonical validation
and retained editor contract. Ordinary preference patches must preserve these
fields and syntax patches must preserve ordinary preferences and snapshots.

Font families use the same writer through `load_fonts`, `apply_fonts` and
`schedule_fonts`, independently of the three-field `ClientPreferences` API.
`ClientStateV4::fonts` defaults when absent; `FontPreferences` stores optional
`unified`, `ui`, `terminal` and `file` names. Each area resolves its own name,
then the unified name, then its platform UI/monospace default. Never persist a
resolved inherited name. Clear choices remain explicit pending intent during
startup adoption, so a saved override cannot resurrect after an early reset.
Validate names before scheduling and the entire candidate before writing.
Coalescing ordinary preferences and font patches must preserve both in either
order. Terminal/File font changes repaint retained entities without replacing
editor state or restarting the terminal runtime.

Exterior shell materials use independent `load_materials`, `apply_materials` and
`schedule_materials` patches on this writer. `ClientStateV4::materials` defaults when
absent to `MaterialPreferences { enabled: true, intensity: 72 }`; intensity is a
validated integer percentage in 0–100, not a blur-radius setting. Existing v4
files without this additive field remain readable; old strict readers are not
promised to accept new fields. Invalid values reject hydration and writes without
repairing input. Explicit early toggle and intensity choices merge independently
with late validated hydration, while reset records both explicit defaults.
Each slider change updates the live requested preference synchronously; it need
not wait for release or a durable receipt. The existing writer coalesces these
updates. Ordinary preferences, fonts, syntax, snapshots and materials preserve
each other's unscheduled fields in either order. Full-screen/accessibility
fallback is presentation state and must not write over the user's requested
switch or intensity.

Load and apply bounded-read both addressed documents and validate schema,
generation and registry references. Apply rereads the client, overlays only these
three fields, rereads the backend registry and revalidates the candidate before
atomically replacing the same generation's `client-state-v4.json`. Preserve
selection, ordering and snapshots. Do not create a generation, publish a manifest,
write `backend-state-v1.json` or write preferences back to legacy metadata.

Workspace snapshot patches use this same worker and atomic client replacement.
Coalescing retains the newest snapshot per workspace independently of pending
preferences, so a later theme selection cannot discard a tab close. Snapshot
patches leave client ordering, selection, unrelated workspaces and unscheduled
preferences intact. Validate the entire candidate before writing. New dormant
session membership in an existing workspace enters through
`BackendStateV2::assign_session`; foreign ownership is rejected. These additions
preserve the previous client's validity and are published before the client
snapshot. Do not remove membership when a tab closes, or mutate project/workspace
definitions through this snapshot seam. Invalid snapshots publish neither file.

Dock removal uses the mounted pane's remaining tab activation. Catalog cleanup
clears a removed selection without opening another history session. A later
drain adopts the sole active registered session after the toolkit's deferred
activation; it issues no opening or focus command and does not steal a file
tab's selection. Capture the
live dock after matching close acknowledgement and remove saved per-session
state for absent tabs. Require the host and client writer to address the same
generation and client document before replacing the legacy layout path. An
independent preference writer does not own that layout; preserve the legacy
route in that case. A missing writer for the adopted host reports a save failure.
Native close also
schedules the current workspace capture on the shared client writer before
consuming it under the existing deadline.

Pre-load choices remain pending without immediate save-error text. Adoption
hydrates validated preferences and overlays explicit pending theme/locale
choices. A ready view without a writer retains the changed choice and pending
intent and reports localized `SettingsSaveFailed`. Failed startup scheduling
retains intent. Later validated adoption in the same view can save it; there is
no repair timer, and a cold restart can lose unsaved transient intent.

`poll_client_preference_events` drains worker `PersistenceEvent::Failed` through
the production update loop and reports localized save failure. A later explicit
action or successful adoption may schedule again. A failed revision never counts
as durable success.

Close freezes mutations, captures outgoing session state before release, and
schedules current preferences and one explicit final metadata snapshot. Before
committing close, schedule the current Settings preferences even when no workspace
is selected. Missing resources/writer or scheduling refusal leaves close
uncommitted. Capture the writer deadline immediately before this scheduling call;
both consumed persistence coordinators receive remaining time from that same
absolute deadline. Missing writer, scheduling failure, write error or timeout produces
`CloseFlushOutcome::Failed` under the existing window-removal policy. Preserve
combined errors; do not renew the timeout or retry from Drop. Already-started
I/O may finish later. This shared persistence deadline does not include the
separate backend-host shutdown timeout, captured once when owner retirement
begins. Neither component's expiry truncates the other's remaining budget.
The optional finalizer's `None` branch
alone returns success; production close must first pass the mandatory preference
scheduling check, which rejects a missing writer.

### File-tree presentation preferences

`ClientStateV4::file_tree` (`fileTree` in JSON) is an additive client-only
`FileTreePreferences { field, direction, show_hidden }` value. A missing field
in an otherwise valid v4 document defaults to Name/Ascending/show hidden; null,
unknown keys and invalid enum values fail closed without replacing the input.
Type means the final case-insensitive extension; extensionless files and
dotfiles without a further extension share the empty type. Sorting keeps
directories first in either direction, unknown Modified times last, then stable
name/path ties. Hiding dot-prefixed rows preserves cached expansion/watch and
editor ownership. These choices confer no disk mutation authority.

`load_file_tree`, `apply_file_tree` and `schedule_file_tree` are narrow patches
on the existing store/coordinator, outside the unchanged three-field
`ClientPreferences` API. Coalescing with appearance, fonts, syntax and workspace
snapshots preserves each independently. No backend or activation file is written.
The mounted tree waits for validated `LocalStateHandle::file_tree` hydration;
failed startup neither publishes a default tree nor saves defaults over input.
Ordinary session/editor access is not blocked by tree preference failure.

A choice is admitted to the preference worker before its absolute desired value
is coalesced into the tree actor. Refused admission changes neither value.
Rapid field/toggle changes compose against current effective state, not an old
rendered snapshot, and do not compete with the bounded disclosure queue. Request
retirement can withdraw an old tree without undoing the admitted global choice;
the next tree hydrates that choice. Admission is not durable acknowledgement.
Persistence/bootstrap diagnostics remain independent from directory/admission
errors and use the window notification policy, including failures after initial
hydration. Reopen uses only validated durable bytes.

### Backend schema and workspace naming

The activated backend document is `BackendStateV5` (`version: 5`). It retains the
physical filename `backend-state-v1.json`: do not publish a parallel sidecar that
an old reader could bypass in favor of stale authority. Both backend read paths
use the same strict, version-dispatched decoder. Valid v1–v4 input upgrades in
memory without a write; names, registry revision, membership, session epochs,
agent owners, native bindings and existing original/dispatch ledgers remain
unchanged. Each v1 name receives `LegacyPreserved`, naming revision `0` and
`autoNameSettled: true`. V2 and later require a complete `workspaceNaming` map.
The next backend mutation atomically publishes v5 at the existing path. Client
preference writes never publish this upgrade. Activation, client document, legacy
input and draft namespaces do not change. Unknown fields, future/mixed versions
and invalid registries fail closed; old strict readers refuse newer versions
rather than silently dropping authority.

Naming metadata belongs to the backend, not `WorkspaceDefinition` or writable
client preferences. `RegistrySnapshot::workspace_naming` exposes a read-only map
captured atomically with the definitions; clients must retain that exact fence
instead of inferring it from a title. `WorkspaceRegistryAdapter::workspace_naming` captures the durable
workspace naming revision; `rename_workspace(id, expected_revision, name)`
rereads the current generation under the registry write lock and changes only
its name and naming metadata. Unrelated membership changes do not stale this
fence and cannot be overwritten by rename. A user rename, including unchanged
text, sets `User`, settles automatic naming and increments the naming revision.
Stale fences return `StaleRevision`; invalid/colliding names publish nothing.
Registration uses the new registry revision as the initial naming fence so
removing/recreating the same ID cannot revive an old dialog. Existing registration
with a supplied name is user-settled. The store now separately allocates
project-local Placeholder names and reduces trusted accepted-user-text evidence
against the full workspace/session key and admission-time membership epoch.
It settles at most once, preserves user/legacy names, normalizes controls and
whitespace, and bounds the source base to 32 whole graphemes and the final name
including collision suffix to 256 bytes. Unrepresentable/empty sources defer
without writing; skipped events do not advance the durable revision. New-row
registration always assigns the current generation fence, even if a generic
mutation restores older naming metadata. This store seam does not itself prove
native acceptance or connect first-Send provisioning. Full-definition
`UpdateWorkspace` rejects changed names with
`NameMutationRequiresCas` rather than accepting a stale membership replacement
masquerading as rename.

`Command::RenameWorkspace { workspace, expected_revision, name }` crosses the API
and schema-14 wire as one name-only operation. The full backend/workspace key is
validated before a preselection daemon command strips the local ID; a composed
service also validates its exact workspace scope at admission and execution and
obeys retirement. `WorkspaceRenamed` returns that full key, the committed name,
committed naming metadata and the independent global registry revision. Registry
publication carries the same naming fence; retained outcome reads preserve the
original receipt. If publication fails after the durable registry commit, close
the failed event stream instead of returning an apparent mutation failure or
admitting a fresh bootstrap with stale registry state. The committed receipt
remains authoritative and readable through retained outcomes. Wire decoding requires an exact complete naming map and rejects
unsettled/non-user/zero-revision rename receipts, invalid names and naming
revisions beyond the receipt's global revision. Older peers fail schema
negotiation rather than supplying a guessed fence. The NSH sidebar captures its
exact row without selecting it. The command opens a retained naming dialog and
captures the original service/request/workspace/naming fence, not a later selection.
The window owns the form signals even after the originating context menu closes;
a replacement form retires its predecessor's callbacks. The dialog trims input,
distinguishes invalid and project-local duplicate names, and leaves native marked
text editable while blocking submission/cancellation during composition.

Preparation reserves the original request identity before the single off-UI
execution. `registry.command` retains typed command outcomes on that captured
lane; receipt checking never selects a replacement lane or resends the mutation.
Only an exact committed rename receipt updates the label. Pending/Unknown forms
may be dismissed and reopened through the header status action; dismissal does
not cancel, settle or permit another rename. A late hidden success does not steal
focus. This bounded workspace UI mount does not implement session/terminal alias
renaming or prove first-message acceptance or native OS input/focus behavior.

Original rename custody is partitioned by BackendId, not profile label, endpoint
or a replacement service epoch. Another backend may proceed while the first
original is Unknown; the same backend cannot bypass it by reconnecting. The runtime
retains at most eight unresolved originals without eviction. Unsent mailbox work
is refused on shutdown, and preparation rechecks stop/request fences before
dispatch. Started executors retain their ticket independently of BackendOwner and
worker lifetime. A late original receipt cannot publish into another service.

### Client file creation

The client keeps the immutable creation intent and its observed result in memory
only. It does not write a client ledger, discover past operations, or restore file
creation history after restart. The daemon retains its own effect journal for
idempotency and receipt inspection.

A separate pool allows at most eight preparations, one per backend. It owns the
non-cloneable directory grant and acquired workspace off the UI thread, and
captures the selected directory before asking for a name. The conservative
25-second deadline starts before Capture. Invalid names and Busy execution
admission preserve the existing grant and deadline. Confirmation consumes that
grant once after validating the captured target; expired or withdrawn work
cannot dispatch. There is no automatic confirmation, retry, or recapture.

The window-owned form never trims file names. Losing the target revokes
confirmation without interrupting native marked text. Hiding withdraws only
unsent work; admitted work and its original remain available to the window.
Explicit resume rotates the presentation token without recapturing authority.
Close confirmation waits behind the visible naming form. Hidden completion does
not reopen the form or restore stale focus.

After execution finishes, the form can explicitly check its in-memory original
with the matching backend, including after reconnecting. The form reserves one
query before mailbox admission and keeps it reserved until settlement. Polling,
reopening and navigation do not query or resend. The window validates the full
original and retains the strongest receipt; Missing, Busy, Unknown and query
errors do not overwrite a confirmed terminal receipt.

An exact Completed receipt can schedule one best-effort refresh of the original
parent while its browser scope remains current; later selection cannot retarget
it. New folder remains disabled with an Unsupported reason.


### Local pre-workspace drafts

> **Superseded.** The client no longer persists a pre-workspace draft, window
> document catalog, lease or provisioning custody. The new-workspace page keeps its
> form in memory and the first send is one in-memory Reserve then Execute
> (`runtime/provisioning.rs`). The text below describes the removed design and is
> kept only until this section is rewritten.

`WorkspaceDraftPersistence` is client-owned, separate from the activated backend
registry and from real-session composer drafts. A stable logical-window key
addresses at most one retained draft. Window, draft and original provisioning
operation identities are distinct random IDs, not workspace/session/request IDs.
The shared NSH App (AppKit and alternate host) mounts `ui/workspace_draft.rs` and
`logical_window.rs`: default startup restores the first catalog record or, only
after observing an absent catalog, retains one proposed new ID. Busy never skips
that record or allocates a replacement. Catalog errors remain errors with explicit
Retry. Draft access starts only after exclusive lease acquisition.

The retained client worker canonicalizes and validates the captured absolute,
private client directory C off-engine. Every process uses fixed sibling roots
C/window-documents-v1 and C/window-locks-v1; drafts use C/workspace-drafts-v1.
C, its ancestors, the lock anchor and lock inode bindings must remain stable:
the client performs no reset/delete/migration. Arbitrary same-UID replacement is
outside this trusted owner premise. The namespace and non-Clone lease outlive
all admitted draft IO, including final drain after UI/port destruction. Both
native launchers join this drain after the App exits.

A full-content bounded/coalescing save ingress retains draft ID/revision and
preserves loaded selection, attachment order, duplicates, unresolved intent and
append-only provisioning custody.
Unknown save outcomes require explicit reload and exact original save retry.
The mounted status is nonmodal and polls payload-free status rather than cloning
draft bodies. The standalone native editor and read-only target discovery are
mounted. The Pi first-Send coordinator uses the same lease-owning worker.
Merely opening or
editing the page creates no backend/workspace or fake session key/controller,
and the existing eager project/workspace route is unchanged. Coverage exercises the
mounted status helper, worker and App mount seam, not full native startup, IME or
desktop performance acceptance.

Save retains the exact selection and ordered text/image/file payload, including
duplicates. Editable content retains either a typed project-only selection
(`project_selection`) or a complete `target`, never both. Choosing a project
before agent discovery must survive failed lookup and offline restart, without
inventing an agent or creating backend resources. Project-only content cannot
be frozen; the original intent target always retains its required agent and
settings. The structural limit is 256 attachments and 4 MiB of raw payload per
editable or frozen body, not an agent capability promise. Freeze requires a
previously durable, selected, nonempty revision and records its original operation,
source revision, target and payload atomically. Subsequent edits cannot mutate or
clear that original while it is active. A second operation is refused until the
active one settles. Re-observing the same frozen
operation is not another Send. No backend effects or acceptance are implied.

Before Reserve, `prepare_provisioning` durably retains the exact frozen original’s
proposed workspace/session identities under the same stable document lock. The
compact `provisioning` record references the immutable intent by operation rather
than copying its payload again. The supplied complete intent must match exactly,
including selection, source revision, attachment order and duplicate occurrences.
An existing identical proposal is observed before stale revision CAS; a changed
intent or proposed identity is refused. Later edits and freeze retries preserve
both intent and proposal. This is local custody, not authentication, registry
membership, Reserve, dispatch or acceptance proof. An uncertain write requires
reload of the same original, never substitution or replay based on Missing.

After a complete reservation reply matches the entire frozen original and proposed
identities, `retain_reservation` appends only the compact non-original receipt
facts. The original payload is not copied again and no daemon client namespace is
invented. An identical receipt retry observes existing custody before stale CAS;
conflicting receipt facts are refused. `begin_execution` appends the exact backend,
service epoch and sequence of a live prepared Execute request before that same
non-Clone request is consumed. Only a newly acknowledged append paired with that
live request can precede execution. Every duplicate append, including identical
facts, conflicts; reload, observer loss, uncertain writes and Inspect Missing or
Reserved never reconstruct a send permit or substitute a new identity. Epochs
are strict decimal strings preserving the full nonzero u128 range. Freeze,
proposal, reservation and execution each require a separate revision advance.
Later editable content preserves all custody. After an exact correlated native
Prompt acknowledgement, `retain_acceptance` appends the operation, destination,
historical native service epoch, generation, opening incarnation, request ID and
dispatch revision. It requires an existing execution marker and a separate local
revision advance. An identical acceptance observes the retained proof without
rewriting it. Conflicting proof is refused. A failed local append is reported
separately from the positive native observation and requires checked reload.

The `LocalWindow::provision` barrier orders the submitted complete
Save → Freeze → Proposal before one Reserve, exact correlated receipt retention
and one new execution append. It consumes the same prepared request only after
checking the entire returned document and its separate revision advance. The
local preparation stages alone retain explicit Retry; once Reserve is consumed,
the remote tail is not retained for retry. Local custody uncertainty drops the
prepared request and blocks stale-base saves until checked reload. A reload
refuses missing, regressed or substituted previously confirmed custody; the same
revision must reproduce the entire known document. Internal recovery with queued
edits does not advance editor hydration or overwrite those edits. Newer content
can then drain while preserving the frozen original and all appended custody.
Observer loss does not cancel work. Last-port destruction retains the lease
through bounded final IO, including save-only recovery after uncertain custody
appends; it never resumes Reserve or Execute. Permanent IO failure is reported
as incomplete drain, not claimed as persisted. `LocalWindow::inspect_provisioning`
is explicit and single-flight on the same worker. It reads a saved acceptance
locally when available. Otherwise it queries the exact operation on the supplied
service of the original backend, using reservation Inspect before receipt
retention and execution Inspect afterward. A fully correlated positive execution
reply can append proof only with a retained execution marker. Opening, restarting,
polling and Retry initiate no new observation call. After a checked durable
acceptance, the logical-window worker retains the exact `WorkspaceDraftHandoff`
in the target session's private composer document. It binds the window, draft,
frozen source revision, reservation revision and complete native ACK. The
receipt contains no prompt text or attachments and is invisible to the composer
and queue import paths. The append uses the regular draft document lock and
atomic writer. It does not advance the editable composer revision. Exact repeats
confirm directory durability, and conflicting evidence is refused. Explicit
Inspect on a saved acceptance can finish this destination write without a
working daemon connection. Once the destination write is confirmed, a separate
source CAS archives the exact intent, proposal, receipt, execution identity and
handoff before releasing the active operation. The same draft and window keep
up to 64 settled originals within the document byte limit. The worker clears
only the submitted payload when the saved edit fence and mailbox both permit it.
Any save after freeze invalidates the fence, including a coalesced edit back to
the same body. Legacy active drafts conservatively retain the editable payload.
Checked reload reconciles the exact attempted settlement and preserves queued
edits. Explicit Inspect can return archived proof locally without replay.

The NSH Draft page enables first Send for an adopted Pi composer with confirmed
project and model settings on the current daemon. The first prompt can contain
text, images, or both; images require a selected model that declares image input
and a daemon that advertises reserved image execution. The original preserves
attachment order and duplicates. Check original send
queries the retained operation. After durable settlement, the page requests a
best-effort registry refresh. Automatic selection requires the same editor and
foreground intent, the listed project and workspace, the observed native opening,
and the current restored dock. Switching away and back ends the captured
foreground intent even if the eventual view looks the same.

The bounded worker keeps admitted IO independent of observation lifetime. Stable
process locking, revision CAS, atomic replacement and directory sync protect the
local document; an uncertain write requires reload before further action. The
writer uses local draft document version 6. Strict v1–v5 input upgrades in memory
without read-time rewriting or revision changes. Versions 1 and 2 lack the
proposal, versions 1–3 lack reservation and execution, and versions 1–4 lack
acceptance. Version 6 adds the edit fence and settled originals. No-op saves
and original freeze retries preserve legacy bytes. A real mutation publishes v6.
The older decoders
reject newer fields even when relabeled as legacy versions. Unknown fields,
duplicate fields and future versions fail closed; dispatch reparses the original
bytes without normalization through a JSON value. Missing `intent`, v3+
`provisioning`, v4+ `reservation`/`execution`, v5+ `acceptance`, or v6
`source_unchanged`/`settled` is invalid.
Explicit null represents not-yet-appended
custody. The receipt also rejects unknown nested destination fields and omitted
nullable settings. The 64 MiB document bound is unchanged. Older strict readers
refuse v6. Corrupt,
foreign and future documents are preserved and refused. Dedicated Unix roots
must be current-user-owned and private; private atomic files use mode 0600.
Public or symlink roots are refused without chmod of ancestors. Document symlinks,
FIFOs and directories are refused without replacement. Unix no-follow/nonblocking
open plus descriptor type checks prevent a raced FIFO from blocking the sole IO
worker. Session draft format v1 continues to represent composer-only documents.
Format v2 requires a handoff and permits revision zero only for an empty composer
without queue receipts. Composer commits preserve the receipt and accept their
original editable revision across the append. These
local guarantees do not establish backend idempotence, external first-input
acceptance or arbitrary-crash exactly-once execution.

## 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| Addressed pair missing | `ClientPreferenceError::NotActivated`; preserve input |
| Invalid schema, generation, locale, references or oversized bytes | Reject before hydration/write; preserve input |
| Registry changed before candidate validation | Revalidate against reread backend; reject invalid references |
| Ready choice with no writer | Local update, retained pending intent and localized save error |
| Pre-load choice followed by failed adoption/scheduling | Retain intent and report startup scheduling failure |
| Later valid host adoption | Use actual paths/generation, overlay pending intent and schedule |
| Worker write failure | Drain/report failure; permit explicit later scheduling |
| Missing final writer or schedule/write/timeout failure | Failed close outcome, existing removal policy |
| Both finalizers fail | One deadline and combined errors |

## 5. Good, base and bad cases

Good: validated recovery in a surviving view saves Light/Amber/System over old
values while retaining explicit pending choices. Base: a coalesced worker write
changes only the three preferences in the adopted generation. Bad: overwrite
corrupt input with defaults, silently succeed without a writer, or restart the
close timeout for each coordinator.

## 6. Required tests and evidence limits

Keep the actual close-control regression
`dock_last_session_close_stays_empty_after_split_startup`: closing the sole tab
must leave no open session or selected catalog neighbor, including after later
discovery. Both ordinary flush and native close must restore an empty dock from
the activated pair while retaining session history ownership.
Keep `dock_session_close_adopts_remaining_tab_without_stealing_file_selection`
for actual remaining-tab activation and closing an inactive session beside an
active file editor. Keep backend
coalescing coverage for both preference/snapshot orders, multiple workspaces,
new dormant membership, subsequent closure and rejected snapshots preserving
both documents. These are Rust/TestPlatform controls; they do not launch the
desktop or establish OS interaction.

The independently accepted test-only split ownership assertion now inspects
serialized field keys recursively, preserving canonical registry identity keys
and arbitrary string values. Production schema/migration/preference code is
unchanged. Preserve all existing owner/value/equality assertions; the sole
authorized original leakage-block migration and two additive controls are in
the verified ownership record.
Its adversarial full Backend337/API17 PASS is a separate headless prerequisite
and does not broaden the preference/UI56 acceptance scope below.

Preserve `activation_failure_reports_each_unsaved_choice_and_recovers_pending_intent`,
`second_activation_recovers_the_actual_writer_and_preload_choices` and
`terminal_missing_client_writer_cannot_report_close_persistence_success`.
Assert localized errors, pending intent, actual paths/generation, production
store reload, failed close and unchanged corrupt client/backend/manifest/rollback
bytes. Keep `install_close_persistence`'s real isolated activated coordinator
and all original success and blocked legacy-destination assertions.

Keep registry revalidation, same-generation field preservation, worker
failure-drain/retry, explicit final snapshot and shared-deadline/no-Drop-retry
controls. The supplied independent report
`recheck-client-activation-loss.json` at the original machine-local agent session
(not a repository-relative or currently verified evidence location):
`<original-agent-session>/subagent-artifacts/outputs/b370e91d-9b2b-4b97-9869-893b09b11ac4/backend-capabilities/`
records `value.verdict = PASS`: backend persistence 63/0, focused UI 56/0,
scoped strict Clippy and diff-check exit 0, matching fingerprints. Complete
receipts are under `/tmp/mpi-check/activation-independent`. These are prior
scoped receipts, not tests rerun by this documentation increment.

Retain earlier `/tmp/mpi-check/client-close` and
`/tmp/mpi-check/recovered-independent` receipts with their original scope.
The deadline control proves orchestration, not two simultaneously stalled real
filesystem writers. No fresh OS process, native popup interaction, installed-SDK
or whole-task acceptance follows. Prior raw workspace fmt exit 1 and full UI
521/18, including fifteen session-panel failures, remain unresolved and were
not rerun or relabeled. A generic activation diagnostic may remain after recovery.

## 7. Wrong versus correct

Wrong: return `Ok(())` for missing production scheduling, clear pending intent
after failed scheduling, or give each writer a fresh timeout.

Correct: require the activated writer, retain choices on failure, report the
localized error, recover from actual validated host paths/generation and consume
both finalizers against the same deadline.

```text
writer_deadline = now + CLOSE_FLUSH_TIMEOUT
schedule_client_preferences()?  // Mandatory even without selection; missing writer is an error.
schedule_final_close_snapshot()?
finalize(preferences, remaining(writer_deadline))
finalize(metadata, remaining(writer_deadline))
// Backend owner retirement captures its own shutdown deadline.
```

## 8. Project and workspace registration after activation

Navigator registration persists backend definitions before publishing a row or
switching to its workspace. A selected host uses the existing Backend commands;
an unselected host uses the durable registry adapter on the background executor.
Adopt the returned default workspace identity instead of generating a second
client identity. A new workset retains its exact admitted definition identity.
Reject completion adoption after host replacement or the close mutation fence.

Client ordering contains unique registered references and may temporarily omit
new backend entries. Startup preserves explicit order and appends omitted
registry identities deterministically, without inventing an active selection.
Unknown or duplicate references remain invalid. Ordering and selection patches
share the client writer with preferences and snapshots; registry definitions
remain outside that patch. Workspace switch selection targets the activated
client document as well as the transitional legacy view.

Registry mutations and flush reread durable membership under the same process
write lock as client snapshot patches. They preserve dormant session membership
admitted after the adapter was opened. Keep the new-project, selected-project
and second-workset roundtrip controls, including exact session ownership and
restored dock tabs, plus the registry/client-membership flush control. These
tests use isolated stores and virtual GPUI windows; they establish no native
or whole-task acceptance.

Before navigation merges registry definitions into the local metadata projection,
flush the outgoing snapshot writer and refresh the registry adapter from the same
durable generation. A queued capture is not yet membership publication, and a
cached registry snapshot can remain older than a completed snapshot write.
Merge and validate a cloned metadata candidate, adopting it only on success.
Keep `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`
for both writer orders and `navigator_native_foreign_session_merge_keeps_local_metadata_unchanged`
for rejected foreign ownership without partial local adoption.

## 9. NSH executable-exit persistence barrier

The current NSH preference worker owns the same coordinator for settings,
navigation and workspace topology. Window teardown requests retirement without
blocking the native callback. The executable retains `PreferenceShutdown` and
waits after the native event loop returns, before logging/process exit. Accepted
commands drain and the original writer finalizes against the first absolute
two-second deadline; repeated waits never renew it or retry a failed write.
Receipt-backed success and original failures remain stable even when a later
wait occurs after the deadline. Pending completion at expiry is a timeout, not
evidence that the layout was saved.

This barrier protects admitted terminal identities/layout from being abandoned
during the normal debounce interval. It does not make rejected captures durable,
add a native pre-close admission barrier, recover unsaved state after a crash,
or terminate retained daemon PTYs. Headless regressions submit a terminal layout
and drop the worker immediately, then wait and reload the document; real-daemon
client tests independently prove logical-ID reconnection without replacing the
shell or managed process.

## First-Send reservation foundation

The backend registry emits strict schema v5 at the existing
`backend-state-v1.json` generation path. Read-only strict v1–v4 migration
preserves registry revision, membership, native bindings, epochs, naming fences
and existing reservation/dispatch originals; v1 names remain conservatively
settled. `BackendStateV5` is canonical; historical `BackendStateV2`/`BackendStateV3`/
`BackendStateV4` names are source aliases, not old serializers. Old strict readers
must refuse newer versions rather than dropping authority. Missing v5
`provisioning`, `provisioningDispatch` or `provisioningNativeAcks` is corruption,
not an empty ledger. V3 requires its original reservation list, v4 additionally
requires dispatch, and neither permits the new ACK field. Migration supplies an
empty native-ACK list and reparses original bytes so duplicate fields are not
normalized away.

A trusted backend caller supplies a stable client correlation after authentication
and one retained original `WorkspaceProvisioningId`, complete frozen draft intent
and workspace/session proposal. The parser does not authenticate that correlation;
there is no client-authoritative wire field. The additive authenticated
`workspace.provisioning.v1` route, gated by `workspace.provisioning.reserve.v1`,
binds the daemon-owned shared-token correlation. Reserve requires the full current
service; original-only Inspect allows a new epoch of the same backend and never
allocates or executes. Client preparation sends nothing; consuming Execute sends
once on the captured control lane, without reconnect or retry. Missing/Busy/Unknown
are not permission to replay. Reserved session identities follow existing durable
metadata rules (1–512 UTF-8 bytes, no controls; whitespace preserved); session-agent
keys are 1–128 ASCII alphanumeric/`-_.` bytes. API/store/wire reservation paths
validate the same facts without changing general editable-label semantics.

Side-effect-free trusted preflight must refuse unavailable/unsupported agents,
settings and payloads before admission. It runs outside registry locks and may
read a snapshot; those observations are not authority. After the callback, the
committing transaction revalidates backend identity, registered project,
destination, duplicate/conflict and capacity. Only ordinary session reservations
are implemented; terminal requests fail Unsupported. Requested/effective settings
and agent are identical and immutable; no implicit normalization or project-default
change occurs. The host captures bounded evidence from explicit project settings
reads (64 project/agent keys, 512 models per catalog). A refresh invalidates old
evidence before discovery and older reads cannot revive it. Preflight itself
performs no discovery, process spawn, SDK read or acquisition. It requires cached
exact provider/model identity and known supported thinking, with a static
default-denied input policy. Text-file framing is shared with ordinary delivery;
Codex checks 64 KiB of raw framed UTF-8, Pi has no invented text ceiling, and
Pi images require an explicit provider/model with affirmative image input
evidence in the project catalog and a valid, bounded frozen payload.

One existing adapter transaction reserves the original, project-local unique
Placeholder workspace, session membership/epoch and effective agent/settings.
The immutable reservation state remains Reserved, with reservation revision and
exact destination. A separate append-only dispatch ledger is described below.
The reservation is not an executor lease, native startup, Send, acceptance or
handoff proof.
Duplicate same-original/same-intent/proposal returns exactly the retained record
without appending, even if later preflight is unavailable or resources were
explicitly removed. Changing any immutable part conflicts. Historical originals
survive removal and cannot be used to recreate removed resources automatically.
They are correlation records, not live-ID reservations: a later explicit client
snapshot may admit a removed destination's session ID; generated IDs make
accidental reuse a caller defect rather than a store allocation.

Retain at most 64 originals without eviction; that ledger bound is separate from
the existing 16-live-workspace limit, so all 64 are reachable only by removing
destination workspaces while originals remain. The entire pretty-serialized v5
registry has a 32 MiB budget, checked before candidate publication or disk write;
v3/v4 retain that same budget while v1/v2 reads keep the existing 1 MiB limit. Payloads retain the workspace-draft
4 MiB and 256-attachment limits, including mixed ordered duplicates. Client and
activation documents keep their old limits. Rejected validation/capacity writes
create no registry resources; ledger-capacity and budget refusals use `Oversized`,
while the existing live-workspace cap remains `Unsupported`. Missing after an
uncertain write is only observation: never allocate a new proposal or automatically
replay. Exact retries retain IDs; the atomic writer's synced temporary file,
rename and platform-supported generation-directory sync are the durability
receipt, so duplicates perform no second write or directory sync.

The existing registry-owner premise remains explicit: only one backend process
may write a generation; process mutexes serialize in-process adapters, not
independent writers. This foundation does not add cross-process locking or claim
arbitrary crash exactly-once delivery. Unopened reserved destinations still need
the existing acquire/committed-release flow before captured removal; missing
owner slots do not bypass release proofs.

### Durable dispatch-slot marker

The trusted blocking store arm seam receives the exact immutable reservation,
not merely caller-supplied IDs. Before appending a marker it checks the current
registered project, original workspace/project relationship, destination member
owner, original membership epoch and effective session agent under the same
registry transaction. Unrelated global revisions and user naming do not replace
the membership fence. The append-only marker correlates client, operation,
reservation revision and its later commit revision; neither list can be erased
or edited by subsequent generic mutations. Historical markers survive deletion.

Only a successful NEW durable write acknowledgment returns a private non-Clone,
nonserializable `WorkspaceDispatchWinner` from that call. The marker itself is
serializable observation, not execution permission: duplicate calls return
AlreadyArmed, read/restart never reconstruct a winner, and dropping it never
rearms. Any write error supplies no winner, including a lost receipt after durable
publication. Missing or Armed after uncertainty never authorizes automatic replay
or new IDs. A consumed-but-unused slot is conservatively unknown, not a proof of
nondelivery. This slice adds no retry/reset transition.

The winner does not prove runtime readiness, a service lease, durable draft
handoff or native acceptance. Its consuming `with_current_member` operation is
bound to the adapter that produced it, rereads activation and exact original/
marker/live membership, and holds the cooperative process writer lock through a
single callback. Strictly increasing marker revisions preserve commit order.
The operation includes disk IO and must run on a trusted background worker, not
a UI/service event pump; the callback must be bounded, nonblocking and must not
re-enter registry/activation IO. Refusal or callback error still consumes the
winner without clearing its marker. An executor must independently fence the
retained service and runtime lease through the actual effect. This store
operation alone provides neither runtime dispatch nor native acceptance.

The sessions owner now implements a trusted one-attempt dispatcher for an
already-attached Pi destination. It consumes the winner, requires exact
settled settings from the same retained resource, and holds original membership
and runtime-generation guards through bounded send. Withdrawal and send entry
share one atomic ordering point; winning work retains its producer until drain.
The original result is published and receipt correlation registered before
native event intake resumes. This currently uses a conservative global intake
gate while dispatch work is outstanding. This attached dispatcher does not
provide attachments, startup, replacement, reconnect or automatic retry. Empty
or ambiguous receipts and
worker loss are unknown, not replay permission.

The concrete local service now has a non-wire intake that consumes this winner
with the exact already-attached lease and opening incarnation. That attached
entrypoint admits no Open/Create/Ensure continuation. The shared intake retains
at most 64 original attempts. Its
observer completes only on the matching positive native Prompt response, after
actual transport receipt registration and before generic response consumption.
Malformed payloads, foreign verbs, stale generations and replaced retained owners
are not acceptance. Dropping the observer does not transfer or replay custody.

Native-acceptance timeout notifies that observer once with UnknownOutcome; it is
not nondelivery. Bounded original-response custody and the runtime pending prompt
remain until exact late correlation or attachment invalidation. This uncertainty
blocks idle release. A late response must still satisfy the original correlation
before clearing runtime bookkeeping, and cannot rewrite the timed-out observer.
Shutdown retains physical producer drain separately from observer completion.

A separate local service fresh-start entrypoint consumes the same private winner
for a new Pathless retained owner of the existing reserved member. It captures
the exact settings and nonzero membership epoch, uses the existing runtime-intent
startup continuation, and waits for the original attachment, correlated bootstrap
and confirmed synchronized settings before entering the dispatcher. Ordinary
startup-producing intents cannot take over that continuation. Saved/confirmed
native substitution, existing-generation adoption and competing final native
confirmation are refused. The final transaction checks current membership, owner,
agent and epoch; an identical competing binding is still not this launch's receipt.

Failure cancels only the captured retained owner, preserving close-preparation and
late-producer custody. A speculative process may start before final confirmation,
but no reserved Prompt is sent before it. Failed confirmation initiates one
bounded stop on the startup worker and retains the exact child/generation and
private custody. Reaping requires both NotRunning and its custody drain proof;
missing proof keeps the owner retained. Runtime compositions forward hidden cleanup
independently of output exhaustion, and service retirement/polling stays eligible
even with no resident sessions and drained output. Runtime-lock contention is
conservative and nonblocking on the service pump.

The host now forwards this consuming original through the exact retained workspace
acquisition and ready host, with no acquisition, Open/Create/Ensure, arm or retry
inside that forwarding call. Foreign or stale tokens, unattached leases, retiring
or transitioning hosts and absent/unready slots cannot create a replacement.
Forwarding performs no durable registry read on the caller; the existing service
and background dispatcher retain the actual effect fences. Admission retirement
reports uncertainty but does not force semantic settlement or stop a generation.
Exact release and original source/producer drain remain independent requirements.

A separate host `start_reserved_prompt` forwarding call exposes the fresh-start
service continuation through the same exact retained-acquisition guards; the host
does not implement another startup state machine. The daemon
`workspace.provisioning.execute.v1` operation, gated by
`workspace.provisioning.execute_pi_text.v1`, remains text-only. The separate
`workspace.provisioning.execute_images.v1` operation is gated by
`workspace.provisioning.execute_pi_images.v1` at the same schema 21. Both check
the exact durable reservation and arm before acquisition or startup. They share
the same original-only Inspect, custody and native-ACK rules. The 64 retained process
originals are not evicted. At most two Execute calls wait on its existing four
request workers, leaving capacity for Inspect and explicit control. Acquisition
and ticket promotion share one lock order; internal interest has no fabricated
client origin and invalidates prior release proof. Retirement, release publication
and removal refuse while that interest remains.

Duplicate Execute and same-backend Inspect never arm, start or resend. They read
durable native-ACK evidence before process-cache or marker fallback. Only a
marker without durable ACK or retained attempt evidence is Unknown. Post-arm
uncertainty retains the workspace interest for the daemon lifetime; observer
disconnect and late ACK do not turn it into replay permission. Only exact original
native acceptance durably recorded by the worker releases the submission interest
and returns `AcceptedInProcess`. This does not stop the task or settle the draft.
The existing Reserve/Inspect operation remains non-executing. First-Send NSH
integration, proven-nondelivery retry and exact durable client draft handoff remain
separate acceptance gates.

### Durable historical native ACK

A live-fenced transport send returns private original-adapter- and generation-
bound `WorkspaceNativeAckRecorder` custody, not native acceptance. The service
retains it with the exact runtime lease, retained owner, opening incarnation,
native request and Prompt verb. Only a matching positive native Prompt response
with the expected payload produces privately constructed `ReservedPromptAccepted`.
Transport admission, synthetic response, wrong verb, timeout and a replacement
owner cannot produce that proof. Its consuming `record_native_ack` performs
blocking IO only on a trusted worker, never the UI or service event pump.

Recording rereads the activated durable generation and appends a strict
`WorkspaceNativeAckReceipt` to v5 `provisioningNativeAcks`. It binds the exact
original/dispatch marker, backend/workspace/session, historical nonzero service
epoch, runtime generation, opening incarnation, native request and later commit
revision. The full-range `u128` epoch is a decimal JSON string; unknown/duplicate
fields and malformed correlations fail closed. Entries have strictly increasing
commit revisions, unique original correlations, no eviction and the existing
64-original/32 MiB limits. Generic mutation cannot erase or edit them. An identical
receipt is a no-write historical read; conflicting evidence cannot replace it.

Recording checks original authority, not current live membership: accepted history
survives subsequent removal. Uncertain writes return Unknown even if replacement
committed. Missing observations never authorize another send; later original-only
reads can discover a committed receipt without reconstructing a winner. Execute
and Inspect project that durable receipt through the existing `AcceptedInProcess`
tag, overriding stale Pending/Unknown and working after a new daemon epoch. Those
identities describe the historical acceptance, not current runtime authority.
This closes the recorded-native-ACK restart gap, not the crash interval between
native acceptance and its durable commit, client draft handoff or ordinary
accepted-text naming recovery. No arbitrary-crash exactly-once claim is made.
