# Git machine-readable observation adapter

Date: 2026-10-12. Status: implementation design evidence, no product Git module or runtime tests yet.

## Primary documentation

- <https://git-scm.com/docs/git-status>
- <https://git-scm.com/docs/git-worktree>
- <https://git-scm.com/docs/git>
- <https://git-scm.com/docs/git-diff>

## Chosen integration

Use a backend-owned installed-Git process adapter with explicit argument arrays and typed neutral snapshots. Do not parse human-facing status/log text or expose shell commands as UI actions. Check executable/format support at runtime and report a typed unavailable state while keeping Files usable.

## Verified format behavior

`status --porcelain=v2 -z` has separate index/worktree XY status and ordinary / rename-copy / unmerged record forms. Path records use NUL separation. Renames carry both current and original path. Parsers must handle mixed record forms in any order and preserve path identity rather than splitting paths on whitespace/newlines.

`worktree list --porcelain -z` emits labeled attributes and NUL-terminated records. Worktree metadata includes HEAD, branch or detached state, plus optional locked/prunable flags. Read status for each valid worktree through bounded asynchronous requests.

The official status Background Refresh section states that ordinary status refreshes and writes the index stat cache. `git --no-optional-locks status` avoids this optional write and contention for a background observer. The index-content/read-only product requirement does not mean normal status is byte-preserving without this option.

Diff's default comparison is worktree versus index; `--cached` compares index against a commit/tree, normally HEAD. `--no-ext-diff` and `--no-textconv` disable configured external helpers. Handle initial repositories without HEAD and untracked files separately, with typed outcomes rather than fabricated empty diffs.

## Further implementation checks

- Resolve repository/worktree roots and compare canonical containment with the selected workspace.
- Read refs/parents as structured identifiers; capture query tips for stable paginated graph history.
- Capability-check suppression of implicit object retrieval in partial clones before any history/object operation. First release performs no fetch.
- Cover binary changes, conflicts, rename pairs, filenames with whitespace/control/non-ASCII bytes, invalid/missing worktree paths and repositories without commits.
- Bound process duration/output, cancel work on owner retirement and reject late revision/owner mismatches.
- Status for unsaved UI drafts remains separate from saved disk/index observations.

These docs establish format semantics. They do not verify installed Git capabilities or any Octarium implementation yet.
