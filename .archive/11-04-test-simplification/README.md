# Test simplification plan

> Archived at the user’s request on 2026-11-06; removed from the active queue.
> Progress and test counts below are historical checkpoints, not fresh validation.
> Open phases remain open. See [archive note](archive-note.md).

[Plans index](../../docs/plans/README.md) · [Current status](../../docs/plans/current-status.md)

Scope: reduce the maintenance and runtime cost of the Rust test suite without
weakening behavior contracts. This plan is structural first; semantic removal
requires a per-contract ownership matrix and a replacement reference.

## Progress

| Phase | State | Evidence |
| --- | --- | --- |
| 0. Baseline and inventory | Done for static counts; dynamic list blocked | [`scripts/test_inventory.py`](../../scripts/test_inventory.py), [baseline](baseline.md) |
| 1. Mechanical consolidation | Batches 1–2 done | `domain` projection 9 → 4 files; `backend` monolithic tests split into 5 modules |
| 2. Cross-layer dedupe | Analysis started | [history matrix](history-matrix.md) |
| 3. GPUI reduction | Wrapper + fixture pilots done | 26 wrappers → 11 case loops; `ui-theme/fonts` pure resolver; 5 navigator tests converted to plain model tests; see [phase3.md](phase3.md) |
| 4. Governance | Not started | Proposed in this document |

Phase 0 also started a full `cargo nextest list --workspace`. It currently
stops at pre-existing `ui-files` test compile errors (`git/changes.rs` missing
`tests`, `GitPane::list` removed), so a whole-workspace dynamic baseline is
still pending. The static inventory remains authoritative for file
distribution; nextest remains authoritative for actual test targets and
ignored cases.

## Phase 1 batches

1. **Done — `domain` projection test fragmentation.** Merged
   `extension_resolution.rs` into `hooks.rs`, `sharing.rs` into `normalized.rs`,
   `order.rs` and `usage.rs` into `history.rs`, and `tool_timing.rs` into
   `tool_facts.rs`. Nine behavior files became four; no test body or assertion
   changed. Validation: `cargo nextest run -p octarium-domain --lib` → 71 passed.
2. **Done — `backend/src/backend/tests.rs` split.** The file went from
   12,337 to 7,893 lines (−36%). Five behavior modules were extracted under
   `tests/`:

   | Module | Tests | Contract |
   | --- | ---: | --- |
   | `host_retirement.rs` | 11 | retained host retirement and fencing |
   | `queue_control.rs` | 19 | queue clear/stop receipts and generations |
   | `exact_release.rs` | 12 | exact workspace release and close |
   | `first_prompt.rs` | 19 | first prompt delivery and ownership |
   | `saved_history.rs` | 10 | saved/pathless history and catalog reconciliation |

   Shared helpers (`exact_preparation`, `admit_test_prompt`, `prompt_outcome`,
   `queue_receipt`, `queue_text`, `Harness`) stayed in the parent because other
   child modules also use them. No test body or assertion changed. Direct
   nextest filter over the five modules: **71 run, 71 passed**.

   Full `octarium-backend --lib` remains unreliable in this working tree,
   independent of the split: `terminal::tests::latency::synchronized_frame_without_end_marker_eventually_becomes_visible`
   fails alone under both nextest and libtest, and a full parallel run also
   produced `SIGKILL` entries. Neither is caused by moving test-only code.

3. **Done — `ui-sessions/src/panel/tests/transcript.rs` split.** Parent went
   from 5,270 to 430 lines. Seven behavior modules now hold all 70 tests:

   | Module | Tests |
   | --- | ---: |
   | `layout.rs` | 20 |
   | `markdown.rs` | 6 |
   | `tool_rows.rs` | 10 |
   | `markers.rs` | 5 |
   | `stream.rs` | 15 |
   | `scroll.rs` | 9 |
   | `diagnostics.rs` | 5 |

   Shared helpers stayed in the parent; moved bodies adjusted `super` depth and
   one `include_str!` fixture path. Scoped `transcript` run: **103 run, 100
   passed, 3 pre-existing failures** (diagnostics raw/unknown/long; layout
   informational rows; layout shared icon/text columns). All three reproduce
   against the unsplit original.
