# ui-files — retained navigator and file editors

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-files` owns the lazy Files tree, canonical retained editor surfaces,
UI-side draft capture and file/preview presentation. Backend policy and injected
jobs retain containment, I/O admission, durable drafts and save authority.

Read here for file-open deduplication, stale results, editor lifetime, save/close
controls, language selection, search, readonly image tabs or Markdown/Mermaid previews.

- [Manifest](Cargo.toml)
- [Facade, exports and compatible save-key initialization](src/lib.rs): forwards registration to `octarium_component::shortcuts`; Files retains the focused save handler.
- [File/backend boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md)
- [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [surface.rs](src/surface.rs) | Opaque retained owner, open/restore requests, canonical resources, capture, locale and event sink | [File/workspace boundaries](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [client.rs](src/client.rs), [ports.rs](src/ports.rs) | Policy/job/draft delivery ports and directory-service adapter; synchronous calls stay memory-only where specified | [File authority](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [navigator.rs](src/navigator.rs), [watch](src/navigator/watch.rs), [model](src/navigator/model.rs), [projection](src/navigator/projection.rs), [icons](src/navigator/icons.rs) | Lazy expansion, active-only native invalidations, loading/error rows, request fencing, runtime Atom Material icons and toolkit-facing tree projection | [Workspace file ownership](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [editor.rs](src/editor.rs), [wake](src/wake.rs) | One retained toolkit buffer, policy outcomes, shared editor/watch completion wake and editor rendering | [Retained editor binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [batch](src/editor/batch.rs), [save.rs](src/save.rs) | All-resource UI capture preflight and neutral focused-save action | [File/draft policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [language](src/editor/language.rs), [search](src/editor/search.rs) | Compact applied-language choice and search controls over the retained editor | [Language/search preservation](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [image](src/editor/image.rs) | Generation-fenced background raster decoding, readonly fit-to-panel display and intrinsic metadata | [File authority](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [preview](src/editor/preview.rs) | Draft-bound preview requests and off-thread Mermaid rasterization | [Markdown preview navigation](../../docs/spec/ui/markdown-rendering-contract.md#markdown-file-preview-navigation) |
| [host.rs](src/host.rs), [panel.rs](src/panel.rs) | File codec, registration, exact close settlement, Dock tab icon/title and thin Dock view | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [copy.rs](src/copy.rs) | Typed localized Files copy without replacing retained views | [I18n keys](../../docs/spec/ui/i18n-key-contract.md) |
| [commit inspection](src/git/diff.rs), [alignment](src/git/diff/alignment.rs), [sides](src/git/diff/sides.rs), [tree](src/git/diff/tree.rs), [registration](src/git/host.rs) | Default scoped Dock pages and optional native windows; original Files icons, aligned Before/After sources, shared scrolling, original-source/patch Copy and close/cancel fencing | [Commit inspection](../../docs/plans/git-files-ui/README.md#commit-inspection) |
| [git.rs](src/git.rs), [jobs port](src/git/port.rs), [projection](src/git/model.rs), [change list](src/git/changes.rs), [title context](src/git/context.rs) | Separate retained Git tab (status/log/branches, stage/unstage, disabled Commit); original Files tree gains contrast-tested green/yellow/red file and ancestor-folder name colors; folders use the most frequent descendant operation (ties: red, yellow, green) | [Git adapter scope](../../docs/plans/git-files-ui/README.md) |

Commit pages reuse the same full OID in the original Dock scope, bounded at eight
pages per workspace host; secondary native windows reuse commits with a separate
four-window limit per Git pane. Saved commit entries restore unavailable rather
than reconstructing live repository authority. Alignment and text measurement
run on the background executor; blank alignment cells never alter source Copy.
Each selected comparison retains two `ui-syntax` owners over complete original
sources, with independent old/new filename detection, foreground-only syntax on
diff backgrounds and existing app resource/theme refresh. Selection or accepted
close releases both parsers. The commit tree shares the Git drawer's half-rem
indentation, compact row typography and original Files icons.

The Files tree and its Dock tabs use [Atom Material Icons](resources/atom-material-icons/README.md)
with upstream filename/extension/folder associations, open/closed folder artwork
and light/dark variants. The themed artwork plus its `index.json` are generated
per machine into a git-ignored `theme/` directory and loaded at runtime, so the
repository tracks only a seven-icon `core/` fallback instead of ~2150 SVGs.
Full-color SVG rendering preserves the original artwork instead of tinting it;
tree rows and tab titles share one bounded process-wide cache of parsed SVGs and
density-specific rasters, and a cache hit performs no file I/O. Loaded
empty folders toggle their own open/closed glyph; they never add an “Empty folder”
child or change sibling geometry. Kit 0.7 infers branches from child count, so the
navigator narrowly bridges pointer and left/right disclosure for loaded-empty
leaves. Stock Tree still owns selection, focus, virtualization and nonempty
branches; the inner empty-folder row exposes an expansion button because the
stock outer leaf has no expanded accessibility property. No dependency patch is
used. Loading, failed listings and unsupported filenames retain real status rows.

## Active project structure monitoring

Desktop supplies `WorkspaceService::with_root` and `with_watch` from the exact
acquired workspace's canonical project service. A workspace UUID is not a path;
Desktop resolves `WorkspaceDefinition.project_id` to the project root (not the
session directory, process cwd, or a separately inferred Git worktree).
`FilesSurface::new_inactive` constructs candidates without a native subscription or
initial directory listing. AppView activates only the published selection and suspends retained residents.
Suspension cancels UI jobs and drops the watcher but keeps rows, disclosure and
editors. Resume reconciles cached expanded branches to cover the inactive gap.
Teardown and entity release also drop subscriptions; weak tasks never retain a
closed tree. Root replacement uses a fresh request generation/model. A changed
binding root is refused/cancelled rather than reusing a resident's old authority;
startup reopening constructs a new surface. `rebind_navigator` is only for listing
adapters sharing the original editor policy, not silently retargeting open editors.

The native adapter coalesces structural events off-thread (80 ms fixed window,
256 directory mailbox entries before cached-branch invalidation). Publication
posts one coalesced asynchronous wake: idle monitoring has **no polling timer,
filesystem I/O, tree scan, Backend query or redraw**. Shell's effective Files
visibility gates listing and projection independently of selected-only monitoring;
hiding Files or choosing Subagents keeps the watcher and accumulates one bounded
dirty batch. Resume reconciles the hidden interval. Listing remains on the
background executor with at most two dispatched requests and preserves unchanged
cached child nodes, expansion and selection by path. A model projection revision
ignores metadata/request-token-only changes, so unchanged structure does not
rebuild TreeItems or submit a new toolkit projection. Events arriving
while a listing is in flight merge into one bounded follow-up pass rather than
restarting physical I/O. Removed or renamed
selected paths clear selection; rename does not pretend to preserve inode identity.
Collapsed branches become lazy again; only expanded branches are reread.
Reopening a cached branch revalidates its previously unwatched interval while
retaining usable rows, including loaded-empty directory disclosure. Canonical
native events also invalidate cached contained-symlink aliases. Existing listing
sort/order, filename handling, containment and filtering are unchanged.

Errors appear inline with localized recovery copy. Backend registration retries are
bounded (three retries); there is no full-project polling fallback. Switch away
and back to retry after exhaustion. Native cleanup is asynchronous, not a UI join;
callbacks are immediately revoked. macOS FSEvents/Windows use a recursive root
subscription; Linux/BSD register only root and expanded ancestor-current
directories, with O(expanded-directory-count) registrations and OS watch limits.
There is no recursive user-space walk of collapsed subtrees. Contained symlink
interest resolves to a deduplicated canonical target; escaping targets are denied.
New registrations publish a reconciliation barrier after installation to cover
the first-listing race. Hostile
path substitution can race native pathname subscription, but notifications never
grant read authority: every listing still passes the pinned-root policy. Native
OS/platform event delivery can coalesce/overflow; overflow reconciles cached
branches. This is a structural tree monitor, not an editor-content reload service.

## Follow a change

[ui-app](../ui-app/README.md) binds the original policy/factory and file-opening
host; [ui-workspace](../ui-workspace/README.md) owns placement. Keep tree and
surface request identity separate from canonical backend resource admission.
[Backend](../backend/README.md) owns actual file services and persistence.

Highlighting continues into [ui-syntax](../ui-syntax/README.md); shared text, preview
anchors and source Copy continue into [ui-text](../ui-text/README.md). Language choices use
[shared components](../ui-component/README.md), while shared geometry/fonts come from
[ui-theme](../ui-theme/README.md) under the [style contract](../../docs/spec/ui/ui-style-system.md).

## Tests and scoped checks

- [Navigator model](src/navigator/model/tests.rs) and
  [retained tree controls](src/navigator/tests.rs):
  expansion, stale replies, refresh, pause/rebind/teardown/entity release and
  idle-I/O controls. [Structure-watch controls](src/navigator/tests/structure_watch.rs)
  cover hidden deferral, zero idle polls, no-op projection, scoped subscriptions
  and bounded listing dispatch. A held **real background dispatch** completion exercises
  stale root adoption; Desktop's [real-event integration](../../apps/octarium-desktop/tests/file_tree_watch.rs)
  covers filesystem create/delete/rename, new deep directory registration,
  inactive gaps, root rebind and close through the production adapter.
- [Surface controls](src/surface/tests/controls.rs) and
  [canonical controls](src/surface/tests/controls/canonical.rs):
  alias reuse, original open/close requests, real typing, save and conflicts.
- [Batch controls](src/editor/batch/tests/controls.rs),
  [delivery/status tests](src/client/tests.rs) and
  [wake tests](src/wake/tests.rs): capture,
  operation provenance, failure presentation and nonspinning completion.
- [Preview tests](src/editor/preview/tests.rs) cover
  Mermaid output and retirement; retained preview toggles live in surface controls.
- [Host tests](src/host/tests.rs) cover codec and close mapping.
  Cross-feature switching/preferences need the application tests routed by its page.

The [root README](../../README.md) controls verification policy:

```sh
cargo check -p octarium-ui-files --all-targets --locked --offline
cargo test -p octarium-ui-files --lib --locked --offline -- --test-threads=1
```

## Delivery status

The [active file integration plan](../../docs/plans/10-12-file-preview-git/implement.md)
keeps parent acceptance open. Preview's administrative archive preserves partial
Markdown/Mermaid delivery and remaining acceptance; it is not full preview/native
acceptance. [Git tracking](../../docs/plans/10-12-git-readonly-tracking/implement.md)
is historical planning context; the implemented retained inspector and captured
commit pages are tracked in the [Git GUI plan](../../docs/plans/git-files-ui/README.md).
This does not establish completion of the original preview plan. Syntax binding
also retains its own bounded evidence. Read current source/tests rather than old
plan commands naming the former catch-all UI package.

Logging diagnosis observes policy-owned `admitted_io_count` (unknown for adapters
without this evidence),never infers zero or performs file I/O for collection.
Concrete Desktop counts queued physical requests until their results are observed.
