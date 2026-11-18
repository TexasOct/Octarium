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
`BackendStateV1::assign_session`; foreign ownership is rejected. These additions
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
