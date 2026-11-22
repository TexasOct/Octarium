# ui-files — the Files feature

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-files` owns the Files feature end to end: the lazy tree model and
its directory actor, the workspace-retained canonical file editor, the read-only
Git reader, and their NSH panes. Transport stays out: the client adapts its
acquired workspace lane to the seams below in `apps/octarium-client/src/ipc/`
(`files/tree.rs`, `files/source.rs`, `git/service.rs`), so no Wire value, path
or failure encoding appears here.

Read here for file-open deduplication, stale results, draft restore/retirement,
close and editor status transitions, the tree's watch set, Git read fences or
tree copy.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `browser`, `copy`, `editor`, `git`, `navigator`, `ports`, `view`
- [File/backend boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md)
- [File presentation](../../docs/spec/ui/file-presentation-contract.md): normal highlighted source versus optional rendered Markdown
- [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [navigator/model.rs](src/navigator/model.rs) | Lazy tree nodes, expansion/currentness, load requests, error states, projection revision and the watch-directory set (no filesystem enumeration) | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [navigator/projection.rs](src/navigator/projection.rs), [navigator/sorting.rs](src/navigator/sorting.rs) | Filtered, deterministically sorted visible rows and the projection-model trait | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [ports.rs](src/ports.rs) | `WorkspaceService` (`list_dir`, `watch`), node and error values, the `DirectoryWatch` trait — the tree's I/O seam | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [browser.rs](src/browser.rs) | `FileBrowser`: one projection actor per Files observation; applies daemon directory replacements through `DirectoryReplica`, owns disclosure and refresh tokens, and publishes `FilesView` | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [editor.rs](src/editor.rs), [editor/](src/editor/) | `Editor`: retained canonical buffers per workspace, one `store::FileResource` per `Document`, ordered draft writer, edits applied before close retirement. [`editor/source.rs`](src/editor/source.rs) is the source I/O seam (`SourceFiles`: resolve/load/save/stat); [`editor/access.rs`](src/editor/access.rs) restores a draft before asking for source text | [Draft and delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [git/port.rs](src/git/port.rs), [git/reader.rs](src/git/reader.rs) | The `GitService`/`GitJob`/`GitReadJob` seam and `GitReader`: one latest read, prepared on the caller (memory only), run on its executor, validated against scope, repository authority and revision | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [view.rs](src/view.rs), [view/](src/view/) | NSH panes: `files` (tree), `editor` (current source/preview, Save/Check disk/Close/conflict/recreate) and `git` (status, history, commit files, diff). They read the App model through `FilesModel` on the App's own signal and receive open/navigation and admission as closures. The editor registers the injected `ui-syntax` service's accepted grammars once per generation and labels internal Code projections; this does not yet highlight the editable source input | [UI contracts](../../docs/spec/ui/README.md), [syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [copy.rs](src/copy.rs) | Localized tree copy by `MessageId`; English and per-locale bindings | [Typed i18n](../../docs/spec/ui/i18n-key-contract.md) |

### Modern file tabs and inspector body

[`view/editor.rs`](src/view/editor.rs) re-exports the shell-integrated seams from
[`view/editor/body.rs`](src/view/editor/body.rs):

```rust,ignore
pub fn editor_body(
    current: Current,
    syntax: Option<SyntaxService>,
    visible: Memo<bool>,
    composing: Signal<bool>,
    copy: ReadSignal<Rc<RefCell<I18n>>>,
) -> impl IntoElement;
pub fn editor_tab_label(current: Current) -> Memo<Option<FileTabLabel>>;
// FileTabLabel: Clone + PartialEq + Eq + Debug
// public fields: name: String, directory: String, dirty: bool
```

The caller owns PaneHeader, pane identity and visibility. `editor_body` adds no
nested card, title or document-tab strip. Source/Preview controls are offered
only for Markdown documents (`.md` or `.markdown`, case-insensitive), whose
rendered view uses the same local pending text as the retained source input.
Ordinary code, plain text and other files open directly in the source input;
syntax detection does not authorize an extra Code Preview mode. The compact
header carries language, UTF-8 and source/preview status on the left, with Save,
Check disk and the Markdown mode toggle on the right. Metadata truncates before
the actions lose space; there is no bottom footer. Save, Check disk and the tab's
Close affordance remain available without a mode switch.
Normal highlighted source editing is still an implementation gap on NSH 0.5.
The Markdown switch shares the existing document custody,
edit acknowledgements, composition guard and action admission; mode changes do
not replace the input. Documents retain `(workspace, file, incarnation)` keys.
The tab-label seam projects the active canonical document and samples the same
actor seam as the existing panel; its memo changes only with the projected label.

`files_panel` remains an InspectorBody with keyed, retained tree commands.
Disclosure uses the native expanded accessibility state, and current-file
selection is optional through the defaulted `FilesModel::active_file` seam.
The composition/current-scope fences apply both to enabled state and admission.

The source surface remains a plain multiline input on NSH 0.5, not an NSH
`Editor`: no decorative, unsynchronized gutter is fabricated here. Internal
Plain/Code projection helpers remain internal compatibility code, not offered
as user-facing preview modes; Code Preview is not a substitute for normal
highlighted editing. The retained source input uses the
shared Modern 12.9pt/25.155pt metric. The client mounts
`document_hosts` from [`view/editor/hosts.rs`](src/view/editor/hosts.rs): one
permanently keyed input per `(Editor identity, workspace, file, incarnation)`,
sharing the same canonical Editor Actor and pending edit acknowledgements. Actor
identity is part of native custody because document incarnation counters are
actor-local. The caller positions that host by its resource placement instead
of reparenting it or copying its text. The window supplies `DocumentScope` only
for the selected placement and its current registered Editor. The host binds
its exact Editor and document key, and compares its last observed scope with
that window scope and the actor's live scope and activation on callbacks. Text
edits recheck editability and identity at mailbox admission, without changing
how an already-admitted edit settles. A replacement actor cannot inherit a
marked transaction or an unacknowledged edit: the old
host remains with its original actor until its own composition and ACK fences
clear, and rejects further edits once no longer registered. Unavailable editor
enumeration preserves retained rows; it does not mean those documents closed. `editor_body`
remains the single-active-document compatibility entry point. The superseded
`editor_panel` entry point is removed. Source/preview/input tests are not native
visual, undo, selection or IME acceptance. Composition custody uses an owner-liveness lease rather than reading
an already-disposed signal during cleanup: an old document owner cannot clear
the new document's pin, and hiding a retained document does not retire the lease.

The Files tree uses compact 24.5pt rows, 13pt/20pt monospace labels, 14pt
artwork and exactly one 14pt guide slot per ancestor, using the shared
`files_tree_row` and `files_tree_guides` recipes. The public-panel headless
regression sums mounted ancestry, so outer plus inner double indentation cannot
hide behind an isolated-row test. The workspace root is not displayed; its children
start at depth zero. The original root key remains available for whole-tree refresh.
Folders use closed/open artwork without a separate disclosure arrow. Empty folders
only change their artwork and expanded accessibility state, adding no child row.
Adjacent expanded rows continue the subtle current-theme guides.
Selected + hover/pressed retain the selected fill; focus and disabled states
remain independent. The tree and dock file tabs share the original
[Catppuccin pack](../../assets/icons/catppuccin/README.md) for files and folders
(Latte in light mode, Mocha in dark mode). The build embeds both complete sets
and the upstream associations for filenames, compound extensions and named
folders. Unmatched entries use generic Catppuccin icons. Symlink and status
rows keep precedence and use Tabler; warnings and errors keep semantic theme
colors. The view neither infers Git state nor reads project-local icon themes.

Tree content is retained behind an equality boundary containing the full
`FilesScope` and tree. Composition-only and unrelated app publications compare
borrowed content without cloning or flattening rows again; real tree/source
changes publish a new owned snapshot. Flattening copies only each row's own
fields, not its descendants. Composition, selection and action admission remain
live reads of the current model, so retaining content cannot authorize a stale
row or refresh action. Equal-content comparisons still traverse the tree; this
is not a revision/pointer shortcut or a claim of zero-cost model publication.

The pane-level toolbar is one horizontally scrollable row, in this order: sort
field (Name/Type/Modified), direction, New file, New folder, Show hidden, Refresh.
Its controls use foreground or icon feedback, with visible keyboard focus.
Sort choices use icon-and-label radio items.
New file and New folder mount a naming input inside the tree. The toolbar uses
its selection (or the root); a row context menu uses the exact clicked row.
Creation targets a folder's children or a file's lexical siblings. Stale targets
never fall back to root. Folder creation is capability-gated; safe publication
also requires the daemon's private stage and the destination on the same filesystem.
The App owns entry authority and original mutation receipts independently of tree updates.

The production tree negotiates `files.tree_stream.v2`: one stream per acquired
workspace observation. The daemon pushes the first listing, then entry upserts
and removals for subscribed directories. The client applies them to its local
directory replica before reconciling the tree. Older peers use v1 directory
replacements; directories beyond the v2 baseline budget use pushed snapshots.
Expansion, collapse, and explicit refresh adjust interest; sorting and filtering
are local. No client WatchPoll or List request drives the tree. Old interest
identities are ignored, and a lost stream requires a fresh subscription via
Refresh rather than falling back to polling.

A disclosure command wakes the client runtime. The tree projection in turn
wakes the window when it publishes, rather than waiting for the next UI timer.
On a first expansion the tree can show loading before the listing arrives.
Reopening a loaded folder shows its cached children while the daemon supplies
a fresh snapshot for the new interest.

Resource menus freeze the exact scope, entry key, lexical path, kind and symlink
status when opened. Context opening does not activate, select or expand its row.
New file, New folder, Open, folder Refresh, and Copy absolute/relative path
use the captured entry, revalidating it before applying the action. The header uses the activated selection or
an explicit hidden root when nothing was selected; a stale selection never
falls back to root. Relative root copies as `.`. Absolute copy uses the typed
workspace root, never its display label or a canonical editor referent; missing
or non-UTF-8 roots are unavailable rather than replacement-encoded. Clipboard
dispatch is not an OS success acknowledgement. Rename, Copy resource and Paste are omitted until backed by real operations.

Each opening retains its original popup witness after the lazy occlusion guard
mounts. IME, disconnect or a competing overlay cancels it, including an overlay
acquired and released in one reactive batch. A pending Open notification alone
is not a missing-authority failure; enabled actions still require the committed
sole-owner witness. Mounted regressions pump real framework events and tasks,
not synthesized lifecycle notifications. Native focus and OS clipboard
acceptance remain separate gates.

`settings::file_tree::FileTreePreferences` defaults to Name ascending with dotfiles
shown. Sorting is per directory, directory-first in both directions; Type uses
the case-insensitive final extension, Modified leaves unknown times last in both
directions, and name/path ties are deterministic. Filtering preserves retained
keys, expansion, cache and watches; it neither closes editors nor changes IO
authority. Modified-only updates invalidate a Modified projection.

The client waits for validated `LocalStateHandle` hydration before the first
tree projection and submits narrow preferences on the existing sole writer.
Refused preference admission does not change the tree. Admitted choices coalesce
into an absolute actor-owned value, independently of its disclosure queue; rapid
clicks compose against current desired state, not a stale UI projection. This
is not a durable-save receipt. Preference errors remain separate from tree and
admission errors and reach the window notification policy even after hydration. Folder-chain compaction
is deliberately not simulated: each ancestor currently owns a distinct key,
expanded state and intent, which a joined label alone cannot preserve. These
are NSH content changes, not a GPUI renderer dependency.

### Read-only Git pane

[`view/git.rs`](src/view/git.rs) contributes `GitDrawerPage` through `GIT_DRAWER`.
The window injects its published model, exact Git intent admission, composition
and visibility, and reactive locale. The pane retains the reader's scope,
generation and immutable commit/file fences.

[`view/git/status.rs`](src/view/git/status.rs) projects conflicts, unstaged and
staged paths independently (a path may belong to both non-conflict groups),
sorted by original Git bytes. Counts include all rows; at most 200 rows per group
are displayed. Directory and filename presentation never becomes a file target.
The pane shows only Observe, commit-change and commit-diff controls, never Git
write actions. Retained observations are marked stale on read failure. Because
`GitView.error` is untyped, failed repository discovery is described cautiously;
it cannot conclusively distinguish a non-repository from unsupported Git.

### New file and original receipt

[`view/new_file.rs`](src/view/new_file.rs) renders the New File form and its
original receipt. The client owns placement, focus, operation tickets and
matching the receipt to the in-memory original.

## Boundaries that must not move

- Canonical alias de-duplication happens after resolve and before a buffer is
  created or bound; startup restore does not depend on a tree click, and a draft
  of a deleted source is still restored.
- `store::FileResource` stays the only load/save/conflict/recreate/close owner;
  save-in-flight edits are kept, a failed save never closes the buffer, and an
  admitted write runs exactly once even if the observation moves.
- A structure watch is not an editor content subscription: editor stat/reload
  stays behind Check disk. Watch failures stay visible across reads and refresh;
  no transport failure reopens a watch.
- The App owns opening a file (it navigates to the editor page and refuses
  during composition); the editor pane reads "the selected workspace's editor"
  through an injected closure and never sees the connection.

## Retired

- The idle `client::{FilePolicy, FilePolicyFactory}` adapter family (jobs,
  tickets, effects, draft-store traits) had no production consumer and was
  deleted on 2026-11-11; it is recoverable from `c4c3f018:crates/ui-files/src/client.rs`.
  Do not reintroduce a facade around `Document`.
- The GPUI navigator view, editor, preview, Git views, image tabs and panel
  registry were deleted with the renderer (2026-11-09); their invariants are in
  the [migration records](../../docs/plans/11-06-nsh-ui-migration/history/records.md).
  The historical full theme association loader remains retired.

## Tests and scoped checks

```sh
cargo ck -p octarium-ui-files
cargo nextest run -p octarium-ui-files --lib
cargo clippy -p octarium-ui-files --all-targets -- -D warnings
```

Unit tests cover the tree model, the browser actor's fences and refusals, the
editor's restore/save/conflict/close paths over a scripted executor, and the
mounted tree and editor panes on NSH's approximate text engine. They do not
establish real daemon I/O, native IME/focus or an OS window.

## Delivery status

Moved from the client on 2026-11-11 without behaviour changes; the
[ledger](../../../.archive/nsh-client-ui-boundary/README.md) records what moved and
which seam replaced which transport call. The source surface is not yet highlighted; registered syntax resources do not
close that gap. The normal highlighted-source surface, Markdown-only rendered
mode switch, per-document syntax binding, authorized preview links/images and
the App-owned Cmd-S shortcut remain tracked in
[UI-FIL-01–06](../../docs/plans/11-06-nsh-ui-migration/ui-development-backlog.md#files).
Syntax highlighting must be available in the normal code surface, not only an
optional preview. The
[archived file/preview plan](../../../.archive/10-12-file-preview-git/implement.md)
records the historical delivery reference.
