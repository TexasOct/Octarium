# Dormant selection acceptance and saved-opening brief

Dormant-local-selection is independently accepted on branch
`refactor/backend-capabilities`, HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd`. Full B2-L/L3/B3/B4/B5 remains open.
The executable contract is in
[session settings](../../../spec/backend/session-settings-contract.md#verified-backend-dormant-local-selection).

Saved opening/history subsequently passed independent recheck after repairing
actual workspace preparation. See [the current opening acceptance and next-prompt brief](./verified-opening-history-and-next-prompt.md).
The saved-opening proposal and source-gap observations below retain their
historical scope; they do not direct a repeat implementation. First-prompt,
exact release and broader task acceptance remain open.

## Exact evidence and preservation

Independent PASS report: `recheck-dormant-uncertain-outcome.json` under
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/11bac8bc-e3f7-4036-ad75-ef801aee110c/backend-capabilities/`.
The adjacent `fix-dormant-uncertain-outcome.md` retains implementation receipts
and the first rework backend attempt's exit 101 (36 passed, 1 failed, 0 ignored).
Its pending-independent-review statement is superseded within this scope.

Independent evidence directory: `/tmp/mpi-check/dormant-recheck-kzff57qi/`.

| Check | Full log / actual exit receipt | Result |
| --- | --- | --- |
| Backend tests | backend-full.log / backend-full.exit | exit 0; 37 passed, 0 failed, 0 ignored, 223 filtered |
| Sessions tests | sessions-full.log / sessions-full.exit | exit 0; 64 passed, 0 failed, 0 ignored, 196 filtered |
| Strict backend lib/tests Clippy | clippy-full.log / clippy-full.exit | exit 0 |
| Scoped rustfmt | fmt.log / fmt.exit | exit 0 |
| Scoped whitespace | diff-check.log / diff-check.exit | exit 0 |

These prior checks ran directly and serially with `--locked --offline -j1`, test
threads 1, `CARGO_TARGET_DIR=/tmp/mpi-check/target`, and TMPDIR/TMP/TEMP all set to
`/tmp/mpi-check/dormant-recheck-kzff57qi/tmp`. Initial independent receipts remain
separate. This documentation stage ran no Cargo command or whole UI suite.

| Captured input or receipt | SHA-256 |
| --- | --- |
| backend/session.rs | `968d2f8123c3f5b8df7d7e207b44ac60ee7f3a660556d411b32a263a26cb571a` |
| backend/tests.rs | `bd2721f5a023d268fef589a9e24caa583b23b37dc39a6a40463b1f38c0bb2bc2` |
| full-before.json and full-after.json (each) | `0a93b6d894f141e8ad5ec4f793f825d5806696c19861c888d8d7306bc55fc5e8` |
| preservation.json | `bfa559f50d5ab95849c0e0089113b3d9069d4e46ba8675f11a8f9ecfa539d919` |

Source paths in the table are under `crates/minipi-backend/src/`; receipt paths
are under the independent evidence directory. Documentation-start comparison
of every captured live input found zero drift across all 298 inputs.
`preservation.json` also retains the earlier 293-input independent inventory as
a distinct scope; the final full-before/full-after inventories cover 298.

