# Execution plan

> Archived at the user’s request on 2026-11-06; removed from the active queue.
> Existing checklists and acceptance gaps are unchanged. See [archive note](archive-note.md).

Status at 2026-10-23 archive maintenance: historical records call the language-resource
child delivered/archived, but its archive body and acceptance evidence are missing.
Preview has Markdown/Mermaid implementation and was archived at the user’s request
after this round of rendering/style testing; P1–P5 remain open. Git remains an active
planning child requiring implementation review. This parent stays active as the
integration owner, with AC1–AC17 unchecked. The original planning checklist and
sequence below are historical, not a new requirement to repeat delivered work.

## Planning preflight

- [x] Resolve the product decisions listed in `prd.md` / `design.md`.
- [x] Research version-specific existing language resources / Mermaid coverage and the locked GPUI highlighter integration seam.
- [x] Complete the lossless PRD convergence pass; retain R1–R3 and AC1–AC17 mappings.
- [x] Split independently verifiable deliveries into child tasks with explicit dependencies and child acceptance.
- [x] Present the final design for user review.
- [ ] Obtain final planning approval before entering child implementation.

Context validation currently succeeds. It reports that `pi-rpc-gui-contract.md` and `ui-module-guidelines.md` exceed the injection size limit. Implement/check readers must finish reading relevant source documents beyond injected fragments; a truncated injection is not complete context.

## Complexity order

Order from lowest to highest total implementation complexity. Scores are relative to these three approved scopes, not time estimates. Consider new API/backend/UI/persistence surfaces, reusable foundations, integration uncertainty and meaningful verification burden.

| Order | Child | Relative complexity | Main reason |
| --- | --- | --- | --- |
| 1 | Language and highlight resources (historical archive body/evidence missing) | 3 / 5 | Reuses Syntect and the existing GPUI highlighter/editor/preference seams; new work is mostly the registry, retained-editor adapter, resource management and hot-reload correctness. |
| 2 | [File preview (archived by user request; remaining acceptance open)](../10-12-file-preview-rendering/prd.md) | 4 / 5 | Adds shared Markdown extraction, draft-bound preview jobs, Mermaid/raster/font integration, contained assets and persisted mode while retaining existing conversational behavior. |
| 3 | [Read-only Git tracking](../10-12-git-readonly-tracking/prd.md) | 5 / 5 | Introduces the broadest backend/API/UI subsystem: repository/process parsing, layered status, multi-worktree observations, paginated graph, diffs, tree/sidebar/dock integration and real-repository verification. |

The smallest task is still substantial: unknown-language imports and hot reload must preserve exact text/history/selection and reject stale results. The sharpest localized uncertainty is the preview renderer's PNG/font/display-scale checkpoint; Git has the largest total scope and the widest edge-case matrix.

This ordering agrees with the dependency sequence below. Preview uses the accepted language/theme boundary. Git backend reads can proceed independently, but shared sidebar/dock/persistence UI integration follows the prior deliveries. The parent task is integration/review work and is not ranked as a fourth feature.

## Implementation sequence

1. Preserve current source/index inputs; load relevant specs and bind the active child task to the actual session.
2. Implement `10-12-file-language-resources`: existing language/theme loader, retained-editor adapter, independent appearance selections and state-preserving hot reload.
3. Preview `10-12-file-preview-rendering` is archived by user request after partial delivery. Retain open contained assets/links, per-file mode persistence and native acceptance as follow-up scope; do not treat archive status as permission to mark P1–P5 complete.
4. Implement `10-12-git-readonly-tracking`: neutral Git observations, accurate layered status, changes/tree/branches/worktrees, graph and unified read-only diff navigation.
5. Git backend query/parsing work remains independently possible. Coordinate shared sidebar/dock/persistence UI integration with the archived preview boundary and any follow-up work; archive status does not satisfy missing integration evidence. Parent/child links do not schedule this ordering.
6. Verify cross-delivery behavior, persistence/restoration and workspace-switch ownership against final acceptance.

## Required evidence shape

- Real imported resources and source-byte / cursor / undo preservation for dynamic editor updates.
- Actual Markdown / Mermaid output for accepted fixtures; source-only display is not successful preview acceptance.
- Temporary real Git repositories with staged/unstaged overlap, deletions, renames, conflicts, untracked paths, subdirectory scope and multiple worktrees.
- Real retained UI action tests for source/preview and agreed Git navigation, plus existing file, selection, Markdown and dock regression checks.
- Source-bound Cargo/check receipts, using serial workspace verification where required by project specs.

## Validation commands after code changes

Run child-specific controls first, then the affected existing suites and the documented workspace gates. Representative existing controls are:

```sh
cargo test -p octarium-ui --lib ui::files:: --locked --offline -- --test-threads=1
cargo test -p octarium-ui --lib ui::sessions::panel::markdown::tests:: --locked --offline -- --test-threads=1
cargo test -p octarium-ui --lib stream_file_opening_ --locked --offline -- --test-threads=1
cargo test -p octarium-ui --test native_markdown_width --locked --offline
cargo test -p octarium-ui --test ui_architecture --locked --offline
cargo test -p octarium-backend --lib files:: --locked --offline -- --test-threads=1
cargo test -p octarium-backend --lib workspaces:: --locked --offline -- --test-threads=1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

Resolve new dependencies in the authorized implementation step before offline gates. An uncached dependency failure is an actual failed/offline prerequisite, not a source/test pass. Recheck package spec Quality Check sections for the final command set and supported target-platform exclusions. Active LSP checks cover changed Rust files when available; an empty cached diagnostic list is not proof.

Verify AC17 with a retained dirty file, theme/resource update, preview mode change, status refresh and workspace round trip, including delayed completions. Do not count task-context validation as code/runtime acceptance.

## Rollback boundaries

- An invalid language/theme update keeps the prior accepted registry.
- A failed or stale preview keeps its source authoritative and never alters the editor buffer.
- Failed/stale Git reads preserve or explicitly mark the last observation and never issue Git writes.
- New view-state decoding falls back for old stored snapshots.
