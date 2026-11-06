# Tool-output observation: second implementation batch

Status: **implemented with scoped Rust regressions in the isolated worktree;
not merged, not native-profiled.** This follows the user's instruction to continue
implementation after [the first transcript batch](transcript-hotpaths.md).
The [overall plan](plan.md) remains incomplete.

## Scope

Worktree: `/Users/texas/Workspace/octarium-ui-memory-optimization`.
Branch: `perf/memory-optimization`, base `9b7a7e4502f324aada999b0d51e69a00f43a1947`.

This batch changes `crates/ui-message/src/projection.rs`, registers an external
test child in `src/projection/tests.rs`, and adds
`src/projection/tests/tool_outputs.rs`. The previous timer/remeasure source
fingerprints and Cargo.lock remain unchanged. Main-worktree source, Backend/API,
protocol, event queues and runtime behavior were not edited. No commit or merge
was created.

## Behavior and work change

Previously, every tool-state refresh cloned latest JSON from all Tool/Bash
activities into `observed_tool_outputs`, including completed tools, queued tools
and activities without an eligible displayed consumer. Change detection also
compared their complete latest Values. Any changed stream row, including ordinary
prose, forced another refresh.

The output cache now retains an exact tool ID only when at least one indexed
`tool_rows` entry has all of:

1. `settled.is_none()`;
2. effective `tool_state(...) == ActivityState::Running`;
3. a corresponding activity from which the existing rendering path can read latest.

These are the same conditions under which the current partial-output renderer
reads `activity.latest`. Some(Running) on a real streaming result is deliberately
not equivalent to None: that result's own Output remains authoritative.
Deferred call/result rows can share an ID; map entry insertion clones latest at
most once and a settled row does not mask a separate live consumer.

The remaining relevant latest snapshots are still owned Values: this is **not**
a zero-copy revision/Rc redesign. It removes irrelevant cached copies and avoids
comparing their latest values; it does not eliminate every JSON clone or scan.

States, timing sidecars and phase keep their original change detection. Latest
comparison is limited to existing output-cache members. Membership is rebuilt
on state/phase changes or a forced topology refresh; topology initialization
still calls `refresh_tool_states(..., true)`, even when final display equality
makes `update_read` return false. This is necessary to admit newly visible or
newly unambiguous consumers without waiting for activity data to change.

The stream-token fast path reuses its existing per-row tool lookup and records
force only if an actually changed stream row is a tool row. Prose-only changes
therefore do not refresh or re-copy unchanged partial snapshots. Tool-argument
changes still force refresh, because rebuilding that row must reinstall partial
Output even if the activity's latest data has not changed.

No pending flag, may_form predicate, pairing wake schedule, tool state priority,
source/display identity or committed-formatting policy changed.

## Regression evidence and fixture corrections

The cache-scope regression executed against pre-fix production behavior and
failed with4 cached latest values instead of1 (`red-behavior.log`, exit101).
The fixture has one live partial consumer, one settled result, one queued call
and one unrelated running activity carrying large synthetic latest data. With
the repair only the live consumer is cached; changing the other latest values
neither invalidates projection nor replaces the authoritative final result.

The first prose fixture omitted an active stream epoch. Its token update
correctly rebuilt topology instead of following the intended fast path, so that
failure does **not** establish the force defect. The fixture was corrected to a
fixed `StreamEpoch`, with an explicit unchanged matched-atoms assertion. A second
fixture assertion also initially expected zero formatted atoms; it was corrected
to one changed stream atom, preserving zero committed-history reformatting.

The corrected fixed-epoch test was then run with only the old
`force = !changed.is_empty()` behavior temporarily restored. It failed with2
refreshes instead of1 (`red-force-fixed-epoch.log`, exit101,0/1). The temporary
negative control was removed, the repair restored and final checks rerun.
The report does not combine the fixture failures with product regression reds.