Both preserved baselines cover 298 inputs:
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/dormant-rework-start-_fbdcp90/`
and `.../dormant-selection-start-j7wtc465/` under the same recovery parent.
Only session.rs and tests.rs differ; all 296 protected inputs remain equal.
All 36 pre-rework test bodies are byte-identical. Against the original dormant
baseline, only `rename_and_settings_setters_require_a_live_generation` has a
fixture-only insertion: a real start reservation. Removing that insertion
recovers its original body byte-for-byte. Starting, attached admission and Busy
assertions and identities remain intact, as do all five attached controls and
the two initial dormant controls. The rework adds one production-path recovery
control and a test-only actual-start trace counter.

Original independent REWORK by run
`290a3f2f-4222-4f6d-b80d-c91bff865b0d` remains in
`check-dormant-local-selection.json` in that run's backend-capabilities output.
The byte copy `/tmp/mpi-check/dormant-uncertain-rework-11bac8/original-rework-report.json`
and `/tmp/mpi-check/dormant-independent-5b14/` remain untouched. Its backend36/
sessions64 and strict checks were green, but source tracing found first-refusal
failure loss and second-choice recovery bypass. Documentation correctly did not
run at that failed gate. The later PASS addresses those findings without
relabeling the original verdict.

## Next bounded backend increment: saved opening and history

This is an execution brief for the next source lease, not authorization to edit
Rust in this documentation stage. Proposed exclusive paths:

- `crates/minipi-backend/src/backend.rs`: private opening ownership/state,
  module registration and pump integration.
- `crates/minipi-backend/src/backend/session.rs`: discovery/open retention,
  history query and catalog adoption dispatch.
- `crates/minipi-backend/src/backend/opening.rs`: proposed private worker/adoption
  module; retain `backend.rs` as the foo.rs root and narrow facade.
- `crates/minipi-backend/src/backend/tests.rs`: existing queued-worker harness,
  exact assertion inventory and added production command/query/event controls.
- `crates/minipi-backend/src/sessions/service.rs`: proposed narrow `pub(crate)`
  read-only configured-root and worker-spawner accessors. This expansion needs
  review before implementation; accepted correlation/history helpers stay intact.

The integration owner must assign this expanded lease before implementation.
Any additional source path, public contract change or service seam requires a
concrete scope review before editing. API/domain/Pi/UI/persistence, Cargo/lock,
dependencies and registry source remain protected. No networking/Tokio/SSH,
native automation, remote activation, commit/push/archive or feature moves.

### Source-backed entry points and gaps

Existing signatures in backend/session.rs:

```rust
fn dormant_summary(&self, key: &SessionKey) -> Result<SessionSummary, BackendError>
pub(super) fn retain_session(&mut self, key: &SessionKey) -> Result<bool, BackendError>
pub(super) fn open_session(&mut self, key: SessionKey) -> Result<CommandResult, BackendError>
pub(super) fn discover_sessions(&mut self, workspace: WorkspaceKey) -> Result<QueryResult, BackendError>
pub(super) fn session_history(&mut self, session: SessionKey, _since: Option<String>)
    -> Result<QueryResult, BackendError>
