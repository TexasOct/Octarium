# Transcript hotspots: first implementation batch

Status: **timer reconciliation and batched remeasure implemented and scoped Rust
regressions passed in the isolated worktree; not merged, not native-profiled.**

This follows the user's supplemental hotspot list and subsequent instruction to
start. It does not replace the earlier [W1 snapshot baseline](baseline-w1.md) or
claim completion of [the overall memory plan](plan.md).

## Scope and ownership

Worktree: `/Users/texas/Workspace/octarium-ui-memory-optimization`.
Branch: `perf/memory-optimization`.
Base: `9b7a7e4502f324aada999b0d51e69a00f43a1947` plus the previously recorded inherited
input/composer edits. Those inherited source bytes remain unchanged.

Production changes are confined to `crates/ui-message`:

- `src/lib.rs`: one timer reconciliation after projection; stable-input guard
  includes the timer's active state; both changed-row loops use a batch API.
- `src/owner.rs`: a private `synchronized_timer_active: Option<bool>` records
  which active state was applied. Initial None forces first reconciliation.
- `src/scroller.rs`: `remeasure_many(&[usize], cx) -> bool` remeasures valid indexes
  and notifies once if any index was accepted.

Tests live in the owner's ordinary external modules, not production test APIs:
`src/tests.rs`, `src/tests/tool_timers.rs`, `src/scroller/tests.rs`.
The README links these entrypoints. No manifests, dependency lock, protocol,
Backend DTOs, event queues, copied input/composer code or main checkout source
were changed in this batch. No commit or merge was created.

## 1. Timer synchronization

### Before

`TranscriptSync::sync_rows_with_geometry` synchronized timers once before the
stable-input guard and again after projection. A stable early return still
scanned existing rows. Each timer's retain predicate linearly searched rows,
followed by another full row traversal: worst-case O(T×R + R).

### After

The guard skips timer work when sources, stream, phase, tool state and active
state are unchanged and no pending pairing requires work. Active changes bypass
the guard, so hiding still synchronizes timers to None immediately; activation
restores original timing rather than restarting elapsed duration.

The remaining helper walks rows once, collects valid timing keys and updates or
creates the retained timer entity; retain then checks set membership. Expected
work is O(R+T), with a temporary HashSet of valid timing keys. Stable calls avoid
that set allocation. This trades bounded temporary set storage for removal of
quadratic row scans; no measured net-memory saving is claimed.

Timer-only completion and sidecar removal still pass through the existing
`tool_states_changed` predicate. Same-key timer identities remain stable. Timing
or row removal removes map ownership. The helper does not change pending pairing,
clock prepaint leases, original source timestamps or completion authority.

### Executed red → green evidence

The first regression calls the real `TranscriptSync`, not only a private helper.
Before the production change it failed: initial synchronization performed2
passes instead of1 (`timer-red.log`, exit101,0/1). With the repair it passes.

The final tests verify:

- 128 distinct timed rows: one initial pass and exactly 128 row visits;
- 8 unchanged synchronizations: zero helper passes, row visits or timer visits;
- a timing-only update: one pass, 128 row visits, 128 retained-timer visits and
  unchanged timer entity identities;
- real timer paint/tick through a headless Root: active→inactive stops ticks,
  reactivation preserves original elapsed time, completion while inactive remains
  hidden then resumes as a frozen completed label;
- sidecar removal while inactive and later activation do not revive it;
- removing source rows releases their timer map entries;
- one synchronization changing three independently grouped tool rows uses one
  batch remeasure notification.

Traversal counters are test-local and sit in the actual helper loops. They are
work evidence, not a native CPU measurement. Stable sync still evaluates its
existing guards, including tool-sidecar comparisons; it is not claimed O(1).

## 2. Batched remeasure

`remeasure_many` preserves the old per-index invalidation boundaries and calls
`ListState::remeasure_items(index..index+1)` for every accepted index. It ignores
`index >= item_count()` before adding1, including usize::MAX. It returns true if
any valid index was accepted. A valid batch notifies once; empty/all-invalid
batches do not notify. Duplicate valid indexes are harmless and do not multiply
notifications; the API does not promise deduplicated underlying invalidations.

The existing range API's behavior is unchanged, including accepted empty ranges.
Splice still precedes changed-row remeasure; tail/paused restoration still follows
it. Other operations, such as splice or scroll_to, may notify independently, so
this does **not** claim one notification for the entire transcript update.

The first runnable batch implementation forwarded through the existing per-row
wrapper. Its regression failed with2 notifications instead of1
(`remeasure-red.log`, exit101,1 pass/1 fail). The final implementation bypasses the
notifying wrapper and notifies after all underlying invalidations.

Final batch tests cover multiple valid indexes, duplicates, mixed valid/invalid,
empty/all-invalid/zero-item cases and usize::MAX. A real virtual list changes two
row heights, applies the batch, paints, and verifies both heights changed while
item count, navigation and tail-follow mode remain intact. A non-target row's
height stays unchanged; this is not an independent assertion that its internal
cache was never invalidated.