4. **Done — `ui-app/src/app/tests/selected_controls.rs` split.** Parent went
   from 5,655 to 1,476 lines. Eight behavior modules hold all 47 tests:
   `material_lifecycle` (3), `session_lifecycle` (9), `terminal_close` (4),
   `native_close` (3), `subagents` (8), `workspace_subagents` (9),
   `navigator_removal` (4), `logging_shutdown` (7). Existing child modules were
   preserved. Scoped `selected_controls` run: **95 run, 94 passed, 1
   pre-existing failure** (`subagents::production_agent_keys_...`), reproduced
   against the unsplit original.
5. **Done — `backend/src/app/backend_host/binding/tests.rs` split.** Parent
   went from 4,433 to 1,932 lines. Seven behavior modules hold 37 moved tests:
   `candidate_admission` (6), `validation_lifecycle` (6), `host_switching` (3),
   `commit_admission` (5), `release_retirement` (8), `recovery` (5),
   `controlled_runtime` (4). Existing `runtime_dependencies` (4) and inline
   `configured_root_policy` (1) stayed in place. Scoped binding run: **42 run,
   42 passed**.
6. **Done — `pi/src/process/supervisor/tests.rs` split.** Parent went from
   2,522 to 604 lines. Six behavior modules hold 47 of 49 tests:
   `event_wake` (7), `command_routing` (9), `process_lifecycle` (10),
   `event_delivery` (8), `stream_reassembly` (9), `runtime_launch` (4).
   Two scenarios stay in the parent because the existing `stderr.rs` child
   calls them. Shared helpers stayed in the parent. Scoped supervisor run:
   **54 run, 54 passed** (includes existing children); one fixture race was
   observed once and passed on isolated and full reruns.
7. **Done — `backend/src/sessions/service/tests.rs` split.** Parent went from
   2,700 to 874 lines. Six behavior modules hold 40 moved tests:
   `extension_transport` (5), `queue_control_transport` (2), `exact_stop` (3),
   `start_reservation` (11), `generation_lifecycle` (14), `logging` (5).
   Six inline `unsubmitted_exact_stop` tests and all shared helpers stayed in
   the parent; existing child modules were untouched. Service test tree:
   **79 run, 79 passed**.
8. **Done — `ui-sessions/src/panel/tests/stream_projection.rs` split.** Parent
   went from 2,620 to 85 lines. Six behavior modules hold all 46 tests:
   `history_reconciliation` (9), `pairing_identity` (4), `pairing_boundaries`
   (6), `stream_handoff` (7), `mixed_messages` (8),
   `execution_and_payloads` (12). Scoped run: **46 run, 46 passed**.
9. **Done — remaining `backend/src/backend/tests.rs` top-level tests.** Parent
   went from 7,893 to 1,209 lines and now holds only the shared harness/helpers
   plus module declarations; all 95 remaining tests moved into eight modules:
   `snapshot_projection` (13), `image_queue` (6), `workspace_prepare` (7),
   `opening_lifecycle` (10), `catalog_history` (12), `backend_operations` (24),
   `extension_operations` (9), `editor_observation` (14). Shared fixtures used
   by multiple groups or existing children stayed in the parent. Scoped run:
   **95 run, 95 passed**.
10. **Done — `backend/src/backend/tests/inspection.rs` split.** Parent went
    from 2,397 to 161 lines. Five modules hold all 32 tests: `refresh` (8),
    `typed_inspection` (6), `typed_observation` (4), `steering` (4),
    `command_discovery` (10). Six shared seed/inspection helpers stayed in the
    parent. Scoped run: **32 run, 32 passed**.
11. **Done — `ui-subagents/src/subagents/control/tests.rs` split.** Parent went
    from 2,318 to 230 lines. Five modules hold all 29 tests: `refresh` (11),
    `monitoring` (7), `exact_send` (6), `surface` (2), `bounded` (3). Shared
    fixtures stayed in the parent. Scoped run: **29 run, 29 passed**.
12. **Next — merge remaining micro files per owner.** Target files with ≤3
    tests that cover the same contract. Do not merge unrelated behaviors merely
    to reduce file count.
13. **Next — architecture guards.** Consolidate the hand-written source
    scanner in `crates/ui-framework/tests/ui_architecture.rs` with the smaller
    guards in `crates/pi/tests/architecture.rs`,
    `crates/agent-protocol/tests/architecture.rs` and
    `crates/pi/tests/node/source-layout.test.mjs`. Keep the rules; share the
    scanner.

## Phase 2 progress

Phase 2 started with a duplication audit; details are in
[phase2-audit.md](phase2-audit.md).

