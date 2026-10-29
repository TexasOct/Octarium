# Read-only Git tracking design

Shared preview design: [parent](../10-12-file-preview-git/design.md).
A subsequent user-directed headless delivery adds status/branch queries, safe
stage/unstage and branch switching, linked-worktree management and remote query.
See the [implemented controller scope](../../../crates/backend/docs/git-controller.md).
This does not close the diff/graph, UI, refresh or workspace-opening requirements
below; those remain planning/integration work.

## Backend and neutral API

Backend owns repository discovery, installed Git capability checks, bounded process reads and typed observation/diff/graph data. Use existing API/domain identity patterns and public facade conventions; GPUI panels/styles do not enter backend/API snapshots. Preserve original path identity in machine-readable parsers.

Read status porcelain v2 and NUL-delimited worktree metadata. Disable optional index refresh locks for background observation, external diff/text-conversion helpers and implicit fetch. Capability failures are typed outcomes. Bind all results to repository/worktree/workspace and observation revision.

## Status and diff

Keep index, worktree, conflict and unsaved-draft dimensions separate. User-visible color is a semantic token plus non-color badge; parent directories show aggregate modification state/counts. Deleted files remain in Changes. Gitignored files can remain in the existing ordinary tree without acquiring a fabricated modification state.

Diff explicitly names its layer and snapshot. Index compares to HEAD, worktree to index; handle absent HEAD, untracked additions, binary, rename and conflict paths with correct outcomes. Display source-preserving unified diff with context/line numbers. It never writes to Git or changes an editor draft.

## Graph and worktrees

Build graph from commit OIDs and parent edges, paginate using captured query tips and invalidate cursors on ref changes. Show branch/upstream metadata, detached state and read freshness. Read other worktree statuses with bounded concurrency and independent loading/error state.

Worktree Open as Workspace validates the canonical path through existing registration/API activation, reuses known registered roots and preserves current workspace/draft lifecycle. An observation listing another path is not direct Files authorization for that path.

## UI and persistence

Files/Git are sibling sidebar surfaces. Changes is the default; Branches and Worktrees are explicit sections. Graph and Diff are retained main-area dock panels, with neutral keys/payloads added together with UI serialization adapters. Persist view identifiers, not process/parser state or full histories. Late completions after panel/workspace retirement are discarded.

## Verification

Use actual temporary repositories with staged/unstaged overlap, unusual filenames, renames, deleted/untracked files, conflicts, initial HEAD absence, linked/detached worktrees and subdirectory scope. Confirm query reads leave refs/index entries unchanged and do not perform fetch. Use real UI clicks for tree/source versus list/diff and registered worktree opening.
