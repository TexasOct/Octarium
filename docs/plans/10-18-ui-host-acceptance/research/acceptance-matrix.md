# C4 acceptance preparation matrix

This is an independent partial audit of the C4 checkout, relative to the captured
dirty baseline. C1, C2 and C3 candidates have not been integrated here. `attested`
report criterion-1 is a handoff-format contract, not parent acceptance. Every
parent AC remains open at integration level. No full workspace or native PASS is
claimed. Source inspection and imported receipts are labelled separately below.

## Evidence actually executed by C4

| Receipt | Exact scope and result | Source qualification |
| --- | --- | --- |
| `focused-public.receipt.json` / `.log` | architecture 3 PASS; public_registration original 4 PASS / new 1 FAIL; whole command exit101 | Initial c4-owned target built local packages; preserve original failed command |
| `focused-doc.receipt.json` / `.log` | Rustdoc compile-only 1 PASS, exit0 | Original inventory binds guide/framework; no runtime interaction inferred |
| `focused-public-r2.receipt.json` / `.log` | public_registration 5 PASS, exit0 | Verbose rustc explicitly compiles c4 `tests/public_registration.rs`; same own target, no copied local-package cache |
| `static-audit.log`, `original-test-inventory.json` | 107 original test-bearing files, 622 lexical identities: 105 exact files, one exact prefix, one exact original test after imports | Preservation inventory; not 622 executed tests or completed migration |

Distinct executed C4 cases: architecture3 + public_registration5 + doc1 = 9,
including three added controls. The original four public controls repeat in r2;
count them once. Architecture and guide/framework inputs are unchanged since
their original PASS; they were not rerun. The failed new fixture reconstructed a
registration with the same key/content, which correctly failed exact-close
admission. The correction retains the original registration, adds an explicit
refusal assertion for the reconstructed registration, and keeps accepted-close,
canonical restoration, factory count, old/new entity and pointer-edit assertions.
No product code changed.

## Parent AC1–AC10

All paths in this table are relative to `crates/` unless stated otherwise.

| AC | Source / original or candidate test mapping | Available evidence | Remaining acceptance requirement / owner |
| --- | --- | --- | --- |
| AC1 new kind | Framework public `PanelRegistry`, `PanelRegistration::new`, `DockHost`; `public_registration::ordinary_page::sample_opens_captures_and_reopens_via_registered_factory` | C4 PASS: ordinary content under stock Root, actual edit button, duplicate open retains entity/state, capture, exact accepted close, full WorkspaceSnapshotAdapter validation, factory reopen and second actual edit; original four codec/preflight/live-map tests also PASS | Real application registry / mixed-feature integration depends on C1/C3. Sample is fixture composition, not production page migration |
| AC2 retention/focus | `presentation_lifecycle::{plain_page_retains_draft_focus_and_activation_with_painted_close,remount_keeps_original_content_and_retires_old_requests_across_hosts,targeted_open_uses_original_group_and_refuses_foreign_or_retired_targets}`; real Session host and Terminal lifecycle tests; App hosting tests | C4 inspected original assertions and preserved bytes. Incoming Framework28 and Terminal16 receipts are scoped predecessor evidence. New public sample proves retained local state for duplicate open only | Real mixed split activation, keyboard focus and exact Session/composer/File editor identities; C1 final source not dynamically verified, P1 omit/remount rework open. Parent integration owner |
| AC3 close | `host_lifecycle::original_request_is_pending_cancelled_and_accepted_once`; `presentation_lifecycle::{plain_page_retains_draft_focus_and_activation_with_painted_close,equal_unknown_leaves_close_exact_instances_after_movement}`; original Terminal cleanup and Session controller close assertions | New C4 public test PASS protects exact registration fence and stale accepted request after reopen. Other lifecycle cases inspected / incoming receipts only | C1 P1: Session commit pending → layout omits → remount exact registration → original receipt completion must settle exact live page before App forgets its obligation. Also replacement-instance negative control; File Save/Discard/Cancel/Conflict/Pending through original owners; Terminal physical settlement. No current-source C1 PASS |
| AC4 restore | `restore_compatibility::{full_validation_precedes_ready_pending_and_live_adoption,canonical_and_duplicate_rejection_invoke_no_factory,settled_failure_retry_and_close_keep_original_completion_fences,accepted_close_reopen_and_other_host_reject_original_late_result,synchronous_rejections_survive_later_factory_admission_failure}`; Workspace original late-reorder tests | C4 public original live-map and duplicate preflight PASS; new public canonical reopen PASS. Framework restore suite only inspected / incoming Framework28 receipt | Cross-feature original resource acquisition completions after live movement, selected-workspace changes, cancellation and invalid full layout without partial mutation. App integration |
| AC5 main Window | C2 `window.rs`, `window/close.rs`, `tests/window_host.rs`, App `launch.rs` candidate | Parent independently reviewed C2 exact8-path source PASS and Framework31/App9 receipts; C4 read handoff, not re-executed. None of these files is integrated into c4 | Actual Desktop RootStartupResources/SelectedBinding/startup wrapper and original close provider absent; bootstrap still old Workspace app path. Implement and validate same original AppView. Parent integration |
| AC6 direction | C4 `architecture::{framework_declares_only_shared_production_layers,shared_production_paths_cannot_point_back_to_framework_or_features,declaration_guard_includes_target_and_build_edges_but_excludes_dev_fixtures}` | 3 PASS on declared framework → shared UI/domain/syntax production closure; target/build edges included, dev fixtures excluded, aliases/multiline dependency syntax refused | Serial resolved metadata/tree normal/build/dev graphs and production business-dispatch/source audit on frozen combined tree. Declaration checks do not run nested Cargo or establish resolved transitive graph |
| AC7 wire/unavailable | Framework `src/snapshot/tests.rs` eight controls; fixed legacy/future fixtures; public original unchecked-wire limits/full validator and live unknown tests; restore failure/retry test | Original four public tests PASS; snapshot/restore tests preserved and inspected, incoming core receipt scoped only | All five legacy payloads, unknown exact raw leaves, active indexes and future bounded schema on integrated capture/restore. Default `dock/placeholder.rs::render` is `Empty`; close requires bound sink and retry is programmatic. Painted readable failure/Retry/unavailable action is not established. C1/core + App owner |
| AC8 Root/native | C4 new sample uses normal Kit init + Root and actual pointer controls; C2 two-root dialog/popup/focus/close suite; original Shell chrome3 | New C4 sample PASS at TestPlatform level. C2 candidate evidence reviewed by parent, not integrated. Shell chrome source unchanged here; suite not run by C4 | Real Settings/sidebar/main close composition, painted overlays and supplied Window callbacks in combined App. macOS traffic lights/drag/double-click and Windows hit regions/native controls, Linux decorations require separate native evidence; all unavailable here |
| AC9 all pages one engine | C1 Session/Terminal adapters + App candidate; C3 File/Subagents/exact Agent adapters | C3 candidate report: check/strict Clippy exit0, host_adapter6 PASS, independent review pending at parent steering. C4 did not rerun or integrate; original Workspace engine still present | Register all five kinds/factories in one original scoped registry, route actual owner close/restore, preserve drafts, dirty decisions, child view-only close/drawer/float and Terminal obligations; retire old live engine only after direct caller migration. No legacy host facade |
| AC10 tree/assertions/guide | `original-test-inventory.json`, `source-retirements.json`, original assertion map and owner-spec proposal; actual adding-a-page guide with C4 sample | C4 guide Rustdoc1 PASS, public sample1 PASS, architecture3 PASS. All 107 original test-bearing inputs accounted for here; no test moves/deletes | C1/C3 original assertion migration receipts, update pre-existing UI architecture assertions that currently require old Workspace files, complete retirements and real Desktop assembly, then final owner specs and workspace gates. Unrelated owner files untouched |

