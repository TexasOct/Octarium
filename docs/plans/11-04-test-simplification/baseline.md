# Test baseline (2026-11-04)

[Test simplification plan](README.md)

## How to reproduce

```sh
python3 -I scripts/test_inventory.py --top 20
cargo nextest list --workspace --locked --offline
```

The static inventory counts test attributes and test-owned files. It does not
compile code. Use `cargo nextest list` for actual targets, harness settings and
ignored cases.

## Static inventory

Generated after the first Phase 1 batch (domain projection merge).

| crate | tests | GPUI | ignored | test-only LOC | source LOC | test % | test files | test-only files | micro (<=3) | mega (>=20) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `acp` | 90 | 0 | 2 | 5506 | 5777 | 49% | 18 | 17 | 9 | 1 |
| `agent-protocol` | 19 | 0 | 0 | 763 | 2627 | 23% | 5 | 5 | 4 | 0 |
| `api` | 34 | 0 | 0 | 1362 | 2503 | 35% | 5 | 5 | 3 | 1 |
| `backend` | 1017 | 0 | 1 | 65678 | 45031 | 59% | 124 | 119 | 54 | 8 |
| `codex` | 124 | 0 | 9 | 6288 | 5505 | 53% | 27 | 27 | 13 | 0 |
| `domain` | 71 | 0 | 0 | 2249 | 7181 | 24% | 20 | 17 | 11 | 0 |
| `i18n` | 21 | 0 | 0 | 842 | 1377 | 38% | 5 | 5 | 2 | 0 |
| `logging` | 44 | 0 | 0 | 1616 | 3929 | 29% | 14 | 11 | 8 | 0 |
| `octarium-desktop` | 57 | 11 | 0 | 5146 | 4497 | 53% | 24 | 25 | 19 | 0 |
| `pi` | 263 | 0 | 0 | 10585 | 9375 | 53% | 49 | 48 | 25 | 1 |
| `terminal-agents` | 44 | 0 | 0 | 188 | 2552 | 7% | 9 | 1 | 4 | 0 |
| `test-support` | 0 | 0 | 0 | 0 | 459 | 0% | 0 | 0 | 0 | 0 |
| `ui-app` | 123 | 108 | 0 | 13545 | 10645 | 56% | 28 | 25 | 23 | 1 |
| `ui-component` | 24 | 21 | 0 | 1806 | 3148 | 36% | 9 | 10 | 6 | 0 |
| `ui-composer` | 1 | 0 | 0 | 0 | 622 | 0% | 1 | 0 | 1 | 0 |
| `ui-files` | 90 | 55 | 0 | 7382 | 9787 | 43% | 23 | 25 | 16 | 1 |
| `ui-framework` | 71 | 35 | 0 | 5425 | 3481 | 61% | 14 | 15 | 8 | 1 |
| `ui-message` | 107 | 19 | 0 | 5074 | 10862 | 32% | 23 | 21 | 10 | 0 |
| `ui-sessions` | 594 | 484 | 0 | 47094 | 14410 | 77% | 84 | 88 | 40 | 6 |
| `ui-settings` | 27 | 19 | 0 | 2586 | 2339 | 53% | 9 | 11 | 7 | 0 |
| `ui-shell` | 20 | 17 | 0 | 1133 | 1216 | 48% | 7 | 9 | 6 | 0 |
| `ui-subagents` | 120 | 90 | 0 | 6987 | 6068 | 54% | 16 | 15 | 5 | 2 |
| `ui-syntax` | 27 | 8 | 0 | 1943 | 2249 | 46% | 8 | 8 | 5 | 0 |
| `ui-terminal` | 36 | 29 | 0 | 1887 | 2496 | 43% | 12 | 11 | 9 | 0 |
| `ui-text` | 180 | 144 | 0 | 6375 | 10618 | 38% | 25 | 19 | 11 | 3 |
| `ui-theme` | 17 | 1 | 0 | 927 | 1348 | 41% | 4 | 5 | 2 | 0 |
| `ui-workspace` | 18 | 17 | 0 | 1835 | 2521 | 42% | 13 | 16 | 13 | 0 |
| **total** | **3239** | **1058** | **12** | **204222** | **172623** | **54%** | **576** | **558** | — | — |

