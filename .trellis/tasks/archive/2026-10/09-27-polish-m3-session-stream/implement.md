# Implementation plan: Unified information bodies

Status: stages 0–4 passed for R4/R21–R26. R27–R29 are implemented. Current R30–R36 acceptance continues through Rust virtual-window tests; complete rich Markdown and historical parent gaps remain open. The frozen earlier record is `research/baseline-stream-implementation.md`.

## Current Rust acceptance plan

The user requested Rust-native testing without Python or occupying actual desktop windows. This section supersedes every unfinished actual-window/Python instruction below. Historical completed desktop checks remain evidence for their recorded source. Continue the ordinary task with Goal mode inactive.

- [x] Adopt the existing Rust GPUI test platform and stop further actual-window launch/input/capture. The last known owned fixture PID56872 is absent at the current shell observation; do not reopen it.
- [x] Map inspected R30–R36 production Rust test bodies, assertions and test-platform constructors in `research/rust-native-acceptance-map.md`. Distinguish production integration from helper/unit coverage and record uninspected support. The map is not an exhaustive acceptance audit.
- [x] Diagnose the isolated 2,000-row plain-tail gesture with Rust checkpoints and owned-child samples; preserve incomplete-run logs and original supervisor provenance. Both immediate/staged runs completed zero tests and stalled in paint range projection before selection query/Copy. The old lane released all processes and corrected its false user-cancellation attribution.
- [x] Validate the adopted method by running the existing production command/locale suites directly through Cargo, without Python or actual desktop windows. They passed 5/0/0 and 7/0/0 with exit0, exact 28,777-byte full selection/Copy, unchanged 224 frozen inputs and staging, and reaped/released Cargo processes. Packaged receipts: `research/additional-delivery/post-command/verification/rust-virtual-acceptance/`.
- [ ] Resolve the long plain-tail selection/Copy acceptance gap within the public API/dependency constraints. A diagnosed paint stall supplies no completed behavior verdict.
- [ ] Fill meaningful coverage gaps through the existing production harness, retaining exact bytes, actions, current full extents, descendant focus, navigation epochs, state identities, close acknowledgements and isolated durable reopen.
- [ ] Independently check any new test/product changes. Run justified focused Cargo gates directly, with unchanged dependencies and protected Markdown tests. Repeat broad completed gates only when changed inputs or unresolved findings require it.
- [ ] Update acceptance records, specs and delivery provenance. Keep raw failed-suite accounting and complete rich Markdown's public-API decision visible; do not claim task completion or archive from a test-method change.

Use the existing Cargo test targets with `--locked --offline -j1` and `--test-threads=1`. Virtual windows and test clipboard stay inside the test platform. Do not use an artificial action Host, selection setters or injected list offsets for the behavior under test. Actual macOS accessibility/event routing and native FPS require separate evidence and are not part of this acceptance run.

## Current registry-only Base request

- [x] Back up the two Cargo files, exact Base directory and current staged entries outside the checkout.
- [x] Remove only the Base path override and local crate; preserve existing version constraints and unrelated source.
- [x] Resolve the unchanged Base version through crates.io, record metadata/tree and lock diff, and run all-target check/build plus the existing focused Markdown tests.
- [x] Obtain independent scoped check, update the dependency contract and record actual passing checks and remaining upstream regressions. Do not restore the patch, weaken tests or claim full Markdown acceptance.

The removal and independent review passed. Base resolves to registry 0.7.0; 208 local files are removed. Check/build and fresh strict Clippy passed. Existing Markdown tests report 14 passed and 3 failed, with no ignored cases. The removal report is `research/execution-logs/base-registry-removal/report.md`; the independent report is `research/execution-logs/base-registry-check/report.md`. Broader stream/native and Markdown acceptance remain open.

## Planning readiness

