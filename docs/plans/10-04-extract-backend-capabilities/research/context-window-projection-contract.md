# Context-window projection planning contract

The parent froze this increment in context-window-projection-approved-scope.md
under /Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun.
The source-backed next-typed-session-projection-audit.json identifies the actual
model_option and selection_from_snapshot constructors in backend.rs and the sole
original API SelectedModel fixture in service_semantics.rs. This document records
the technical plan before implementation and makes no acceptance claim.

Only crates/minipi-api/src/snapshots.rs, crates/minipi-backend/src/backend.rs,
crates/minipi-api/tests/service_semantics.rs and crates/minipi-backend/src/backend/tests.rs
are leased Rust paths. Design.md, implement.md and this contract are the only
writer planning documents. Original Backend tests remain byte-identical prefixes.
The sole original API literal gains context_window: None; every other byte stays.

ModelOption and SelectedModel gain context_window: Option<u64>. The private
model_context_window(&crate::pi::protocol::AvailableModel) -> Option<u64> uses
metadata.get("contextWindow").and_then(serde_json::Value::as_u64). Each constructor
uses its own originating model. Preserve zero, positive integers and u64::MAX;
missing/null/negative/fractional/float/string/bool/oversized values yield None.
No dependency, protocol, persistence, signature or reducer changes are needed.

Selected metadata remains independent of exact catalog identity or membership.
Recorded selection keeps selected_model=None. Existing identity/name/reasoning,
thinking/levels, lease/context, operation/progress/failure, opening/runtime,
transcript and revision projections retain their semantics. Used context_tokens
comes from the existing ConversationSnapshot. Presentation arithmetic stays in UI.

Append behavioral controls using the real queued-runtime harness and public
queries, SessionChanged and atomic bootstrap. Cover distinct providers with shared
IDs, selected/catalog capacity disagreement and absent membership, explicit local
selection across refresh, actual issued/correlated get_state confirmation, retained
usage and overflow. Repeated observation must preserve original held work,
completions, issued sends/starts and deadlines. Existing stale-context/replacement,
settings recovery, opening, first-prompt, extension, queue and release controls
remain intact in the full Backend gate.

Fresh gates are full Backend lib, API service_semantics and strict API/Backend
lib+tests Clippy with locked/offline/j1, single-threaded tests; four-path read-only
rustfmt edition2024/skip_children=true and scoped tracked/cached/added whitespace.
Retain raw logs, actual exits and test names once, including unsuccessful attempts.
Capture bytes/modes/headless dependencies/index before and after. Inventories
describe their scope and do not imply an exact compile graph. The nonempty index
is protected; noStagedFiles=false. Validate the ten-key report and an injected
unsupported preserveStagedIndex key before delivery.

PASS559 accepts only observer/catalog/root/stop. Full typed UI521/18, workspace
fmt1, editor text/composer/controller adoption, B3/B4/B5 and native/SDK/provider/
remote/task gates remain open. Fresh independent review precedes acceptance docs.

## Frozen host fixture follow-up

The approved context-window-host-fixture-approved-scope.md grants one test path
and exactly three original body migrations named in design.md and implement.md.
The four delivered capacity projection paths remain byte/mode identical. Origin
metadata conversion, shared query/event/bootstrap projection and usage arithmetic
retain their owners. This follow-up controls real queued workers and acknowledged
pumps before release capture; physical validation remains unchanged after genuine
release/join. Reuse hold_poll/poll_started and ControlledRuntime gates unchanged.

Backend413/1 and412/2 remain failed; no independent PASS exists. Recovered checked
report delivery and1127 retained files with missing[]/drift[] establish preservation.
They do not establish product acceptance or identify a historical lock holder.
Retain controlled red/green, exact stop and poll refusals, immutable deadlines and
original assertion inventories outside checkout. No general Busy retry, fabricated
completion, production repair, source formatter or broader acceptance is authorized.

## Independent composed capacity and fixture acceptance

### 1. Scope and trigger

The stored `check-composed-context-window-fixtures.json` parses with exactly
verdict/summary/findings/evidence, PASS and findings[]. Its explicit
`acceptance:none` preserves the distinction between the bounded product verdict
and workflow acceptance. This accepts the four delivered capacity paths together
with the single-file controlled host fixture increment. Earlier pending-review
statements above describe their original stages and are superseded only within
this composition. No production host repair or broader task completion follows.

Actual outputs are under
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/88c5a57b-a277-40c7-ad61-d4d43e892bbb/backend-capabilities`:
`context-window-host-fixture-delivery.md`, SHA256
`db01d41cfefdb75c0c04b8351d6c01ef3597d904794457afc542413cd19e6ebc`, and
`check-composed-context-window-fixtures.json`, SHA256
`4386d311cd664638c9dcb0891dee39f103c6e0fcf53a3e182f76d984bed60e3c`.
The writer's pending-review statement records delivery time; the later stored
checker is the current independent verdict. Both approved scopes remain under
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun`.

