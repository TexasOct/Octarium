# Phase 3: GPUI test reduction

[Test simplification plan](README.md)

## Goal

Reduce virtual-window test cost without losing rendering, input or layout
coverage. Two levers:

1. Convert tests that do not exercise GPUI to plain `#[test]`.
2. Table-drive parameterized GPUI wrappers so one harness setup covers several
   cases.

## Classification

Static pass over every `#[gpui_kit::test]` body:

- Current GPUI-harness tests: about **1,050** (static inventory; exact count
  drifts with the working tree).
- **340** call no render/input/layout API directly (`draw`, `render_frame`,
  `simulate_*`, `click`, `drag`, `paint`, `bounds`, `layout`, focus/window).
- Zero tests have no `cx` use at all.

The 340 low-render candidates mostly still create GPUI entities, windows,
subscriptions or SVG rasters. They are not mechanical `#[test]` conversions:
each needs its fixture rebuilt around the underlying controller/model. That is
a per-module project, not a bulk edit.

## Safe pilot: wrapper case loops

Several tests are one-line wrappers around an already parameterized helper.
Those merge cleanly into a case loop, preserving every scenario:

| File | Before | After |
| --- | ---: | ---: |
| `ui-app/.../navigator_removal.rs` | 4 | 1 |
| `ui-app/.../native_close.rs` | 2 | 1 |
| `ui-sessions/controller/tests/idle.rs` (`assert_async_retains_parent`) | 4 | 1 |
| `ui-component/pane_tabs/tests.rs` (`assert_tab_activation`) | 2 | 1 |
| **Total** | **12** | **4** |

Each merged test prints its case label before invoking the shared helper, so a
failure still identifies the scenario in nextest output. All cases are:

- navigator: workspace remove, project remove, pre-effect refusal, uncertain
  removal
- native close: idle withdraw, active confirm
- async parent: running/queued before settlement, running/queued after
- tabs: named tabs, dock tabs

Validation:

```text
cargo ck --tests -p octarium-ui-app -p octarium-ui-sessions -p octarium-component
rustfmt --edition 2024 --check <changed files>
nextest: navigator_removal + native_close          3 run / 3 passed
nextest: async_retains_parent_cases                1 run / 1 passed
nextest: tabs_announce_selection                   1 run / 1 passed
```

## Remaining wrapper candidates

The same pattern exists in:

- `ui-sessions/panel/tests/transcript/layout.rs` (2→1)
- `ui-sessions/panel/tests/transcript/scroll.rs` (2→1)
- `ui-subagents/control/tests/monitoring.rs` (2→1)
- `ui-subagents/control/tests/refresh.rs` (2→1)
- `ui-text/markdown/anchors/tests/rendered.rs` (2→1)
- `ui-text/markdown/html_literals/tests.rs` nested pair (2→1)

These are small. The larger Phase 3 gain requires fixture-level conversion of
low-render tests, starting with modules that already own a pure model:

1. `ui-theme/fonts` — theme global setup, needs a non-GPUI palette fixture.
2. `ui-message/tool_timers` — `TranscriptState` still needs `cx.new` for the
   scroller entity; extract a pure timer-sync core first.
3. `ui-files/navigator` state tests — replace entity callbacks with a pure
   dispatcher fixture.

Do not remove a rendering test merely because it is short; keep at least one
representative paint/layout test per surface.

## Fixture-level pilot: ui-theme fonts

`fonts.rs` now separates the pure resolver from GPUI globals:

```rust
resolve_family(preferences, system_ui, system_mono, target) -> SharedString
```

`family(target, cx)` reads the global preferences and calls it. A plain
`#[test]` covers area overrides and fallback to captured system defaults; the
existing GPUI test still covers `apply`, `reapply`, theme-mode changes and the
captured-default restore. Validation: **2 run, 2 passed**.

This is the template for the remaining fixture work: move pure resolution into
a function, test it without `TestAppContext`, and keep one GPUI test for the
global/theme mutation that genuinely needs an app.

## Second wrapper batch

All six remaining wrapper groups merged into case loops:

| File | Before | After |
| --- | ---: | ---: |
| `ui-sessions/.../transcript/layout.rs` (`selection_recovers_whitespace`) | 2 | 1 |
| `ui-sessions/.../transcript/scroll.rs` (`scrollbar_restore_race`) | 2 | 1 |
| `ui-subagents/.../monitoring.rs` (`assert_multiblock_copy_handoff`) | 2 | 1 |
| `ui-subagents/.../refresh.rs` (`successful_refresh_order`) | 2 | 1 |
| `ui-text/.../anchors/tests/rendered.rs` (`check_anchor`) | 2 | 1 |
| `ui-text/.../html_literals/tests.rs` (mixed nested link) | 2 | 1 |
| `ui-text/.../tests/table_graphemes.rs` (`verify_source`) | 2 | 1 |
| **Batch total** | **14** | **7** |

Combined with the first pilot, Phase 3 has merged **26 parameterized GPUI test
functions into 11 case-loop tests** (−15 harness tests). Every case keeps its
label and the original helper assertions.

Validation:

```text
cargo ck --tests -p octarium-ui-sessions -p octarium-ui-subagents -p octarium-ui-text
rustfmt --edition 2024 --check <changed files>
nextest selection/scrollbar                    2 run / 2 passed
nextest monitoring/refresh                     2 run / 2 passed
nextest anchors/table/html nested link         3 run / 3 passed
```

No one-line parameterized wrapper groups remain in the scanned tree. The next
Phase 3 gain requires fixture-level conversion, not more wrapper merging.

## Fixture-level conversion: navigator empty projection

`empty_workspace_projects_no_placeholder_rows` did not need a window for its
core assertion. It is now a plain `#[test]`:

```rust
let mut model = FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
let request = model.begin_root_load().unwrap();
model.apply_loaded(&request, Vec::new()).unwrap();
assert!(model.projection().unwrap().children.is_empty());
```

The UI-only rendering check (`window.try_find(0usize).is_none()`) was dropped;
other navigator rendering tests cover the tree frame. All 26 `navigator::tests`
pass after the conversion.

`ui-message/tool_timers` was evaluated and rejected for quick conversion:
`TranscriptState` owns `Entity<TranscriptScrollerState>` and `TranscriptSync`
takes `gpui_kit::App`; extracting a pure timer core would be a production
refactor, not a test-only move.

### Navigator reopening conversions

Two request-only navigator tests no longer need a GPUI window:

- `reopening_cached_parent_dispatches_new_descendant_generation`
- `reopening_parent_dispatches_all_expanded_children`

They now drive `FilesTreeModel::{begin_root_load, apply_loaded, expand,
collapse}` directly and assert the returned `TreeLoadRequest` paths and
generations. The UI tests already covered request dispatch; these pure versions
keep the same invariants without `TestAppContext`. All 26 `navigator::tests`
still pass.

Converted navigator tests so far: empty workspace projection plus these two
reopening scenarios (3 GPUI tests removed).

### Navigator expansion and teardown conversions

Two more request/model tests no longer need a window:

- expansion sentinel projection and the first expansion request;
- collapse/re-expand generation replacement, stale-outcome rejection and
  teardown late-outcome rejection.

They drive `FilesTreeModel::{apply_loaded, expand, collapse, teardown}` directly.
`navigator::tests` remains **26/26**. Converted navigator GPUI tests now total
**5** (empty workspace, two reopening scenarios, expansion, collapse/teardown).