- [x] Record option 1 in PRD R4/AC2: unboxed outer information bodies, subtle fill only in expanded JSON/code sections.
- [x] Define typed summary/detail contracts, common geometry and exact-ID operation pairing.
- [x] Define independent source/display/disclosure identities and scoped source navigation.
- [x] Inspect source mutation paths and specify transient revisions/provenance without domain or protocol changes.
- [x] Verify installed scroller anchor/offset APIs and specify the session-private ListState compatibility wrapper plus safe regrouping/header fallback.
- [x] Independently review architecture/order/content/identity, resolve both handoff findings and obtain focused PASS; check the chosen viewport adapter against installed source/API evidence.
- [x] Validate curated context manifests (8 implementation/10 check entries), confirm no authored product edits or index changes, and record concurrent/formatter changes separately.
- [x] Prepare the final planning summary for user review; formal design and execution artifacts are converged.
- [x] Obtain explicit implementation approval before product-code work: the user requested completing and executing the plan after the three-defect scope was presented.

## Stage 0: Establish the current baseline

- [x] Capture live task-owned sources, staged/unstaged patches and index hash outside the worktree. Baseline: `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-stream-goal-baseline-4r1prcp5`. Preserve unrelated changes in the shared checkout.
- [x] Run the focused panel tests once and save full output. Current execution baseline: 37 passed/5 failed in `/tmp/minipi-stream-goal-baseline-panel.log`.
- [x] Repair task-owned observation/alignment regressions with scoped semantic IDs and measured column assertions. Full-content, reversible disclosure, streamed tool and diagnostic regressions pass.
- [x] Confirm all focused panel/composer tests pass, including the nine composer interaction tests. The current R26 panel filter passes 96 tests, including Retry, marker preservation, tool-only folding and localized activity states.

Rollback point: live pre-edit snapshot. No grouped rows or new identity store in this stage.

## Stage 1: Common content and information layout

- [x] Add feature-private `content.rs`, `tool_summary.rs` and `information.rs`; keep `rows.rs` as the variant adapter. Concrete enums/structs replace localized string comparisons.
- [x] Separate summary from detail values. Headers stay bounded during expansion, JSON occurs once, and distinct raw/normalized metadata remains available.
- [x] Implement explicit file/execution/delegation adapters and conservative unknown-tool fallbacks with at most 60 Unicode characters plus an ellipsis, preserving text punctuation.
- [x] Migrate tool input/result, Thinking, raw/image fallback, terminal, marker, notice and diagnostic bodies to one layout owner; retain user bubbles, prose and placeholder behavior.
- [x] Apply section-only `surface_container_low` fill in source; keep headers/outer bodies/text unfilled. Native comparison remains a Stage 4 gate.
- [x] Limit disclosure toggles to tool/terminal headers; other information is directly visible without a disclosure slot. Detail selection/Copy and localized role/severity/disclosure semantics pass with scoped observations.
- [x] Render and measure 400/1200 px panes in both themes, including the 880 px column and separate code background/payload edges.
- [x] Verify short/long tool collapsed defaults, directly visible non-tool content, stable tool headers, payload occurrence/recovery and exact terminal whitespace through actual `cmd-c` selection.
- [x] Complete R24 in `settings.rs::render_settings_status`; three rendered tests verify inset/compact action, originating Retry/draft behavior and pending click suppression.

Rollback point: retain one source item per virtual row. No display-count change until Stage 3 passes.

## Stage 2: Projection metadata and identity tests