## Largest test files

| tests | lines | file |
| ---: | ---: | --- |
| 166 | 12337 | `crates/backend/src/backend/tests.rs` |
| 70 | 5270 | `crates/ui-sessions/src/panel/tests/transcript.rs` |
| 49 | 2522 | `crates/pi/src/process/supervisor/tests.rs` |
| 47 | 5655 | `crates/ui-app/src/app/tests/selected_controls.rs` |
| 46 | 2700 | `crates/backend/src/sessions/service/tests.rs` |
| 46 | 2620 | `crates/ui-sessions/src/panel/tests/stream_projection.rs` |
| 38 | 4433 | `crates/backend/src/app/backend_host/binding/tests.rs` |
| 36 | 1040 | `crates/backend/src/files/service/tests.rs` |
| 33 | 2960 | `crates/ui-sessions/src/controller/tests/typed_client.rs` |
| 32 | 2397 | `crates/backend/src/backend/tests/inspection.rs` |
| 31 | 1780 | `crates/backend/src/backend/tests/queue_items.rs` |
| 29 | 2318 | `crates/ui-subagents/src/subagents/control/tests.rs` |
| 28 | 2197 | `crates/backend/src/backend/idle/tests.rs` |
| 27 | 1565 | `crates/ui-text/src/markdown/html_literals/tests.rs` |
| 27 | 1204 | `crates/ui-text/src/markdown/references/tests.rs` |

## Dynamic baseline status

`cargo nextest list --workspace --locked --offline` currently stops before
listing because `octarium-ui-files` does not compile its test target:

```text
crates/ui-files/src/git/changes.rs:5: error[E0583]: file not found for module `tests`
crates/ui-files/src/git/tests/controls.rs:303: error[E0609]: no field `list` on type `&GitPane`
```

This is a pre-existing in-progress Git surface change, not a result of the
test-simplification batch. It blocks a whole-workspace dynamic baseline. Scoped
baselines still work:

```text
cargo nextest run -p octarium-domain --lib --locked --offline
Summary: 71 tests run, 71 passed
```

Re-run the full listing after `ui-files` is made compile-clean; record the
actual test/target count here before Phase 2 assertions change.

## Duplication analysis

Exact-body hash over 3,239 test functions found one group of ten identical
bodies: `inventory_valid` / `event_inventory_is_valid`. Each validates a
different crate's `INVENTORY` constant through
`octarium_logging::validate_inventory`, so these are not removable duplicates.

A six-token shingle comparison over 3,010 tests with at least 40 tokens found
only two pairs at Jaccard ≥ 0.82:

- `ui-app`: `native_clear_registration_failure_keeps_exact_draft` vs
  `native_clear_deferred_owner_refusal_preserves_newer_edit` (0.86).
- `ui-syntax`: `real_editor_factory_recolors_without_parse_and_retains_selection_and_undo`
  vs `injected_production_reply_retains_editor_selection_and_undo` (0.85).

Both pairs still cover distinct scenarios. There is no safe bulk-deletion
target in the current suite. Simplification must come from table-driven
consolidation, ownership-based assertion pruning and structural regrouping.

## After Phase 1 batch 2

`crates/backend/src/backend/tests.rs` was split from 12,337 to 7,893 lines.
Five modules were extracted with 71 tests total:

- `tests/host_retirement.rs` (11)
- `tests/queue_control.rs` (19)
- `tests/exact_release.rs` (12)
- `tests/first_prompt.rs` (19)
- `tests/saved_history.rs` (10)

Direct nextest filter over those modules: **71 run, 71 passed**.

Full `octarium-backend --lib` remains unreliable in this working tree. The
terminal latency test
`terminal::tests::latency::synchronized_frame_without_end_marker_eventually_becomes_visible`
fails alone under both nextest and libtest, and a full parallel run produced
additional `SIGKILL` entries. The failure is outside the moved test-only code;
record it as a pre-existing working-tree/runtime issue rather than a split
regression.

Static totals drift slightly as files move and the working tree changes; treat
per-crate counts and `cargo nextest list` as the actual authority. `backend`
remains at 1,017 static test attributes and `domain` at 71.

## After Phase 1 batch 3 (parallel subagents)

