# Implementation and registration

## Authorized stage

Implement and register six foundations, verify the combined result, and deliver it for confirmation. Unified call-site replacement remains a separate gate.

## Lane board

All lanes use `/tmp/minipi-ui-component-foundations-20261012/lanes/<lane>`, detached at the captured HEAD and overlaid with the same working-source snapshot. Each writer owns one independent contract. Registration is parent-owned.

| Lane | Claimed files | Decision | Focused gate | Handoff |
| --- | --- | --- | --- | --- |
| pane-tabs | `ui/components/pane_tabs.rs`, optional `pane_tabs/tests.rs` | Shared tab/header geometry and semantics | Virtual tab bounds, accessible names, selection/callbacks | Native managed lane report and owned files |
| icon-action | `ui/components/controls.rs`, optional `controls/tests.rs` | Additive project icon action recipe | Virtual name, activation and disabled behavior | Native managed lane report and additive diff |
| image-tile | `ui/sessions/panel/image_tile.rs`, optional `image_tile/tests.rs` | Cached thumbnail/gallery renderer | Distinct bounds/fit, fallback, original-image open | Native managed lane report and owned files |
| setting-trigger | `ui/sessions/panel/setting_trigger.rs`, optional `setting_trigger/tests.rs` | Common focus/expanded/Confirm trigger structure | Painted keyboard activation and expanded state | Native managed lane report and owned files |
| extension-binding | `ui/sessions/panel/extension_binding.rs`, optional `extension_binding/tests.rs` | Request-scoped answer binding | A/B/A, completion cleanup, stale identity/refusal | Native managed lane report and owned files |
| draft-binding | `ui/sessions/panel/draft_binding.rs`, optional `draft_binding/tests.rs` | Editor-to-slot synchronization | Independent slots, late update, refusal guard | Native managed lane report and owned files |
| integration | `ui/components.rs`, `ui/sessions/panel.rs`, task evidence and new foundation contract | Import only leased files and register modules | Serial combined Cargo gates and preservation | Parent acceptance evidence |

Paths in the claimed-files column are relative to `crates/minipi-ui/src`. Writers do not migrate existing renderers or change tests outside their owned modules. Distinct worktrees prevent source overlap; the parent is the sole writer to the primary checkout.

## Steps

- [x] Capture source and index preservation evidence; prepare and verify isolated lanes.
- [x] Launch the six exclusive implementation lanes in one native asynchronous workflow.
- [x] Inspect each durable handoff and reject out-of-lease edits or speculative behavior changes.
- [x] Import the new files and additive controls, then register the modules with restricted visibility and narrow staging rationale.
- [x] Run read-only formatting and serial locked/offline compilation, focused tests, architecture checks, and strict Clippy.
- [x] Run a fresh independent Trellis checker on the combined task delta; resolve in-scope findings and repeat affected gates.
- [x] Verify preserved index entries, original production call sites, and unrelated work; record later staging separately.
- [x] Record the source-bound validation receipt and deliver the foundation stage. Await confirmation before migration.

## Validation commands

Use `cargo +stable`, `--locked --offline -j1`, and `--test-threads=1`; keep complete logs and actual exit status. The parent owns an isolated target under the task's external preparation directory. Writers must not launch parallel Cargo jobs.

```sh
cargo +stable check -p minipi-ui --all-targets --locked --offline -j1
cargo +stable test -p minipi-ui --lib ui::components --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::image_tile --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::setting_trigger --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::extension_binding --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::draft_binding --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo +stable clippy -p minipi-ui --lib --tests --locked --offline -j1 -- -D warnings
```

Broaden to existing panel regressions or the UI library suite when compilation, review, or changed test seams reveal a material concern. Keep inherited failures under their original receipts. Do not replace existing assertions or modify unrelated dirty source to manufacture a green result.

## Accepted validation

The actual completed receipts are in
`/tmp/minipi-ui-component-foundations-20261012/validation/`:
`combined-ui-check-r4`, five `foundation-*-r2` focused test gates,
`foundation-ui-architecture-r2`, `foundation-ui-clippy-r2`, and `foundation-format`.
All nine gates exited zero with no source drift. The focused groups contain 23
distinct tests; architecture adds 12, for 35 distinct passes. Repeated runs do
not add cases. The continuation also completed nine gates with the filename
prefix `continuation-final-r1` in that validation directory; this prefix is not
a directory. Their byte-exact receipts/logs are copied into
`research/verification-20261012/` with source hashes and a manifest. The two
passing cycles are distinct evidence and their overlapping tests are counted
only once.

The independent repair review produced scoped PASS in native run
`75619541-026d-4867-819e-86613fb79af0`, with checked staged-index preservation.
Both icon-action fixture findings are resolved by a retained, painted focus
scope and `Selectable::is_selected()`. Production helper behavior was unchanged.

The frozen baseline's i32 working-dot errors and the original 3-pass/2-fail
component receipt remain unsuccessful historical evidence. Live usize repairs
in the working indicator and its original tests were preserved. Later staging
changed while source remained identical to the accepted inputs; retain that
state rather than restoring the old index. See `research/acceptance.md`.
Production migration and native visual acceptance remain pending confirmation.

The continuation's additional independent source review
`300d1a6a-92c3-4778-ac0a-0f277ed815c1` also returned source PASS. Its native host
delivery was rejected because concurrent staging changed after launch; the
actual failed status is preserved in `research/verification-20261012/`.
The user then explicitly authorized a task commit after PASS without blocking
on other concurrent modifications. No source changes or additional test/review
cycle were needed for that staging-only difference.

## Confirmed migration stage

User instruction: “开始替换”. The implementation boundary is real consumer
adoption of the accepted six modules; backend/domain transport and native launch
are outside this stage. Preparation and receipts live under
`/tmp/minipi-ui-component-migration-20261012`.

| Lane | Exclusive leases under crates/minipi-ui/src/ui/ |
| --- | --- |
| pane-tabs | files/surface.rs, workspace/subagents.rs, components/pane_tabs.rs |
| icon-action | shell/layout.rs, shell/notices.rs, workspace/navigator.rs, files/panel.rs, subagents.rs, components/controls.rs |
| image-tile | sessions/panel/rows.rs, information/sections.rs, image_tile.rs |
| setting-trigger | sessions/panel/settings.rs, setting_trigger.rs |
| extension-binding | sessions/panel/extensions.rs, extension_binding.rs, tests/extensions.rs |
| draft-binding | sessions/panel/composer.rs, attachments.rs, transcript.rs, draft_binding.rs, tests/composer.rs |
| parent integration | sessions/panel.rs, task/spec records and conflict-safe import |

- [x] Preserve current sources/index and prepare six isolated lanes.
- [x] Migrate all leased production sites, with parent-owned field registration.
- [x] Inspect lane deltas and integrate against their exact captured baselines.
- [x] Run full UI lib tests, architecture, all-target check, strict Clippy and
  changed-file formatting serially. This includes rows/transcript regressions.
- [x] Obtain independent full migration review and resolve in-scope findings.
- [x] Record current acceptance and preservation without relabeling historical failures.

The final source scope is 25 files: the original 23 lane files plus panel.rs and
one attachments test fixture. Compiler repairs are an unused pane import and
the test's removed-field observation. Full fixed UI execution remains raw FAILED
783/4; architecture12, all-target check, strict Clippy and 25-file read-only format
pass. Four exact old-implementation controls reproduce the failed cases while
all 853 outside entries remain identical. Live scoped hashes match the fixed
verification; concurrent outside changes are not accepted as a whole-checkout
PASS. See research/migration-acceptance.md and its retained raw receipts.