- [x] Add transient source/stream revisions and epoch/completion metadata through `provenance.rs` and the resource mutation owners, without payload/lifecycle changes.
- [x] Implement the mutation table, including phase/activity/no-op preservation and rejected-event guards.
- [x] Cover accepted/implicit starts, updates, generation changes, batched MessageEnd/TurnEnd/AgentSettled, multiple completions and notification append.
- [x] Distinguish ordinary visible completion from marker/empty/hidden/mixed outcomes; no range-only identity transfer.
- [x] Preserve actual sparse indexes and reject ID replacement, duplicate IDs, changed kinds/roles and reindexed final correspondences.
- [x] Verify bounded completion metadata, conservative mutable-history invalidation and retirement of exited-generation partial drafts.
- [x] Exclude draft/disclosure-only changes from content invalidation; retain the existing controller accessor boundary.
- [x] Add `presentation.rs` with source/display identities, typed adapters, exact-ID segments and source/section mapping.
- [x] Verify source coverage and unique keys across mixed/streaming/image/raw/hidden content.
- [x] Verify all ID/order/boundary cases; independent review added boundary-role and sparse-stream duplicate regressions.
- [x] Verify unambiguous history/live and stream-to-committed correspondence; collapse uncertain replacements.
- [x] Verify projection/payload counters: token updates do not scan or format committed payloads, and row paint does not match/serialize.

Rollback point: metadata is transient; old source-row rendering remains active until Stage 3 is complete.

## Stage 3: Display rows, disclosure and viewport

- [x] Add the private ListState adapter, preserving used chrome/Jump latest/mask/bar/gaps/overdraw/notifications and dependencies.
- [x] Pass wrapper and single-source-row compatibility tests for offsets/following/input/final gap, pane switching, append, virtualization and inactive mounting.
- [x] Render cached DisplayRows with one row per operation and Input/Output sections.
- [x] Migrate valid legacy expansion to resource-owned namespaced DisplayKeys, retain source mappings and prune retired tracked keys.
- [x] Reconcile targeted splices and same-key remeasurement across append, equal-count completion/replacement and duplicate invalidation.
- [x] Capture/restore surviving source/logical offsets and retain paused/tail-follow behavior through public list APIs.
- [x] Add non-interactive stamped probes and read them after layout outside child list borrows; detail selection tests remain intact.
- [x] Defer visible/stale valid grouping, revalidate pending groups after scroll/Jump latest/tail re-engagement, and keep content current.
- [x] Split invalid pairs immediately with measured Output or primary/neighbor header fallbacks; tests assert the fallback explicitly.
- [x] Verify nonzero/equal-count/top-padding/shrink/empty/user-navigation/revision-width-disclosure restore cases.
- [x] Pass mounted/dormant/resize/theme/locale scroll reconciliation tests, including expanded output and collapse clamps.
- [x] Verify bounded long-list virtualization and no heavy inactive rows, with source/key-based assertions.

Rollback point: revert only this stage if wrapper/mapping/viewport tests fail; retain the common rendering layer and resource metadata with the stock scroller and without grouped rows.

## Stage 4: Independent acceptance and evidence

- [x] Complete R25 marker preservation: omit proven redundant normalized detail lines and retain complete raw/mismatched details. R25 rendered tests, independent review, four native views and the 587-test all-target run passed. R26 now shows these markers directly; its rendered long-model/full-content tests pass.
- [x] Complete final R26/AC22 review and native acceptance: only tools fold; all other information is complete without arrow slots. Rendered light/dark 400/1200 px checks and twelve fresh native views pass. Independent re-review accepts both repaired findings.

- [x] Run format/type checks and focused panel, app-session and resource suites. Final stable-source checks pass: panel 96, app sessions 4 and resource 39; all 199 inputs match current source.
- [x] Run architecture/performance checks and compare full-suite/strict Clippy output to the known baseline. Final architecture 10, all-target 599 library + 10 architecture, strict Clippy and build pass. The concrete empty-marker fixture race was repaired without changing consumer assertions; earlier unproven timeouts remain historical.
- [x] Independently review content preservation, ambiguity, disclosure/Copy, viewport reconciliation, projection cost and surface source. Information-body, R24 and R25 checks passed. R26's two findings were repaired and accepted in focused re-review; native comparison remains separate.
- [x] Complete the final native matrix. Original ten information-body captures, terminal output and four R25 marker views remain archived. After desktop unlock, eight R26 tool top views and four lower information views were captured and personally inspected. `research/native-acceptance/r26-capture-manifest.json` records owning PID/window, dimensions, source/binary hashes and image hashes. All owned capture processes were stopped.
- [x] Synchronize `.trellis/spec/backend/ui-module-guidelines.md` with verified source/rendered contracts: display mapping, section-only surfaces, tool-only disclosure, direct non-tool content and removal of the arrow slot. Final native views confirm the surface treatment.
- [x] Update current verification evidence without overwriting historical results. Preserve the original six failure classification and the earlier full-turn/markdown/duration gaps. Final R26 logs, 22 fingerprint sets, current-source audit and twelve accepted native views are archived.
- [x] Refresh the scoped delivery bundle from this revision's live baseline and final source. Fourteen owned files reconstruct exactly; ten shared comparisons retain adjacent concurrent work. HEAD lacks the Cargo/application foundation, so retain the baseline-relative owned patch and shared-hunk review without committing unrelated staged foundation work. Export preserved all 431 current staged entries and the live index hash.