```

`dormant_summary` currently always creates a pathless unnamed summary;
`retain_session` merges it into the catalog and does not hydrate history.
`discover_sessions` only enumerates that retained catalog. `session_history`
rereads a saved file when present but ignores `_since`, and otherwise returns
empty entries. The existing opening test uses a pathless identity and proves
only no-start retention. It establishes no saved-file hydration.

Read-only reusable production references:
`crates/minipi-pi/src/history/index.rs::discover_sessions(workspace: &Path, session_root: &Path)`
returns `Result<Vec<SessionSummary>>` with header identities, exact file paths
and title facts. RuntimeService owns private `session_root` and `workers` in
`crates/minipi-backend/src/sessions/service.rs`, with no current accessor.
Proposed signatures are `pub(crate) fn session_root(&self) -> &Path` and
`pub(crate) fn opening_workers(&self) -> WorkerSpawner` (clone the existing
spawner). WorkerSpawner already has `spawn(&self, job: WorkerJob)` in
`sessions/service/adapter.rs`; leave that source unchanged. Freeze these seams
and their lease before coding. Never guess cwd, derive a filename from SessionId
or add a root to the public API without review.
`crates/minipi-pi/src/history/saved.rs::read_saved_history(path: &Path, expected: &SessionId)`
returns `Result<SavedHistory>` and validates header/ancestry. Backend resources
already expose conversation reducers, title effects, first-message caching and
transcript revisions. `crates/minipi-ui/src/ui/sessions/controller/opening.rs`
is the behavioral reference for independent history/catalog adoption; its
`controller/tests/opening.rs` supplies preserved source/identity assertions.

### Required implementation behavior

1. Discover saved summaries off the service request step and preserve their
   header SessionId, exact session_file/workspace root, explicit/generated title
   and first-message facts. Opening an existing retained resource is idempotent.
   Discovery alone must not reopen a closed tab. Missing or mismatched saved
   files must report a typed read failure, never become empty successful history.
2. Use independent backend-owned opening and catalog tokens. Scope outcomes by
   service/workspace/session plus a new retained-opening incarnation. Capture
   history source revision separately; catalog refresh has its own supersession
   token. Reject outcomes after close/reopen, workspace transition, runtime
   attachment/start reservation or advanced history. Do not use settings.context
   as the sole token for both workers. Drain completed outcomes through pump and
   publish after adoption; worker jobs must survive observer removal.
3. Apply SavedHistory.batch through the full reducer, cache first-message/title
   effects, and adopt SavedHistory.selection from active ancestry separately.
   Preserve all append-order entries, parent IDs, raw payload and unknown/hidden
   entries. Use conversation.last_entry_id as append cursor; leaf_id is a
   separate active-branch fact. Never set the cursor from a live thinking event.
4. Resolve recorded model/thinking with existing OfflineSettings helpers after
   both required inputs settle. Preserve explicit local choices in either
   worker order and existing attached confirmation. History failure must not
   finish or erase a pending independent catalog operation. Retain registered
   virtual/physical candidate policy and saved-message continuation defaults.
5. Honor Query::History.since using retained append order: None is a full batch;
   a known ID returns entries strictly after it and the actual current leaf,
   including settings-only entries. Deduplicate adoption through the existing
   reducer. Proposed missing-cursor refusal is session-scoped `ErrorCode::Rejected`
   with detail `History cursor is unavailable; request full history`; freeze this
   existing typed error mapping before coding, since the API has no dedicated
   cursor-result variant. Do not silently return empty or full data
   as incremental success. Keep existing attached one-full-replay recovery and
   serialized pending history receipts unchanged.

### Tests and verification gate

Preserve all 37 current backend bodies/identities and 64 sessions controls in an
explicit inventory, including all attached and dormant controls and the honest
rename fixture migration. Add isolated v3 JSONL fixtures with complete bytes
compared before/after: header identity different from filename, explicit/generated
and unnamed titles, branched model markers, settings-only append tail, hidden
and future raw entries, leaf/cursor separation, full/known/unknown cursor queries,
missing file, mismatched header, cyclic/missing ancestry and read failure.

Use held queued production workers for both history/catalog orders, superseded
catalog, close/reopen, advanced transcript revision, runtime attachment and
history-failure-with-catalog-pending. Assert query/event agreement, independent
tabs, unchanged explicit choices, no generation/start/setter/rename, retained
source bytes and actual token rejection. Reference assertion identities include
`held_saved_history_keeps_explicit_choice_and_exact_source`,
`saved_history_arrives_before_catalog_and_restored_settings_override_defaults`,
`catalog_supersession_explicit_choices_and_runtime_confirmation_reject_old_results`,
`saved_completion_rejects_reopened_identity_and_advanced_history`,
`history_failure_does_not_finish_a_pending_catalog_or_start_with_missing_defaults`
and `catalog_finishing_before_saved_history_never_displays_workspace_defaults`
in the existing UI opening tests. These are read-only references, not a whole UI
suite to run or rewrite in this lease.

Future source verification: direct serial backend::tests and sessions:: Cargo
tests with `--locked --offline -j1 -- --test-threads=1`; strict backend lib/tests
Clippy with `--locked --offline -j1 -- -D warnings`; scoped edition-2024 rustfmt
with skip_children and scoped diff-check. Use `/tmp/mpi-check/target` and stable
TMPDIR/TMP/TEMP in a fresh evidence directory. Retain full logs, actual exits,
executed/failed/ignored/filtered counts, staging and complete compiled-input
hashes before/after. Preserve every unsuccessful attempt. Independent review
must trace actual source semantics in addition to green tests.

## Subsequent gates and residual limits

First-prompt argv capture and exactly-once delivery follow this opening/history
gate. Pending reads must not consume supervisor-contention retries. A distinct
deferred-intent receipt must replace generation-zero RuntimeLease placeholders
under its own reviewed API boundary. Exact release follows: clear acknowledgement
before abort/returned text, retained committed workspace progress and only exact
generation terminal stop/drain acknowledgement as release. Production typed
controller and feature moves remain later. Original UI 521/18 and workspace fmt
exit 1 are unresolved. Native, installed-SDK and production UI acceptance remain
outside these headless receipts. Timeout-to-dormant composition was source-traced
with unchanged attached controls; no separate dormant timeout fixture ran.