- There is **no safe bulk-deletion target**: the only exact duplicate group is
  ten `inventory_valid` tests validating different per-crate inventories; only
  two body pairs reach Jaccard 0.82; cross-crate name matches are layer-specific.
- First pilot: the two `ui-text` nested-reference pairs now share scenario
  helpers (`nested_link_boundary` and `mixed_nested_link_boundary`). All four
  test names and assertions are preserved; 59 insertions / 76 deletions;
  **8 run, 8 passed**.
- Next: manual ownership reads for `history`/projection, `tool_timing` and
  `queue_control`, keeping one owner-level proof per invariant.
- `tool_timing` audit: each layer (domain, backend resource, ui-message,
  ui-sessions, pi) asserts a different transformation; no redundant assertion
  tree.
- Helper consolidation: `ui-sessions` panel tests now share one parent `draw`
  for the two genuinely identical copies (`reading_layout`, `work_time`);
  aliased `paint_revealed` helpers stayed local. **56 affected tests passed.**

## Phase 2 ownership rules

The preliminary [history matrix](history-matrix.md) assigns one semantic owner
per invariant. The same rule applies to other contracts:

- **Pure value/projection** invariants live at the headless owner
  (`domain`, `api`, `agent-protocol`).
- **Wire decoding** belongs to the adapter (`pi`, `codex`, `acp`).
- **Custody, retention, lifecycle and physical cleanup** belong to `backend`.
- **Presentation rows, layout and interaction** belong to the UI feature crate.
- **Cross-feature orchestration and close decisions** belong to `ui-app`.
- **OS/native adaptation** belongs to `octarium-desktop`.

Downstream tests should assert the transformation they own, not re-assert an
upstream invariant with a local fixture.

## Phase 2 first candidates

These families are large, share a scenario shape, and are good table-driven
candidates. They preserve every case while removing boilerplate:

| Family | Count | Owner |
| --- | ---: | --- |
| `first_prompt_*` | 19 | backend |
| `queue_control_*` | 19 | backend |
| `entry_appended_*` | 15 | pi / backend / ui-sessions |
| `host_retirement_*` | 11 | backend |
| `editor_observation_*` | 10 | backend / ui-files |
| `tool_timing_*` | 10 | domain / backend / ui-message |
| `tool_outputs_*` | 10 | ui-message |
| `reference_label_ast_boundaries_*` | 8 | ui-text |

Start with one pure (non-GPUI) family, verify exact test-name parity under
nextest, then apply the pattern to the next.

## Phase 3 progress

Static classification puts the suite at about **1,050 GPUI-harness tests**;
**340** call no render/input/layout API directly, but zero tests avoid `cx`
entirely. Most low-render candidates still need GPUI entities, windows or SVG
rasters, so they require fixture-level redesign rather than a mechanical
`#[test]` conversion.

Safe pilot completed: four groups of one-line parameterized wrappers were
merged into case loops, reducing **12 test functions to 4**. A second batch
merged the remaining six groups, reducing a further **14 to 7**. In total,
**26 parameterized GPUI test functions became 11 case-loop tests** (−15),
preserving every scenario and case label.

| Batch | Files | Before | After |
| --- | --- | ---: | ---: |
| 1 | navigator removal, native close, async parent, pane tabs | 12 | 4 |
| 2 | transcript layout/scroll, subagent monitoring/refresh, anchors, mixed nested link, table graphemes | 14 | 7 |

Validation: scoped compile passed; every merged case-loop test passed in its
crate. Details and the remaining fixture-level work are in
[phase3.md](phase3.md).

## Important finding

The suite has almost no literal duplication:

- Exactly one group of identical test bodies: ten `inventory_valid` tests.
  They validate **different** per-crate `INVENTORY` constants, so they are not
  removable duplicates.
- Token-shingle similarity ≥ 0.82 found only two pairs in 3,010 tests
  (one `ui-app`, one `ui-syntax`); both still cover distinct scenarios.

Therefore Phase 2 must not be a bulk deletion pass. Its levers are table-driven
consolidation, ownership-based assertion pruning, file restructuring, and GPUI
harness reduction.

## Validation

After each batch:

```sh
cargo ck -p <crate> --tests --locked --offline
cargo nextest run -p <crate> --lib --locked --offline
python3 -I scripts/test_inventory.py --top 20
```

Before hand-off, run the workspace checks from the root README. This plan does
not claim whole-workspace validation until those commands actually run.
