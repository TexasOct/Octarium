# File highlighting, preview and Git observation design

> Archived at the user’s request on 2026-11-06; removed from the active queue.
> Status statements below are historical, not new acceptance. See [archive note](archive-note.md).

Status at 2026-10-23: this parent remains active with final integration acceptance open. Preview has partial Markdown/Mermaid delivery and is archived at the user’s request, with remaining acceptance open; Git remains active planning. Historical language-resource archive evidence is missing. The boundaries below define required behavior/evidence, not completed runtime acceptance.

## Ownership

- `octarium-api`: neutral file / Git observation identities and snapshots. No GPUI entities, parser objects or concrete process implementation in public wire types.
- `octarium-backend`: contained workspace file operations, repository discovery, read-only Git queries and asynchronous result ownership.
- `octarium-ui`: retained editor, language/theme runtime resources, document preview, sidebar, graph and diff presentation.
- Application composition: binds backend handles and user-resource preferences to the retained UI owners.

## Language and theme resources

Use existing Syntect parsing/highlighting with `.sublime-syntax` and `.tmTheme` resources. The researched candidate is Syntect 5.3.0. Current GPUI Base 0.7.0 has an `InputHighlighter` / factory seam that can host an application adapter; preserve its locked registry boundary.

Keep language definitions and highlight themes independently versioned. Parse a candidate registry off the rendering path, resolve required definitions, then adopt it atomically. Failed reloads leave the prior usable registry installed. Existing editors refresh the adapter and style revision without resetting their text.

The first resource owner is application-global: embedded initial resources, user resource directory and settings import/reload. File language is detected from name / extension / content cues with a manual override. Unknown languages remain editable as plain text.

Compatibility is defined by the selected upstream version and accepted resource fixtures. This design does not assume all Sublime or VS Code extensions are compatible.

Store scope/parse results independently from theme-resolved colors so a theme change does not require reparsing the file. Keep parser checkpoints per logical line and invalidate from the changed region. Highlighter adoption is keyed by file identity, buffer revision and syntax generation; byte ranges must preserve UTF-8 / rope offsets. Do not perform whole-document parsing on every paint or keystroke on the UI thread.

Global preferences contain separate light and dark syntax-theme selections. Default resolution follows application appearance; missing imported themes fall back to usable built-in choices and show a resource error. Language overrides and view mode belong to per-workspace canonical-file view state; they are separate from saved text drafts.

## Retained Source / Preview

`FileEditorResource` remains the canonical per-file draft owner. A mode toggle renders either its editor or its preview; it never calls `set_value` merely to switch modes.

Render from buffer text and `edit_revision()`, retaining canonical file identity. Preview jobs carry source, renderer and resource generations. Late results cannot replace a newer or differently owned preview.

Files Markdown uses a shared UI document adapter with an explicit Files policy for local images, relative file targets and Mermaid fences. Conversational Markdown retains its existing policy and source/selection contracts. Sharing a parser does not imply sharing resource-loading behavior.

Use `mermaid-rs-renderer` as the existing offline native renderer, with 0.3.1 as the researched candidate. Accept the documented difference from official Mermaid, with flowchart / sequence / class / state / ER as the first acceptance set. Other types remain disabled until verified. Use strict typed diagnostics; source-only fallback is not successful rendering acceptance. See `research/native-mermaid-candidate.md`.

The chosen version documents a PNG feature based on resvg and `render::write_output_png`; an initial background raster adapter may use an application-owned temporary/cache output and existing GPUI raster-image presentation. Do not assume arbitrary SVG byte support in GPUI or newer upstream Scene APIs. Resolve scale / target dimensions, font availability and exact PNG writer behavior in the first preview implementation checkpoint before extending the UI. Keep SVG generation and diagnostic text authoritative; the raster cache key includes display scale, appearance, source and renderer revision.

Preview errors identify current-source failure. Retained prior output, if shown, is explicitly stale. Images and relative targets use contained workspace resolution. Network image auto-loading is deferred.

First open uses Source. Persist the last chosen mode per workspace/file and restore it across restart; old stored snapshots default to Source. A preview capability missing after language/resource change falls back to usable Source with an explicit diagnostic rather than dropping editor state.

## Read-only Git observations

Discover the repository containing the current workspace. A selected subdirectory limits modification paths to that subtree, while branch / commit / worktree information remains repository-wide.

Backend snapshots identify repository, worktree, workspace binding and observation revision. UI applies status from the matching owner only. Git observations cover saved disk / index state; unsaved editor drafts remain a distinct signal.

Changes include added, modified, deleted, renamed, untracked and conflicted paths, with staged and unstaged dimensions. The same path can carry multiple dimensions. File-tree decoration uses colors plus a non-color marker and aggregate parent information. Deleted paths remain visible in the changes list even if absent from the ordinary filesystem tree.

Refresh local state while the workspace is visible and on explicit request. Recompute graph data on relevant refs / HEAD change, with paginated history. Remote-tracking refs are local observations with read time; automatic fetch is deferred.

Use a backend process adapter over installed Git's stable machine-readable formats. Resolve and capability-check the executable; an unavailable/unsupported Git produces a typed Git-unavailable state while Files continues working. Construct argument arrays with an explicit root, bounded output and timeout/cancellation; do not route user text through a shell.