## Stage 5: Readable message events and collapsible Thinking

- [x] Record `message类型的和thinking的json结构也请不要进行展示` and `thinking只需要能折叠展开展示思维链即可` as R27/AC23 and R28/AC24, superseding the affected R25/R26 presentation rules.
- [x] Snapshot the current affected files and latest index without changing staging; archive the supplied JSON screenshot and baseline metadata. `research/r27-r28-baseline.json` records six source files and 431 current staged entries.
- [x] Implement readable ModelChange/ThinkingLevelChange values in `content.rs`; prefer complete normalized detail and use explicit raw string-field fallback only when it is absent. Keep raw resource data intact.
- [x] In `presentation.rs`, suppress only User/Assistant/System protocol envelope/metadata rows after the existing tool-result/Bash path. Preserve normalized mixed blocks, literal text JSON, tool sections and unknown/custom/raw treatment.
- [x] Restore Thinking disclosure through `InformationKind::supports_disclosure`, used by presentation and `information.rs`, with one localized heading, no duplicate preview and an original plain-text detail section. Empty streaming thoughts retain the waiting placeholder; non-empty thoughts replace it. Model/level markers stay non-interactive.
- [x] Migrate marker/message tests and add meaningful regressions for full long values, missing/mismatched fallback, raw-data retention, mixed blocks/tool metadata, actual Thinking mouse/keyboard/Copy, streaming/completion/remount, source keys and narrow/wide light/dark geometry. The implementation's final transcript filter passed 40 tests; full-panel and final integration acceptance remain below.
- [x] Obtain `trellis-check` acceptance after implementation. Main inspected actual changes; full panel 102, fmt/check/strict Clippy pass. The checker removed stale marker branches, added seven placeholder cases and strengthened inactive-update retention. All six changed paths pass active LSP probes. Definitive integration and native gates remain below.
- [x] Refresh R27/R28 format/check/strict Clippy, focused suites, architecture, all-target tests and binary build. All eleven gates pass: panel 102, resource 39, app 4, architecture 12, i18n 15, all-target 613 library + 12 architecture. All 202 inputs match current source; 22 before/after sets are stable. Preserve the repaired path-alias preflight failure. R29 now requires refreshed acceptance.
- [ ] Capture and personally inspect fresh light/dark 400/1200 native Thinking collapsed/expanded and readable-marker/message views plus relevant tool states using isolated hooks; stop owned processes and clean hooks afterward.
- [ ] Synchronize specs and current PRD/design/implementation/acceptance/task metadata with verified R27/R28 behavior. Preserve historical evidence and documented wider-task gaps.
- [ ] Regenerate and reconstruct the baseline-relative owned patch and shared comparisons; verify current input hashes and unchanged latest staging. Complete a requirement-by-requirement final audit before reporting the goal complete.

## Stage 6: Empty Thinking adaptation

