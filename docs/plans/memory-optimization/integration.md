# Main-folder integration checkpoint

Status: **task changes integrated into the main working directory and scoped
post-integration checks passed; no commit, push, application restart or release
performance acceptance.**

## What was integrated

The user requested main-folder integration after the pending batch. Task-owned
changes from `perf/memory-optimization` were applied to
`/Users/texas/Workspace/minipi-ui` on `main`, whose HEAD remained
`9b7a7e4502f324aada999b0d51e69a00f43a1947` at this checkpoint.

Scope: timer reconciliation/linear retain, batched remeasure, scoped partial-output
observation, and bounded pending/restore frame scheduling, with their tests,
owner documentation, W1 diagnostic probe and plan records. See
[the plan](plan.md), [first batch](transcript-hotpaths.md),
[output observation](tool-output-observation.md) and
[pending convergence](pending-convergence.md).

32 task files were integrated using a content three-way merge against the shared
base for existing tracked files and checked creation for new files. All preview
merges were conflict-free. This is **working-tree integration**, not a Git branch
merge commit. The branch and worktree remain available; no unrelated work was
staged or committed.

Main-folder image work was retained, including `ConversationRender.file_images`,
`FileOpenHost.images = file_images.cloned()`, the session loader field/setter and
forwarding into the transcript renderer. The task did not overwrite main's
Cargo manifests/lock, logging, Files, images, input/composer/locale or other
unrelated edits. The inherited ui-component/input/composer modifications in the
isolated worktree were explicitly excluded.

## Preservation checks

Before application, a manifest captured main's tracked/untracked source-file
hashes, task-file backup bytes and index hash. Every target was checked unchanged
since preview before `git apply --check` and `git apply`. Immediately after
application and again after Cargo verification:

- all32 integrated task files matched the planned merge hashes;
- all pre-existing source files outside the task scope matched their original hashes;
- the main Git index bytes were unchanged;
- image-loader connection markers remained present;
- task-scoped diff whitespace checks passed.

Subsequent documentation-only updates mark integration complete and add this
record; they do not change the tested production source. Backups and the complete
integration patch/manifests are in `/tmp/minipi-memory-integration-20261027/`.
Do not restore a whole index/worktree from these artifacts over later work.

## Main-folder checks actually executed

From the main workspace, with `--locked --offline -j1` and one test thread:

| Check | Result |
| --- | --- |
| ui-message/ui-sessions/ui-subagents all-target/all-feature check | exit0 |
| Same three crates all-target/all-feature Clippy, `-D warnings` | exit0 |
| ui-message all-target tests |44 passed,0 failed |
| Sessions `pending` filter |24 passed,0 failed,2 existing ignored |
| Sessions stream_projection |44 passed,0 failed |
| Sessions scroll_layout |10 passed,0 failed |
| Sessions work_time |8 passed,0 failed |
| Child canonical |13 passed,0 failed |

Counts overlap with earlier worktree runs and are not added to them. These are
scoped consumer checks, not a full Sessions/Subagents/workspace verdict.
Existing block0.1.6 and nix0.28.0 future-incompatibility notices remain; strict
Clippy exits0. A cross-root LSP check confirmed3 paths and left1 inconclusive;
that is not an all-clean LSP claim. Explicit main-folder Cargo gates above are
the post-integration compile evidence.

The independent worktree's larger transcript baseline still has six pre-existing
failures reproduced before and after these optimizations:77/6 before and79/6
after the two new main-host tests. That larger gate was not rerun in main, where
independent image changes can alter its result; do not transpose the worktree
verdict onto the combined main source.

## Remaining work

- Quantify native CPU/allocation/footprint effects under a controlled workload;
  no40% claim or product-wide saving estimate is established.
- Continue Backend immutable snapshot selection/experiments separately; no event
  diff, queue-overflow replacement or whole-state revision cache was implemented.
- Preserve and resolve broader existing failures in their own scopes, without
  weakening assertions to label this checkpoint fully green.

The running application was not rebuilt/restarted by this integration. Source
changes take effect in a newly built application, not automatically in the
existing process.