### 2. Signatures

```rust
// minipi-api::snapshots, on both ModelOption and SelectedModel:
pub context_window: Option<u64>
// Private constructors in minipi-backend/src/backend.rs:
fn model_context_window(model: &crate::pi::protocol::AvailableModel) -> Option<u64>
fn model_option(model: &crate::pi::protocol::AvailableModel) -> minipi_api::snapshots::ModelOption
fn selection_from_snapshot(selection: &crate::pi::protocol::SelectionSnapshot)
    -> minipi_api::snapshots::Selection
```

Existing settings_snapshot/session_snapshot remain the shared query/publication
constructors. No command, reducer, wire/persisted schema, public host signature,
dependency or observation owner changes. These model DTOs are not Serde wire
messages. ConversationSnapshot.context_tokens remains retained used context.

### 3. Contracts and owners

The conversion is exactly
`model.metadata.get("contextWindow").and_then(serde_json::Value::as_u64)`.
Catalog rows copy their originating AvailableModel. Local and confirmed selected
models copy their own originating AvailableModel, even if a same-provider/ID
catalog row has a different capacity or no matching row exists. Recorded
selection retains selected_model=None. Unknown capacity receives no catalog or
provider fallback. Zero is known. No percentage, clamp, color or formatting
arithmetic moves into Backend. Session/Settings queries, SessionChanged and
atomic bootstrap/overflow resync clone these shared projections without starting
work, consuming receipts, allocating identities or renewing deadlines.

Only binding/tests.rs migrates existing bodies, exactly:
`rework_initial_and_recovery_validation_keep_timeout_proof_after_late_join`,
`rework_validation_result_sent_before_thread_completion_cannot_publish_or_erase_timeout`
and `actual_host_partial_release_failure_keeps_outgoing_owner_and_original_progress`.
Eight appended private helpers and three controls use actual queued WorkerSpawner
jobs, acknowledged Stepper pumps and isolated fake offline/runtime candidates.
Actual poll/start jobs return before release capture. Original requests/results,
exact stop, receiver claims, physical producer obligations and outgoing retirement
remain the completion authority; queue emptiness proves no readiness. Real
filesystem invalidation and physical validation threads retain their owners.
Shared Stepper/ControlledRuntime/inject/observe/prepare/cancel/stepped_fixture and
verify_sticky_validation_and_late_join bodies remain byte-identical.

### 4. Validation and error matrix

| Input or control | Required result |
| --- | --- |
| contextWindow 0, positive u64 or u64::MAX | Preserve Some(value) exactly |
| Missing, null, negative, fractional, float256.0, string, bool or oversized number | None under locked serde_json1.0.151 as_u64 |
| Selected unknown/zero versus known same-identity catalog | Preserve selected origin independently |
| Recorded identity only | selected_model=None; invent no capacity |
| Entered real held poll during Validate/Commit | Busy, zero stop effects, unchanged source and retained failed operation/proof after real poll join |
| Actual fail_stop dispatch | stop enters once, TimedOut maps to DeadlineExceeded, PartialTeardown retains original resource/request/progress |
| Registered stop queued past original750ms | Zero stop calls; late real job cannot dispatch, revive success or erase failure |
| Validation unfinished/result sent before completion past original300ms | Sticky failure; late physical join cannot publish or authorize recovery |

### 5. Good, base and bad cases

Good: selected Some(0) survives catalog refresh and overflow even when the catalog
knows another capacity. Base: missing metadata remains None through query/event/
bootstrap. Bad: fill capacity from catalog identity, compute Backend percentages,
retry arbitrary Busy, renew a deadline or infer retirement from an empty job queue.

### 6. Fresh independent controls and preservation