- [x] Record the supplied empty-Thinking screenshot/request as R29/AC25 without reopening authorization. Archive original screenshot and OCR observations; two Thinking labels have no readable body.
- [x] Snapshot affected current source and latest index; `research/r29-baseline.json` preserves three source/test files, 845 entries and the latest unchanged entry/raw hashes. Preserve passing R27/R28 source and eleven-gate evidence.
- [x] Add cached visibility for empty/whitespace Thinking while retaining semantic pairing boundaries and source positions. Include visibility in streaming topology; retain placeholder semantics. Main inspected the 17-addition/5-removal production diff.
- [x] Add projection/rendered regressions for history/mixed empty thoughts, boundary retention, actual block indexes, empty/nonempty transitions with visible prose, waiting progress and nonempty disclosure/Copy. Complete panel 112, all-target check and scoped fmt pass; first selector/TMPDIR failures are archived with their repairs.
- [ ] Obtain independent check acceptance and refresh required stable-source gates for current integration.
- [ ] Build a genuinely isolated native fixture; prove its hooks exist in the binary before capture. Inspect light/dark 400/1200 states, clean hooks/processes, rebuild normal product and finish delivery audit.

## Final integration repairs

- [x] Preserve literal Thinking and model/level values when the concurrent Markdown renderer handles other text; retain exact selection and Copy regressions.
- [x] Keep the actual workspace confirmation click and await bounded observable dialog dismissal; retain all deletion and persistence assertions.
- [x] Stabilize the existing reaped-reader test with an explicit completion channel. Preserve all 300 restart rejections, two reader slots, positive truncation/record evidence, Exited ordering and generation assertions; change no production transport code.
- [x] Record the first 16 native views as reviewed evidence with two narrow-expanded REWORK cases: Jump latest covers Chinese Thinking glyphs. Preserve the original PNGs from the private capture directory.
- [x] Move Jump latest outside the clipped viewport into an unfilled navigation row. Rendered light/dark 400/1200 checks cover non-overlap, paused source position, actual tail resumption, fade removal and empty-only waiting. Complete panel: 129 passed.
- [ ] Independently check navigation and the completion barrier against the complete 414-input boundary plus the absolute Markdown reference.
- [ ] Freeze the latest integrated source and pass all eleven serial gates with 22 stable before/after sets and fresh private package compilation.
- [ ] Rebuild the isolated native fixture from that source, capture and review all 16 current views, and remove owned hooks/processes.
- [ ] Rebuild the normal product, refresh current specs/evidence and reconstruct the scoped delivery. Preserve latest staged entries and distinguish historical failures from current acceptance.

Task-file recovery restored 837 files byte-for-byte from the verified snapshot after the shared task directory disappeared. The operation preserved the 845 staged entries; index stat-cache bytes changed externally. The disappearance caller is unconfirmed. New primary implementation/review logs are kept outside the worktree before being archived into the task.

## Stage 7: Scroll, generated names and dock close actions

- [x] Record the authorized additive goal as R30–R33/AC26–AC29 and replace the separate navigation-row design.
- [x] Snapshot live source, task artifacts, specs, staged entries and Git diffs outside the checkout: `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-additional-goal-mr3r2fii`.
- [x] Inspect the real owners and installed dock/list APIs; specify the change boundary in `research/scroll-close-and-names.md` before implementation.
- [x] Implement the absolute Jump latest overlay and narrow scroll invalidation while retaining anchors and grouping correctness. The scrollbar follow-up now covers actual thumb/track setters and same-row stale-restore cancellation; final independent acceptance remains below.
- [x] Implement Pi-aligned first-user-message display titles and typed name metadata, retaining dormant opening, saved reopen and explicit-name/clear precedence. The numbered-title delivery is superseded by `research/pi-aligned-session-names.md`. Independent review preserved control-only explicit names and expanded the shared SDK corpus to 14 cases.
- [x] Implement shared dock close presentation with controller-owned confirmation and placeholder removal. The common dock-label correction and final independent acceptance remain in progress.
- [x] Inspect implementation diffs and obtain independent Trellis check acceptance for this integrated addition. The scrollbar repair and common dock accessibility label pass current independent review.
- [x] Pass current focused rendered/integration suites, format/check/strict Clippy and ordinary build against 209 unchanged inputs. Run the full library suite and preserve its 664 passed/3 failed registry Markdown result under the explicit dependency-source exception; do not claim an all-green full suite.
- [ ] Inspect the current isolated native binary, including overlay/dock/naming and wheel scrolling; stop owned fixture processes.
- [ ] Update specs/evidence, preserve staged work and audit each goal requirement.