| File | Before | After parent | Modules | Tests moved | Scoped result |
| --- | ---: | ---: | ---: | ---: | --- |
| `ui-sessions/src/panel/tests/transcript.rs` | 5,270 | 430 | 7 | 70 | 103 run / 100 pass / 3 pre-existing |
| `ui-app/src/app/tests/selected_controls.rs` | 5,655 | 1,476 | 8 | 47 | 95 run / 94 pass / 1 pre-existing |
| `backend/src/app/backend_host/binding/tests.rs` | 4,433 | 1,932 | 7 | 37 + existing 5 | 42 run / 42 pass |

Pre-existing failures reproduced against the unsplit originals:

- `ui-sessions`: diagnostics raw/unknown/long; layout informational rows; layout
  shared icon/text columns.
- `ui-app`: `subagents::production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`.

All test names and assertions were preserved. Cross-crate scoped compile check
`cargo ck --tests -p octarium-ui-sessions -p octarium-ui-app -p octarium-backend`
passes.

Remaining largest files after these batches: `pi/src/process/supervisor/tests.rs`
(49 / 2,522), `backend/src/sessions/service/tests.rs` (46 / 2,700), and
`ui-sessions/src/panel/tests/stream_projection.rs` (46 / 2,620).

## After Phase 1 batch 4 (parallel subagents)

| File | Before | After parent | Modules | Tests moved | Scoped result |
| --- | ---: | ---: | ---: | ---: | --- |
| `pi/src/process/supervisor/tests.rs` | 2,522 | 604 | 6 | 47 of 49 | 54 run / 54 pass |
| `backend/src/sessions/service/tests.rs` | 2,700 | 874 | 6 | 40 of 46 | 79 run / 79 pass |
| `ui-sessions/src/panel/tests/stream_projection.rs` | 2,620 | 85 | 6 | 46 | 46 run / 46 pass |

Notes:

- `pi`: two scenarios stay directly in the parent because the existing
  `stderr.rs` child calls them. One launch-marker fixture race was observed
  once; it passed in isolation (5/5) and on the full scoped rerun (54/54).
- `backend`: six inline `unsubmitted_exact_stop` tests and all shared
  fixtures stay in the parent; the service test tree remains 79 tests.
- `ui-sessions`: all shared helpers stay in the parent; only `super` depth and
  one image helper path changed.

Cross-crate scoped compile check
`cargo ck --tests -p octarium-pi -p octarium-backend -p octarium-ui-sessions`
passes.

Cumulative Phase 1 result: six original monoliths split, all test bodies and
assertions preserved. Remaining largest test files are now
`ui-text/src/markdown/references/tests.rs` (27), `backend/src/backend/tests.rs`
(95 after split), and the already-modular `pi`/`backend` children.

## After Phase 1 batch 5 (parallel subagents)

| File | Before | After parent | Modules | Tests moved | Scoped result |
| --- | ---: | ---: | ---: | ---: | --- |
| `backend/src/backend/tests.rs` remaining top level | 7,893 | 1,209 | 8 | 95 | 95 run / 95 pass |
| `backend/src/backend/tests/inspection.rs` | 2,397 | 161 | 5 | 32 | 32 run / 32 pass |
| `ui-subagents/src/subagents/control/tests.rs` | 2,318 | 230 | 5 | 29 | 29 run / 29 pass |

The backend parent now contains only the shared harness/helpers and module
declarations; no top-level tests remain. Twelve moved `super::` references
were adjusted to `super::super::`. A pre-existing unformatted untracked file,
`backend/src/backend/tests/projection_history/neutral_runtime/first_input.rs`,
was left untouched.

Cross-crate scoped compile check
`cargo ck --tests -p octarium-backend -p octarium-ui-subagents` passes.

Cumulative result: all original large monoliths identified in Phase 1 are now
split into behavior modules. Remaining work is micro-file consolidation,
architecture-guard consolidation, and the Phase 2 table-driven/ownership pass.

## Phase 2 audit and pilot

Static duplication checks found no safe bulk-deletion target:

- one exact-body group of ten `inventory_valid` tests, each validating a
  different per-crate inventory;
- two near-duplicate pairs at Jaccard ≥ 0.82 across 3,010 tests;
- nine cross-crate name-similar pairs, all layer-specific.