## Incoming failures and native evidence boundary

`incoming-evidence.json` records SHA256, original exit, final test summaries and
all 69 failing test names/locations from `incoming-all-tests.log`. That command
passed App8, then Sessions ended **343 passed / 69 failed / 40 ignored**, exit101;
Cargo stopped there. Separate incoming remaining log covers Framework28,
Terminal16 and Workspace13. Their counts do not turn the original full command
green. Strict five-package Clippy and changed-path formatting have separate
scopes; workspace fmt remains a raw failure. LSP timeouts are inconclusive.

The older B5 warning-cleanup record has a different Sessions inventory:
420/107/40 and exact staged-source controller control23/107/40. Continued B5
Workspace accounting spans an abort plus isolated names (264 PASS,32 assertion
failures,9 crashes,25 ignored), not a completed green suite. That source-bound
control cannot classify the current69 as proven historical failures. Symptoms
`the startup settings reads settled` / `the session owns a live generation` are
correlation only. Preserve every incoming red; use exact current-source controls
before assigning causation. Suggested owner: Sessions fixture/service owner,
coordinated by parent; C4 does not weaken, skip or expand timeouts.

No C4 native windows, system clipboard, installed SDK/provider execution or OS
chrome actions ran. A real TestPlatform callback proves its virtual route; it
cannot prove compositor pixels, accessibility tree or platform hit testing.

## Candidate boundaries read on resume

- C2: exact8 patch `571509f96e05ed085516212056ab61f939b99016925af6cf5c9f28d8d8466114`;
  parent source-review PASS, Framework31/App9. Concrete Desktop/close/native open.
- C3: exact16 patch `06f14e163031d67c4c1e8a58eae9413a7bfdb57fd283d75e5ca1c8119aa4c5e7`;
  check/strict Clippy and six host-adapter passes. Parent independent review
  `a88397ef-f3e8-4909-bfc3-fde7173e1958` was in progress at latest steering.
- C1: original owner is doing targeted P1 rework, without Cargo authorization at
  that steering. Final source has never passed its current dynamic batch.
  Neither its attestation nor another candidate's shared-framework PASS accepts
  that App source. AC2/3/10 remain open.