The baseline native startup was inspected with ordinary binary `cddfb2d4dfac4d3bd62d5fcb6846800f9cc92d2981db2253adb7b7be8e27aa9b`. Recovered desktop access allowed valid wheel movement and the 32 px overlay, then real Skill expansion, scrolling and Jump latest in PID15674. A later Copy guard stopped before input but used truthiness on an `absent` sentinel, so it did not establish positive lock. That guard is corrected and no unlock watcher is active. The 214-input retention checkpoint later reopened the preserved fixture as PID88738 and supplied exact Copy, real drag, actual locale and reflow evidence; see `research/retention-checkpoint-status.md`. Final R34/R35 repairs and interaction acceptance remain open. The earlier 43-file patch reconstructs exactly against its baseline; R34 through R36 need a refreshed export. Keep this parent task in progress for its separate historical gaps.

## Stage 8: Expanded Skill scrolling, live locale and metadata omission

- [x] Record R34–R36/AC30–AC32 and their superseding metadata requirement in the existing authorized task.
- [x] Research the giant expanded-row path and real Language callback, preserving the registry source and dirty-worktree boundaries.
- [x] Implement prepared/shared body text, independent retained selectable leaves and secondary metadata omission, retaining original payloads and source boundaries. The public plain painter passed independent geometry/work review, including intrinsic and fractional repairs.
- [ ] Resolve complete rich Markdown traversal performance within the installed public API boundary. One/three complete Skills still record 1,640/5,000 callbacks; plain-leaf gains do not complete R34.
- [x] Repair the actual locale menu callback, component locale propagation, typed retained errors and current-locale dialog copy. Independent R35 lane review passed after fixing toolkit-global test cleanup, strict lint and registered-dialog refresh coverage.
- [x] Add a public RootPlugin before window creation to preserve transcript selection through real language presses. Main verified seven focused checks on 215 recorded inputs: locale7, policy3, app78, architecture12, format, all-target check and strict Clippy. The public named Text child repaired the P2 menu-name finding; native case 42 verifies all three effective names/actions and named AXPress in both languages. Physical selection/focus/reopen acceptance remains open.
- [x] Verify the actual Language popup in both directions, retained entity identity, successful isolated persistence/reload and fresh startup restoration in rendered tests. Preserve native and populated paused-stream/editor-selection gaps for integrated acceptance.
- [x] Establish the actual production plain-panel Cmd+A/C failure before repair, with successful drag and composer controls. Add per-slot public focus/commands, a weak source-copy projection and public full-selection background. The same three regressions pass after repair with exact 28,777-byte Output and no Input JSON; preserve failed and passing logs.
- [x] Obtain independent command-repair review from `6bf35c87-dce0-419`: all five production tests pass and the lane is released. Integrate its two old transcript focus assertions using panel containment and composer exclusion; preserve exact source/Copy/disclosure checks. Both focused tests and final panel 112 pass.
- [ ] Inspect actual implementation changes and obtain independent Trellis check acceptance for the integrated R30–R36 scope.
- [x] Complete the 222-input ordinary checkpoint's 17 stable gates and build, preserving its 701 passed/3 protected failed/0 ignored library result. This checkpoint predates the command repair.
- [x] Run fresh stable-input focused gates, format/check/strict Clippy/full suite and ordinary build: 17 gates on 224 unchanged inputs, library 706 passed/3 protected failed/0 ignored. Preserve raw `passed: false`, the exact dependency exception, full failure names and frozen binary/source manifest. Four changed-path LSP probes are clean.
- [ ] Reuse the isolated native fixture with a real long Skill read output. Verify expanded scrolling, exact Copy, both locale directions, metadata omission, overlay/title/close lifecycle and saved reopen in the final ordinary binary.
- [x] Refresh executable specs, acceptance, manifests, reconstructable delivery and native pause records; audit all current requirements without completing the parent task's separate historical gaps. The 73-path export reconstructs every after hash with zero omissions; baseline archive is included. The new stopped fixture preserves histories/editor/source and has six prepared tabs. Positive lock `True` blocks new native launch/input/capture; no watcher is active.

