# Deferred pairing: bounded frame scheduling

Status: **implemented and scoped Rust gates passed in the isolated worktree;
main-folder integration is requested and recorded separately after validation.**

This is the third UI batch of [the memory plan](plan.md). It follows
[timer/batch remeasure](transcript-hotpaths.md) and
[partial-output observation](tool-output-observation.md). Backend snapshot sharing,
diff events, queue overflow policy and whole-projection caching remain unimplemented.

## Problem and ownership

`Presentation.pending` means valid call/result candidates are waiting for safe
geometry. A visible call/result can remain pending indefinitely without new
information. Using that flag as perpetual next-frame permission caused repeated
sync/composition; child callbacks also notified unconditionally after each check.

The new main-host regression first failed: after stable warm-up, advancing12
frames increased reservations9→21. Its call/result stayed visible and unpaired.
This is reproduced scheduling work, not the earlier unverified40% CPU estimate.
See local `main-red.log`.

The fix does **not** clear `pending` or `pending_pairs` and does not relax may_form.
It separates retained pairing intent from whether another check can make progress.

## Shared state and wake rules

`ui-message::TranscriptState` now retains:

- a checked pairing-layout key: navigation epoch, viewport bounds, logical offset,
  following mode, activity-group revision, mount and explicit layout invalidation;
- whether a post-layout check is still pending;
- rem/display-scale/reading-font inputs, so same-width typography changes retire
  old probe geometry and advance mount identity rather than unioning old sections;
- the existing in-flight frame flag; a shared `begin_frame` reserves one host callback.

Before layout, a relevant change can request one check. After layout, unchanged
visible candidates enter a waiting condition: they remain pending but cannot
reserve another frame or defeat the stable-sync/composition fast paths. Row
reconciliation, information/group remeasure, geometry/mount/typography changes,
source/stream/tool observations and actual navigation retain their existing work
or re-arm eligibility. A new data topology still splits invalid pairs immediately.

The main panel uses the shared work predicate in its scroller observer and
wheel-only composition guard. Child rendering performs the same guarded sync
and only notifies after an accepted frame if display revision or restore changed.
Both host callbacks use the same reservation gate. No backend execution, draft,
accepted command, source text, Copy payload, pair identity or forced tail following
was introduced or changed.

## Restore convergence correction

The existing restore retry budget is independent of pairing. An intermediate
implementation refused further frames whenever retries reached0. Review found
that it also prevented later ordinary render from finishing a retained restore.

A regression consumes the two permitted geometry retries, drains already queued
callbacks while probes are missing, verifies automatic polling stops, then lets
ordinary painting publish real geometry. Before repair it failed because the
restore remained pending (`restore-red-drained.log`). An earlier version that
only reset frame_pending passed misleadingly because a real callback remained
queued; that fixture result is not used as proof.

`begin_frame` now permits a restore callback when retries remain, its validity key
needs rejection, or its target has usable current stamped geometry. Exhausted
missing geometry waits; later available geometry permits verification without
starting an unbounded repaint loop. Existing navigation, width and disclosure
validation/cancellation remain in `validate_frame_restore`.

## Added regression coverage

- Main visible pending pair: fixed viewport/source/disclosure settles with no new
  frame reservations or transcript composition across12 forced observation frames;
  candidates and distinct keys remain. Real wheel then pairs them offscreen while
  still paused. The wake phase advances only actual callbacks/dirty effects, not
  forced render_frame refreshes.
- Main rem/viewport/active transitions re-arm bounded work, preserve visible
  pending intent, settle again and remain wheel-wakeable.
- Child visible pending pair: retained ancestry history, real wheel-to-top and
  actual group-header click, source refresh adds result, reservations converge;
  real wheel wakes/pairs without forced refresh and preserves paused mode.
- Restore budget exhaustion: missing probes stop polling, later ordinary render
  verifies and clears the original request.
- Same-width typography: real virtual-window rem change advances mount, clears
  old section/probe data and does not repeat invalidation when metrics are stable.

`scheduled_frames` is cfg(test/test-support) instrumentation at the actual shared
reservation point. Counts measure scheduling, not native frames, CPU or memory.
The typography test is a targeted state invariant with seeded geometry, not
painted glyph/clipboard acceptance. Existing painted scroll/reflow controls are
reported separately.

New modules follow owner test placement. ui-subagents adds only the existing
ui-message `test-support` feature to its dev-dependencies, not a production
feature or dependency version. Root Cargo.lock is unchanged.

## Executed gates in worktree

All Cargo commands use locked/offline/j1; tests use one test thread.

| Check | Result |
| --- | --- |
| ui-message all-target tests |44 passed |
| Sessions `pending` filter |24 passed,2 existing ignored; not all Sessions tests |
| Child canonical tests |13 passed |
| Three affected crates all-target/all-feature check | exit0 |
| Three affected crates all-target/all-feature strict Clippy | exit0 |
| Sessions scroll_layout |10 passed |
| Sessions stream_projection |44 passed |
| Sessions work_time |8 passed |
| Main inner-wheel deferred pair |1 passed |
| Active LSP, seven earlier changed paths |7 clean; later final changed paths rechecked separately |

The larger Sessions transcript run was79 pass/6 fail. A private source/target
baseline was rebuilt from the task's base commit with the same inherited
input/composer overlays and no memory-hotspot implementations:77 pass/6 fail.
All six failed names match; the repaired tree adds the two new main-host tests.
No original assertions were changed. The old failures are:

1. `expanded_long_skill_read_output_reuses_retained_markdown_state_through_wheels`
2. `groups::streaming_code_preview_uses_code_group_and_disclosure`
3. `mixed_stream_empty_thinking_transitions_and_waiting_progress_render`
4. `multiple_markdown_code_blocks_copy_independently_through_wheels_and_mutation`
5. `prose_and_plain_output_render_markdown_structure`
6. `valid_legacy_source_expansion_migrates_to_grouped_operation_and_stream_children`

This is not a full-green Sessions/workspace claim. Existing ignored cases and
block0.1.6/nix0.28.0 future-incompatibility notices remain. Intermediate compiler
errors (ListOffset equality, borrow lifetimes, test-module/Render fixtures and
missing test-support) were fixed and are not behavioral-red evidence.

## Remaining boundary and integration

No native CPU, RSS, footprint, input-latency or long-duration measurement was
performed. There is no product-wide saving estimate or complete-plan acceptance.
Input-driven convergence is established for these controlled virtual fixtures;
additional native workloads can reveal other invalidation patterns.

The user requested integration into the main folder after completion. Integrate
only task-owned diffs with a three-way content merge against the shared base,
preserve main's independent image loader/host fields and all unrelated work,
keep Git staging untouched, then run main-folder gates. Do not copy the entire
worktree or merge its inherited input/composer edits. No automatic application
restart, release launch, commit or push is part of integration.

Evidence: `/tmp/octarium-pending-convergence-20261027/`, with baseline and final
command logs. Main integration backups/manifests are under
`/tmp/octarium-memory-integration-20261027/`. These temporary raw receipts can expire;
source/tests and this scope record remain reproducible.