Durable raw receipts, actual exits, distinct names, scripts and input/body/assertion
inventories are under
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/snapshot-completeness-start-PMOgWk/host-fixture-evidence/{writer,check,docs}`.
Fresh independent gates used direct serial locked/offline/j1 Cargo and
test-threads=1, target `/tmp/mpi-check/target`; TMPDIR/TMP/TEMP all used
`/tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/context-window-projection-tmp`.
Other target owners were inspected and left alone. This docs stage runs no Cargo.

| Independent receipt | Actual result | Raw log SHA256 |
| --- | --- | --- |
| check/backend-final | 417 passed/0 failed/ignored/filtered, exit0 | `6a76888196e966e464c615254b176a678546ec660d8fb82ae11c08ec1d8042e9` |
| check/api-final | 19 passed/0 failed/ignored/filtered, exit0 | `d8da160dc841ed3d398d0b830aeabbd75d1a887b4ea499bbe297aac8183e5f9f` |
| check/clippy-final | Strict API/Backend lib+tests, exit0 | `2b34696728dc82b03cbf6311d7e3a6a41658bbde097834c3010a78bc82842c1a` |
| check/rustfmt-final | Five paths, edition2024/skip_children=true, exit0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| check/whitespace-tracked and whitespace-cached | exit0, empty diagnostics | same empty-log hash |
| check/whitespace-added-host and whitespace-added-doc | Actual no-index exit1, empty diagnostics | same empty-log hash |

Count436 distinct fresh tests once. Focused writer3/0 and three migrated1/0
controls overlap full Backend. Capacity controls cover integer conversion,
provider identity, selected/catalog disagreement/absence, explicit-local refresh,
actual issued/correlated get_state, retained context_tokens123, query/event/
bootstrap/overflow agreement and unchanged work/send/start/completion/deadlines.
Host controls retain both recovery branches, all session names, actual invalidation,
genuine release/progress, one-stop count,750ms/300ms deadlines, result-send versus
thread completion, late join, repeated sticky failure and recovery refusal.

Independent preservation records72 original function/method bodies,69 protected
byte-identical bodies and all441 original assertion expressions in order.
Reversing only the three migrations reconstructs the complete original prefix.
The earlier Backend130-test/1222-assertion prefix remains byte-identical; API18/
104 remains after exactly one authorized context_window:None fixture addition.
All four context paths remain byte/mode identical to host-fixture entry.

Current composed inputs all have mode33188:

| Rust path | SHA256 |
| --- | --- |
| crates/minipi-api/src/snapshots.rs | `46e022ed66ecc76f8032d0d0c09e1cd26cf927fcf0ff798fe557d937089eeef2` |
| crates/minipi-backend/src/backend.rs | `1abea34a7ed56078fdddb93d9466c05ccf8154a30c52deefa7c6e9f7a9161eb3` |
| crates/minipi-api/tests/service_semantics.rs | `7c4d3b79529147ab0bd3989c718a7466fab12baf1dd2817c7ea3f1fcc2f5b2e3` |
| crates/minipi-backend/src/backend/tests.rs | `bec45c030c90dc93a688f20f27936650da743a05a521d041b7b738a7cc1e69e0` |
| crates/minipi-backend/src/app/backend_host/binding/tests.rs | `62f5c4a657533b527a39adc04aba264d608e2243819537fb5a204b6520a87a77` |

Independent165 bounded recorded inputs have before/after drift[]; inventories
are not exact compile graphs. Raw/text/NUL index and cached bytes remain unchanged:
89 staged changed paths/473 entries, noStagedFiles=false, text SHA256
`35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`,
cached SHA256 `799861c97886c3278e84b2274b04ba671ecb46552befeab321b72de2efd981b4`.
Branch refactor/backend-capabilities and HEAD472d33565dea78274d2b98a61bf62c74c76a27cd
remain unchanged. Existing unrelated UI bytes are preserved with no actor attribution
or presentation acceptance. Docs receipts validate current source/modes/index,
links/anchors/manifests/whitespace and report own keys with Node; the unsupported
preserveStagedIndex negative control must fail. No source/test/dependency writes,
staging, restoration, commit, archive or task checkbox changes are authorized here.

### 7. Wrong versus correct and retained failure chronology

Wrong: label recovered checked delivery as product PASS, or attribute the old
mutex owner from source reachability. Correct: retain actual failed receipts,
the later scoped independent verdict and the unknown historical actor separately.
Controlled sequencing establishes a fixture precondition and truthful refusal;
it proves no production producer defect or production host repair.

Original writere0b63dfb/workflow2ee70079 failed at2026-10-10T08:51:42Z with
HTTP/2 stream failure, exit1, rejected acceptance and missing report. Same-protocol
producer05ec5b18 delivered a checked report only. The actual retained delivery.md,
diagnosis.json and retention.json live in
`snapshot-completeness-start-PMOgWk/completed-context-window-report-and-diagnosis`
under the recovery parent. All1127 copied files/25888417bytes verify missing[]/
drift[]. That packet's independentVerdict=null/fullBackendGateMet=false records
its historical stage. Earlier N2RVZE failed retention remains preserved.

Initial Backend414/0 exit0 predates the final context assertion. Final413/1
exit101 failed initial/recovery validation at2903 with Validating Busy. The
unchanged-source412/2 exit101 retry failed partial release at2516 with stop0
versus1 and result-before-completion at1084 with Releasing Busy. Their actual raw
logs remain failed. Historical API19/0, strict/fmt0 and added no-index1 are separate.
Research traced reachable real poll/capture contention and pre-dispatch failure
paths; raw history identifies neither lock holder nor nested zero-stop cause.
Writer feedback-red0/1 exit101 then exercised actual held-poll Busy; controls-1
and controls-2 are scaffold compile101 with no tests, not behavioral reds.
Corrected controls3/0 and each migrated1/0 precede final writer417/19 and fresh
independent417/19. These runs are separate, overlapping evidence, never summed.

Full typed UI/editor-text/composer/close, B2-L3/B3/B4/B5, native/SDK/Pi/provider/
remote and whole-task acceptance stay open. Historical UI521/18 and workspace
fmt1 remain failed. No next implementation lease is granted by this record.
