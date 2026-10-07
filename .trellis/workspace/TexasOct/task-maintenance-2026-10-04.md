# Task maintenance, 2026-10-04

This pass reviews existing tasks to reduce stale context. No task was created or started. Git commits, staging changes and product-code changes are excluded. Product tests were not rerun; test counts below belong to the preserved historical evidence.

The first batch archived three of the original 23 active tasks under `.trellis/tasks/archive/2026-10/`, leaving 20 reviewed tasks open. The user approved archive execution and matching session-state cleanup; three matching state files were cleared. Another session created `10-04-markdown-rendering-goal` during verification, bringing the active count to 21. The child-task follow-up below archives one more completed task, leaving 20 active tasks. The new Markdown task and its session state remain outside this review. No session process was stopped.

## Archived tasks

| Task | Completion evidence | Archive record |
| --- | --- | --- |
| `09-26-project-workspace-rename-delete` | `research/check-evidence.md`: AC1 through AC4, seven focused tests, actual menus and visible confirmation controls, cancellation, persistence and data preservation. Full-suite/native checks were not run and are outside this PRD's completion gate. | [Archive note](../../tasks/archive/2026-10/09-26-project-workspace-rename-delete/archive-note.md) |
| `10-04-fix-pi-sdk-discovery` | `verification.md`: all six criteria, 30 Node and 625 Rust tests, final checks/build, four actual Pi 1.0.2 discovery routes. Reviewed source hashes matched. | [Archive note](../../tasks/archive/2026-10/10-04-fix-pi-sdk-discovery/archive-note.md) |
| `10-04-ui-dock-boundary` | `check-report.md`: all six criteria, independent PASS, wire compatibility, seven compatibility tests, 611 library and 12 architecture tests with stable final inputs. | [Archive note](../../tasks/archive/2026-10/10-04-ui-dock-boundary/archive-note.md) |
| `09-21-handle-pi-information-stream-events` | `research/completion-review.md`: three previously unverified regressions explicitly pass, twelve relevant source/test hashes match the passing gate, and the accepted shelf decision preserves the activity-state contract. | [Archive note](../../tasks/archive/2026-10/09-21-handle-pi-information-stream-events/archive-note.md) |

Each archived task has an `archive-note.md` and `meta.contextMaintenance` recording completed acceptance, the archive date and approved session cleanup. The CLI set `status` to `completed` and `completedAt` to `2026-10-04`. The `commit`, `pr_url`, branch and identity fields are unchanged.

## Retained acceptance

| Task | Established progress and evidence | Remaining acceptance |
| --- | --- | --- |
| `00-bootstrap-guidelines` | Feature contracts are populated under `.trellis/spec/backend/`. | General directory, database, error and logging guides still have placeholders; quality guidance is incomplete. Keep both bootstrap boxes open. |
| `09-20-gpui-kit-pi-agent-gui-prototype` | Planning artifacts and approval exist; `implement.md` records the prototype and 30 tests. Eight planning boxes are now checked. | Cross-child integration and feature acceptance remain open. Planning completion does not complete this parent. |
| `09-21-implement-material-3-theme` | Presets, persistence, system observation and accepted main-window views are recorded in `implement.md`. | Narrow layout, expanded controls, preset interactions and live system-appearance acceptance. |
| `09-21-implement-project-i18n` | R7 key coverage has 15 passing tests and independent PASS in `research/message-key-verification.md`; shared localization implementation exists. | Refreshed compiled-source inventory, exhaustive mapping, live-switch state preservation and both-locale layout checks. Architecture/i18n integration remains owned by `09-25-architecture-i18n-plan`. |
| `09-21-transparent-draggable-titlebar` | Implementation is recorded in `implement.md`. | Windows controls/hit-testing and the full native macOS drag/control/banner/theme matrix. |
| `09-21-implement-session-model-switch` | Typed controls and controller regressions exist; successor opening work supplies further integration evidence. | Search/select/dismiss, focus, narrow/short panes and both-locale native acceptance. This task retains attached-runtime settings ownership. |
| `09-21-workspace-multi-pane-interaction` | Child implementations are integrated in part. | Cross-child behavior, native stress, production performance and long-history acceptance. Keep the parent open. |
| `09-21-files-tree-text-editor` | B2e checks and 193 tests are recorded in `implement.md`. | Later B2f/B2g verification, native edit/save/close and Windows/non-Unix compilation. |
| `09-21-session-tabs-runtime-lifecycle` | Lifecycle implementation and 401 tests are recorded in `research/performance-evidence.md`; the fixture shows no inactive panel rerender. | Real AppView/tab-switch latency and production 4 ms drain-budget evidence. The fixture's injected 10-second budget does not satisfy these criteria. |
| `09-21-recursive-pane-drag-layout` | Recursive restoration, resource reuse, focus and empty-center detection exist. | Retry/Remove, full tab/split/final-tab interaction, upward history batches, native stress and overall performance. |
| `09-25-workspace-project-registry` | Registry v3 and independent snapshots exist; `research/foundation-consolidation.md` preserves inherited acceptance. | Close inherited persistence/recovery requirements, project-description editing and active-workspace removal. Project cascade behavior is now evidenced by the rename/delete task. |
| `09-25-workspace-navigator` | Core integration and 439 library tests are recorded in `implement.md`. | Active-workspace removal, placeholder Retry/Remove, project edit/restart and native coverage. Rename/project-delete delivery can cite the completed rename/delete task. |
| `09-25-architecture-i18n-plan` | Target tree, responsibility mapping, staged plan and historical-task relationships exist. Four artifact-only boxes are now checked. | Integrated dependency boundaries, refreshed localization inventory, pane `+`, close/reopen preservation, rename-failure behavior and native integration. Dock-boundary delivery can cite its completed task. |
| `09-26-workspace-switch-drafts` | Six of eight criteria now cite seven named passing tests and matching current source fingerprints in `research/completion-review.md`. | AC5: failed-save capture/restore and deleted-source restore. AC7: direct restored-draft failure/conflict/recreate-cancel retention assertions. Keep both unchecked. |
| `09-26-polish-file-editor-layout` | Tree inset, rounded surfaces and editor styling exist. | Whole-layout visual consistency and wide/narrow acceptance; the surface child excludes some parent scope. |
| `09-26-polish-file-editor-surface` | Toolbar/frame/focus changes and 36 editor tests are recorded. The local rounded/tonal implementation box is now checked. | Final full gates and native light/dark, width, focus and gutter acceptance. Historical failures remain recorded. |
| `09-26-workspace-empty-native-drag` | `research/focused-check-review.md` records scoped layout/header checks. | Actual native macOS window movement and complete final test/Clippy acceptance. Render bounds do not establish window movement. |
| `09-27-polish-m3-session-stream` | R26 acceptance and R27/R28's eleven automated gates are recorded. Its current Stage 5 checklist already reflects those gates. | R27/R28 native/delivery acceptance, new R29 empty-Thinking implementation and verification, plus separately retained historical gaps. Another session changed its task files during this pass; those changes are preserved and this task is not edited here. |
| `10-04-session-open-behavior` | Nine of ten criteria are checked; `research/final-verification.md` records final automated and actual-Pi acceptance. | Explicit native new/saved-tab opening and controls acceptance. The documented black-capture limitation remains unresolved. |