First table-driven pilot: `ui-text` nested-reference boundary tests now share
`nested_link_boundary` / `mixed_nested_link_boundary`. Four test names and all
assertions are preserved. Diff: 59 insertions, 76 deletions. Validation:
`cargo ck -p octarium-ui-text --tests` and
`cargo nextest run -p octarium-ui-text --lib --locked --offline 'reference_label_ast_boundaries'`
→ **8 run, 8 passed**.

See [phase2-audit.md](phase2-audit.md).

## Phase 3 start

GPUI classification: about 1,050 harness tests; 340 call no direct
render/input/layout API, but none avoid `cx`, and most still depend on GPUI
entities/windows/SVG rasters. No mechanical bulk conversion is available.

Safe wrapper merge pilot: four parameterized one-line wrapper groups became
case loops, 12 test functions → 4:

- `ui-app/.../navigator_removal.rs` 4 → 1
- `ui-app/.../native_close.rs` 2 → 1
- `ui-sessions/.../controller/tests/idle.rs` 4 → 1
- `ui-component/pane_tabs/tests.rs` 2 → 1

Validation: scoped compile for `octarium-ui-app`, `octarium-ui-sessions`,
`octarium-component` passed; merged tests passed (3 + 1 + 1). See
[phase3.md](phase3.md).

### Phase 3 second wrapper batch

Seven more wrapper groups (14 tests) merged into case loops (7 tests):
transcript layout/scroll, subagent monitoring/refresh, anchors, mixed nested
link, and moderate table graphemes. Combined Phase 3 wrapper result:
**26 test functions → 11 case-loop tests (−15)**. Scoped compile passed for
`octarium-ui-sessions`, `octarium-ui-subagents`, `octarium-ui-text`; merged tests
passed 2 + 2 + 3. No one-line parameterized wrapper groups remain.

## Baseline restored and Phase 3 fixture pilot

The `ui-files` Git test compile errors were resolved by the working tree's
in-progress Git changes. `cargo ck -p octarium-ui-files --tests` now passes.

A raw `cargo nextest list --workspace` still stops on the four custom
`harness = false` targets (theme width targets, component input, terminal cell
paint), because those binaries print their own results instead of a nextest
list. A usable list is:

```sh
cargo nextest list --workspace \
  --exclude octarium-component --exclude octarium-ui-theme --exclude octarium-ui-terminal
cargo nextest list -p octarium-component --lib
cargo nextest list -p octarium-ui-theme --lib
cargo nextest list -p octarium-ui-terminal --lib
```

Result: **3,148 + 23 + 17 + 36 = 3,224 nextest-listable tests**, plus the four
custom harness targets, Node tests and Python packaging tests.

Phase 3 fixture-level pilot: `ui-theme/src/fonts.rs` now has a pure
`resolve_family(preferences, system_ui, system_mono, target)` used by `family`.
A plain `#[test]` covers area overrides and system-default fallback without a
GPUI app; the existing GPUI test still covers `apply`/`reapply` and theme-mode
integration. Validation: `cargo ck -p octarium-ui-theme --tests` and
`nextest fonts::tests` → **2 run, 2 passed**.

### Phase 3 navigator fixture conversion

`empty_workspace_projects_no_placeholder_rows` became a plain `#[test]` using
`FilesTreeModel` directly; its UI-only render assertion was dropped because
other navigator rendering tests cover the frame. All 26 `navigator::tests`
pass. `ui-message/tool_timers` was rejected for quick conversion: its state
owns a scroller entity and `TranscriptSync` takes `gpui_kit::App`.

### Phase 3 navigator reopening conversions

Two request-only tests (`reopening_cached_parent_*`, `reopening_parent_*`) now
drive `FilesTreeModel` directly and assert request paths/generations without a
window. Together with the empty-workspace conversion, 3 navigator GPUI tests
have become plain tests. `navigator::tests` still passes 26/26.

### Phase 3 navigator expansion/teardown conversions

Expansion sentinel and collapse/teardown late-outcome tests now drive
`FilesTreeModel` directly. `navigator::tests` passes 26/26. Total navigator
GPUI-to-plain conversions: 5.