The historical retained-text worker delivered the public `SelectableText` lifecycle adapter and primary-envelope omission edge. Its scoped gates report 93 panel tests and 680 library passes with the three preserved Markdown failures. Later integrated and painter checks cover duplicate lease ownership, current geometry, reflow, source/style/rem invalidation and retained locale state. Those lane results remain separate from the final stable-input gates.

Historical checker `f1c4a327-aad3-43d` confirmed that the hardcoded Markdown `code-selection` identity could share state across blocks, then stopped on DeepSeek `402 Insufficient Balance` after 99 tool calls. Its resumed process retained the failed provider. Fresh checker `29d24558-2fbc-488` completed scoped identities, duplicate/sibling/stale leases, equal-byte allocation adoption and metadata-only hidden boundaries. Its 690/3/0 library record passed the exact dependency exception while complete body traversal remained REWORK. The later public painter/checker and 222-input ordinary checkpoint are recorded in `research/viewport-text-checkpoint.md`.

Main extended the seven-section stream contract. Historical context validation covered 25 implementation/27 check entries; current Rust-method context validation covers 27/29 entries with valid references. The missing pre-edit native example was reconstructed by removing its single retained-text declaration and matching the verified SHA256; `native-fixture-baseline-recovery.json` records the method. The historical 71-path export predates menu formatting and commands. The fresh 73-path package covers all 72 product changes and the native example. Thirteen missing changed-file baseline snapshots were restored by reversing that verified historical patch, and 97 unmodified snapshots matched both 209/222 manifests before recovery. Current source/index were untouched by recovery. HEAD lacks the application foundation, so no source commit or archive is claimed.

The original staged entries matched through the tester's release. Main later observed 110 added/79 changed staged paths while HEAD stayed unchanged; the origin is unconfirmed. Both entry snapshots are preserved outside the checkout. Main has not staged, committed or restored the index. Preserve latest staging during delivery reconciliation and keep Cargo/protected Markdown bytes unchanged.

## Verification commands

```bash
cargo fmt --all -- --check
cargo check --locked --offline -j1 --all-targets
cargo test --locked --offline -j1 --lib ui::sessions::panel::tests::retained_commands:: -- --test-threads=1
cargo test --locked --offline -j1 --lib ui::app::tests::locale:: -- --test-threads=1
cargo test --locked --offline -j1 --lib ui::sessions::panel::tests::transcript:: -- --test-threads=1
cargo test --locked --offline -j1 --lib ui::sessions::controller:: -- --test-threads=1
cargo test --locked --offline -j1 --lib sessions::resource::tests -- --test-threads=1
cargo test --locked --offline -j1 --test ui_architecture -- --test-threads=1
cargo clippy --locked --offline -j1 --all-targets --all-features -- -D warnings
cargo test --locked --offline -j1 --all-targets -- --test-threads=1
```

Confirm test filters against source or Cargo's test list before execution. Save complete Cargo logs and exit status. A zero-test invocation is not acceptance. The full suite's three unchanged protected Markdown failures remain failures; retain the exact names and raw exit code. Task-manifest validation is bookkeeping, not product testing.

## Delivery limits

R4/AC2 and R21–R26/AC18–AC22 passed before the latest amendments. R27/R28/R29 require current acceptance before their increment is reported complete. The current authorized additions cover R30–R36 and require fresh source and runtime evidence. Preserve historical evidence and the historical task's separately documented gaps. Do not commit unrelated foundation work.