A cfg(test) counter is placed next to the actual remeasure notify calls. GPUI
coalesces entity notifications, so observer callback counts alone would not prove
how many calls were made. Neither counter proves repeated immediate re-entry or
render count; no N→1 frame-reduction claim is made.

## 3. Executed validation

Commands use `--locked --offline` and tests use `--test-threads=1` from this
worktree. Raw outputs preserve original failures and subsequent results.

| Scope | Result |
| --- | --- |
| ui-message all-target tests |35 passed,0 failed; includes6 added cases |
| ui-message all-target/all-feature check | exit0 |
| ui-message all-target/all-feature Clippy, `-D warnings` | exit0 |
| ui-message package-scoped format check | exit0 |
| Current active LSP probe, six changed Rust paths |6 confirmed clean,0 diagnostics |
| Main Sessions `work_time::` |8 passed |
| Main Sessions `panel::tests::stream_projection` |44 passed |
| Main Sessions `scroller_` |3 passed |
| Main Sessions `pending_pair` |2 passed |
| Main Sessions `pending_restore` |3 passed |
| Main Sessions `expanded_section_anchor_survives_width_reflow` |1 passed |
| Child `stream::canonical::tests::` |12 passed |
| Worktree diff whitespace check | exit0 |

The six added ui-message tests are:

- `tests::tool_timers::transcript_timer_sync_skips_stable_inputs_and_visits_changed_rows_once`
- `tests::tool_timers::transcript_timer_sync_preserves_pause_resume_completion_and_removal`
- `tests::tool_timers::transcript_timer_batch_remeasures_changed_groups_with_one_notification`
- `scroller::tests::remeasure_many_notifies_once_for_all_valid_rows`
- `scroller::tests::remeasure_many_ignores_empty_and_out_of_range_indexes`
- `scroller::tests::remeasure_many_invalidates_every_target_without_resetting_the_list`

Consumer commands run the unmodified existing test bodies. They are scoped
coverage, not full Sessions/Subagents/workspace acceptance. The earlier Sessions
Markdown5-failure baseline is preserved and was not rerun or repaired by this
batch. Existing dependency future-incompatibility notices for block0.1.6 and
nix0.28.0 remain; strict Clippy exits0.

The cached dependency graph was unavailable for a blast-radius report. Explicit
main-session and child-transcript consumers were selected from the owner READMEs
and current source instead; passing checks do not restore graph coverage.
Earlier formatting checks failed on newly added test formatting, which was then
fixed with package-scoped formatting; final checks above pass. No unrelated
formatting cleanup was undertaken.

## 4. Limits and next work

Not established:

- the supplemental claim of40% main-thread samples attributable to this helper;
- a measured native CPU, FPS, input latency, RSS or footprint improvement;
- stable pending-pair frame convergence; pending state was deliberately not cleared;
- eliminated full JSON copies in observed tool outputs;
- shared Backend snapshots, diff events, changed overflow policy or projection caching;
- completion of the overall plan or a long-duration native acceptance run.

Next isolated change should narrow observed_tool_outputs/force with real
Running-partial, settled-authority and prose-only work regressions. Pending work
must distinguish retained pairing intent from the need for another automatic
frame, and wake correctly after geometry/navigation changes; mechanical clearing
of pending remains rejected. Backend sharing follows its own W1/P2 comparison and
must preserve atomic bootstrap, cursors, editor intent and resync.

## 5. Source and evidence fingerprints

Primary logs and complete command outputs:
`/tmp/octarium-transcript-hotpaths-20261027/`.
`verification-manifest.json` records source/log SHA-256 and worktree identity.
These local artifacts may expire; rerun from the retained source rather than
claiming a future run is the original receipt.

| Source | SHA-256 |
| --- | --- |
| ui-message/src/lib.rs | `639ecdfdff199f8d2564ec8d587cdc0e9f6275720a718a409e0cbc2d159b0dae` |
| ui-message/src/owner.rs | `5fe59867ed269094b1342774bb833d2bd5ae8fe6edd0dd885d7c51f5d4f2d761` |
| ui-message/src/scroller.rs | `28d5fb6cd979f916ace1883c6e55ea506f4ad8db2ae474cdb5c51b40234cb70f` |
| ui-message/src/tests/tool_timers.rs | `82dfefecf6f42a055e14d04cc9b12e0d41ec7bf2463b03682de78b25578685cb` |
| ui-message/src/scroller/tests.rs | `f5c69995f97d214825cc997154ba53fb6047706e909a225fdd9498c930b3d510` |
| Cargo.lock, unchanged | `37f0a732f0ec10bed5a9f9cfddf4b15d8563632e9b344f650ebfd78bfe8190fa` |