An initial module-path compile failure and a later test-closure borrow failure
were corrected and retained as compile failures, not behavioral evidence.
The existing projection tests are mounted through an explicit path, so their new
child uses an explicit `tests/tool_outputs.rs` path without widening production
visibility or moving existing tests.

## Eight new controls

All execute the real `Presentation::update_read` borrowed-input path:

- cache only live partial consumers; ignore unrelated/settled/queued latest changes;
- fixed-epoch prose tokens do not force a tool refresh, preserving the committed
  tool row and partial output, with only the changed stream atom formatted;
- latest None→Some→Some→None, Running→Queued/WaitingForInput/Failed→Running,
  activity deletion and exact repeated no-op inputs preserve valid change detection;
- committed topology completion, reopening, duplicate-ID ambiguity and removal
  rebuild or release the consumer cache;
- deferred call/completed-result pairs observe the unpaired call once, preserve
  the final row under latest changes, then release the cache on pairing;
- tool-argument token updates force partial reinstallation without rematching history;
- a stream topology change creates a consumer from an empty output cache while
  activities/state/phase remain unchanged, then removes it again;
- deferred same-ID call plus Some(Running) streaming result preserves the result's
  original Output under latest changes and uses it after pairing.

A cfg(test) per-Presentation counter is incremented inside actual refresh work,
after its early guard. It is a work-path assertion, not a native timing metric.
Cache membership is inspected by the owning private test child; no production
counter or new public API was added.

## Executed verification

Commands run from the independent worktree using `--locked --offline` and
`--test-threads=1` where applicable:

| Check | Result |
| --- | --- |
| `octarium-ui-message` all-target tests |43 passed,0 failed, including8 new controls |
| ui-message all-target/all-feature check | exit0 |
| ui-message all-target/all-feature strict Clippy (`-D warnings`) | exit0 |
| ui-message package-scoped format check | exit0 |
| Active LSP probe of three changed Rust files |3 confirmed clean,0 diagnostics |
| Sessions `panel::tests::stream_projection` |44 passed |
| Sessions `work_time::` |8 passed |
| Sessions `pending_pair` |2 passed |
| Child `stream::canonical::tests::` |12 passed |
| Worktree diff whitespace | exit0 |

These are scoped results, not full Sessions/Subagents/workspace acceptance. The
prior Markdown5-failure baseline was neither weakened nor rerun by this batch.
Existing block0.1.6/nix0.28.0 future-incompatibility notices remain; strict Clippy
still exits0. A missing blast-radius graph is not a clean dependency report;
consumers were explicitly selected from current source and owner READMEs.

## Limits and next step

No RSS, footprint, allocation-byte total, frame rate or native CPU improvement
has been measured for this batch. The test's4→1 cache membership reduction is
specific to its synthetic inputs, not a product-wide75% memory claim. Active
partial output still needs owned observation snapshots and partial rendering;
state/timing checks retain their original scope.

The next UI item is pending wake/convergence. Preserve pending pairing intent
while bounding automatic frame retries; wake on relevant geometry/navigation or
source changes. Do not clear pending merely because may_form currently rejects
visible pairs. Backend snapshot sharing and complete projection caching remain
separate candidates with their own revision/observer contracts.

## Source and log identity

Raw outputs and complete source/log hash manifest:
`/tmp/octarium-tool-outputs-20261027/verification-manifest.json`.
Local artifacts can expire; the retained source and test names support reruns,
not attribution of a future run to these original receipts.

| File | SHA-256 |
| --- | --- |
| projection.rs | `d08eff8f6adf88a040864fa7f2ec62f69526fc533038054c68afd661afb0995b` |
| projection/tests.rs | `38c10a89b9844f5fee705494dc1e03d7ee62a43dc1fbf984e23cdcca4fc43b65` |
| projection/tests/tool_outputs.rs | `1939bf5e0754feaaa1ae608361a0531d7aa2222c737f7629151a4b3f110fb31a` |
| Cargo.lock, unchanged | `37f0a732f0ec10bed5a9f9cfddf4b15d8563632e9b344f650ebfd78bfe8190fa` |