Status uses porcelain v2 with NUL-delimited paths. Read branch/HEAD/ref metadata and `worktree list --porcelain -z` through typed parsers. Background reads disable optional index-lock refresh; normal `git status` otherwise writes index stat-cache even when used for observation. Diff reads disable external diff/text-conversion helpers and color, preserve original bytes and classify binary / unsupported paths explicitly. Prevent implicit object fetch in partial clones through a supported capability or surface an unavailable read; never silently fetch for this first release.

File status is not a single color enum: keep staged, unstaged, conflict and draft dimensions. Conflict is the primary decoration; otherwise combine a semantic color with index/worktree badges. Added/untracked use positive-tone tokens, modified uses attention-tone tokens, deleted uses error-tone tokens, rename uses informational-tone tokens, and conflicts use distinct error emphasis. Token resolution must support both appearances. Parent directories show aggregate counts/indicators rather than inventing one definitive child type.

Unified diff pages identify the selected layer: index versus HEAD, or worktree versus index. Handle initial repositories without HEAD, untracked text as an addition, binary changes as metadata, conflicts as diagnostic/source inspection, and rename source/destination paths. Diff identity includes repository, worktree, path, layer and observation revision. Refresh a stale diff explicitly; never apply diff output to a draft or treat an old diff as the current editor source.

Branches and graph are repository-wide; modified paths are workspace-scoped. Graph uses commit identities / parent edges, not rendered ASCII parsing, and paginates against captured ref tips. Ref changes invalidate paging tokens rather than splice histories from different observations. Worktree status is loaded asynchronously with bounded concurrency; show loading/error/stale state per worktree, including detached, locked and missing/prunable entries.

## UI and persistence

- Files and Git are sibling sidebar modes, composed through the existing adjacent-tab / workspace seam. Git initially shows changes; branches and worktrees have explicit sections.
- Graph and unified read-only diff are retained main-area dock panels. Add neutral tab keys/payloads and UI adapters together; persist identifiers and view preferences, not whole Git snapshots or engine/cache objects.
- Worktree selection reveals metadata. Open as Workspace routes through existing validated project/workspace registration, selecting an existing canonical root when already registered. Missing worktrees show a clear unavailable state. Existing dirty-draft and workspace ownership policy remains authoritative.
- Global syntax themes and per-file view preferences use the current preference/coalescing writer. One feature must not overwrite a newer unrelated preference or workspace snapshot.

## Proposed neutral contracts

These names describe proposed contracts, not exports already present in the project:

- `GitObservation`: workspace/repository/worktree identity, revision, read time and typed current/error/stale state.
- `GitPathStatus`: original repository-relative path identity, optional rename source, staged / unstaged / conflict state and scoped file navigation target.
- `GitBranch`, `GitCommit`, `GitWorktree`: stable refs/OIDs/paths and display metadata. Graph pagination belongs to an observation generation.
- `GitDiffRequest` / `GitDiffSnapshot`: explicit comparison layer and typed text / binary / conflict / missing-base outcome.
- `FileViewPreferences`: workspace/file identity, Source / Preview choice and manual language selection, independent of text draft versions.

Public Git observation/data flow belongs to the existing `octarium-api` / backend facade pattern. Neutral dock identities belong to domain/backend snapshot owners; all GPUI adapters and render caches remain UI-owned. Translate these proposed contracts to existing public identity types before adding new duplicate IDs.

## Data flow

```mermaid
flowchart LR
    Resources[Existing syntax and theme files] --> Registry[Validated resource registry]
    Registry --> Highlighter[Syntect GPUI adapter]
    Draft[Retained file editor draft] --> Highlighter
    Draft --> Preview[Revision-bound Markdown / Mermaid jobs]
    Preview --> FileTab[Source / Preview file tab]
    Git[Git machine-readable queries] --> Observation[Backend Git observation]
    Observation --> Sidebar[Changes / branches / worktrees]
    Observation --> Tree[File-tree decoration]
    Observation --> Panels[Graph / unified diff panels]
    Preferences[Neutral persisted preferences] --> Registry
    Preferences --> FileTab
```

## Compatibility and rollout

Preserve current UTF-8 / size / logical-line admission, canonical editor identity, file save/conflict handling and neutral dock persistence. Additive view preferences must tolerate absent data in existing snapshots.

The three child tasks are `10-12-file-language-resources`, `10-12-file-preview-rendering` and `10-12-git-readonly-tracking`. Language resources precede preview. Git backend reads can be developed independently; integrate Git UI after the first two deliveries because sidebar/dock/persistence surfaces overlap. Preview archive status does not close its remaining acceptance or block independent Git backend preparation. This parent owns AC17 and the final cross-delivery review.

Implementation checkpoints verify selected library versions, compatible grammar licenses, PNG/font fidelity and installed Git capabilities. Failures remain genuine failed checkpoints; they do not authorize replacing requested behavior with source-only diagrams or synthetic Git snapshots. If a checkpoint changes product scope, return to design review; a library/API fix preserving scope can proceed within the accepted plan.