## Context repairs and safeguards

Thirteen stale `file` values were repaired in the previously archived i18n design and UI hierarchy check manifests. Six more self-references were updated after this archive batch. Every original reason field was preserved. Each new target exists at its unique archived location. Final archive verification checked 331 valid context-manifest file rows, including seven added by the concurrent Markdown task.

After the first archive batch, all 26 original task identities remained present; the concurrent new task brought the total to 27, with 21 active and six archived. Parent/child metadata was preserved. The three approved session-state files were cleared; the other 20 original state files remained unchanged, with one new state for the Markdown task. Fresh session-stream R29 task and source changes remain outside this maintenance scope. Its `research/r29-baseline.json` identifies the three concurrently edited source paths: `presentation.rs`, `presentation/tests.rs` and `tests/transcript.rs` under `src/ui/sessions/panel/`. Those changes are retained and reported separately from this pass's documentation edits.

All three CLI archive commands used `--no-commit --skip-branch-validation` and returned exit 0. No lifecycle hooks were enabled. Local Git inspection found no remote and the three tasks have no commit/PR metadata. Their check records document uncommitted working-tree delivery, supporting the branch flag for their equal branch/base metadata. HEAD and index bytes were checked after each archive and remained unchanged.

The original safety snapshot is `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-task-cleanup-rgdh9rap`. A fresh pre-archive snapshot is saved beneath it at `archive-execution-baseline/`, including the reviewed task artifacts, all session states, HEAD, index bytes/listing and current worktree hashes. HEAD is `c9f7df946d715fc58b3a866e2883c333b8a6e068`; verification compares the live index directly with its saved bytes.

Final archive verification passed. It checked all 28 original files in the three archived tasks, exact metadata changes, preserved evidence prose, path-only manifest edits, task relationships, report links and session-state changes. All 20 original retained states are byte-for-byte unchanged; the concurrent task's new state is valid. HEAD, index bytes and index entries match the fresh pre-archive snapshot. The verifier and detailed result are saved as `archive-execution-baseline/verify_archive.py` and `archive-execution-baseline/verification.json` beneath the external snapshot.

## Completed-child follow-up

The user then requested continued cleanup of completed children. The event child now has direct linkage from its final reducer regressions to passing R27/R28 logs and unchanged child-owned source/test inputs. Its obsolete shelf presentation is aligned with the user's accepted Session Stream R12/AC10 decision; activity state and tracking remain intact. The original optional native shelf step remains unchecked as historical evidence. Later stream visual acceptance and prototype integration stay open.

The child was archived with `--no-commit --skip-branch-validation`; its one matching old session-state file was cleared. Its `parent` is unchanged, and the prototype parent's historical `children` list is unchanged. Prototype progress is now 2/6 completed children. There are 20 active tasks and seven archived tasks.

Six manifest references and three source-document citations were repaired for archived targets. The citation line suffixes and every existing manifest reason were preserved. The new completion reviews are registered in both tasks' implementation/check manifests.

The draft child remains active. Its six verified criteria are updated, and AC5/AC7 have specific remaining evidence recorded in both manifests. The other eleven active children have no new completion record since the earlier review; their recorded native, performance or integration gaps remain open. No product implementation or tests were added to close those gaps during cleanup.

The fresh native snapshot for this follow-up is `child-archive-baseline/` beneath the original external snapshot. It contains task/session originals, worktree hashes and untouched Git index bytes/listing. `prepared-event/` preserves the accepted child artifacts immediately before the move, and `archive-operation.json` records the exact archived child and cleared pointer.

Final child-cleanup verification passed: all nine prepared archive files survive, 335 context references resolve, the prototype parent's metadata is byte-for-byte unchanged with 2/6 completed children, one approved state was cleared and the other 20 states are unchanged. Draft acceptance remains exactly 6/8, with AC5/AC7 open. HEAD, index bytes and index entries match the fresh child snapshot. Detailed evidence is saved as `child-archive-baseline/verification.json`.
