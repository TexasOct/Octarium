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
| [navigator/projection.rs](src/navigator/projection.rs) | Ordered visible rows and the projection-model trait | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [ports.rs](src/ports.rs) | `WorkspaceService` (`list_dir`, `watch`), node and error values, the `DirectoryWatch` trait — the tree's I/O seam | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [browser.rs](src/browser.rs) | `FileBrowser`: one directory actor per observation over a `WorkspaceService`; disclosure, manual refresh, watch invalidation, the request fence and `FilesScope`/`FilesView`/`FilesIntent` | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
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
of reparenting it or copying its text. `DocumentAdmission` receives both the
logical document key and its exact Editor; native callbacks recheck registered
actor identity, current placement and acknowledged activation. A replacement
actor cannot inherit a marked transaction or an unacknowledged edit: the old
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
remain independent. A bounded set of Catppuccin Icons folder and file-type SVGs
(Latte for light, Mocha for dark, MIT notice in `resources/catppuccin-icons/`)
serves folders (closed/open) and files (Rust, TOML, Markdown, JSON, JavaScript,
TypeScript, Python, YAML, shell, HTML, CSS). Symlink/loading/error/unsupported-name
precedence is preserved; unknown names use the Catppuccin fallback. No Git ignored/modified coloring is
inferred from filenames, and no full generated icon-theme loader is restored.

Tree content is retained behind an equality boundary containing the full
`FilesScope` and tree. Composition-only and unrelated app publications compare
borrowed content without cloning or flattening rows again; real tree/source
changes publish a new owned snapshot. Flattening copies only each row's own
fields, not its descendants. Composition, selection and action admission remain
live reads of the current model, so retaining content cannot authorize a stale
row or refresh action. Equal-content comparisons still traverse the tree; this
is not a revision/pointer shortcut or a claim of zero-cost model publication.

Refresh is one pane-level ellipsis menu with only the workspace root action,
not per-directory entries or a row action column. Tab focuses the trigger;
Return/Space/Down opens the menu, and Return refreshes the whole expanded tree.
Admission revalidates the exact root scope and key, connection and composition state.
Normal updates still use daemon-owned filesystem observation consumed through
WatchOpen/WatchPoll; manual refresh is only a fallback. Folder-chain compaction
is deliberately not simulated: each ancestor currently owns a distinct key,
expanded state and intent, which a joined label alone cannot preserve. These
are NSH content changes, not a GPUI renderer dependency.

### Read-only Git pane

[`view/git.rs`](src/view/git.rs) exposes `git_panel_localized(model, admit,
blocked, visible, copy)` for the window's reactive
`ReadSignal<Rc<RefCell<I18n>>>`. The English-only compatibility wrapper was
removed once its last caller migrated. The pane retains the reader's scope,
generation and immutable commit/file fences.

[`view/git/status.rs`](src/view/git/status.rs) projects conflicts, unstaged and
staged paths independently (a path may belong to both non-conflict groups),
sorted by original Git bytes. Counts include all rows; at most 200 rows per group
are displayed. Directory and filename presentation never becomes a file target.
The pane shows only Observe, commit-change and commit-diff controls, never Git
write actions. Retained observations are marked stale on read failure. Because
`GitView.error` is untyped, failed repository discovery is described cautiously;
it cannot conclusively distinguish a non-repository from unsupported Git.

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
  The git symbol table still has no code consumer. Four original Atom core
  glyphs in `resources/atom-material-icons/` serve link and status rows; folder
  and file rows and the dock's file tab draw the Catppuccin artwork in
  `resources/catppuccin-icons/` (Latte or Mocha by appearance). The historical
  full theme association loader remains retired.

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
[ledger](../../.archive/nsh-client-ui-boundary/README.md) records what moved and
which seam replaced which transport call. The source surface is not yet highlighted; registered syntax resources do not
close that gap. The normal highlighted-source surface, Markdown-only rendered
mode switch, per-document syntax binding, authorized preview links/images and
the App-owned Cmd-S shortcut remain tracked in
[UI-FIL-01–06](../../docs/plans/11-06-nsh-ui-migration/ui-development-backlog.md#files).
Syntax highlighting must be available in the normal code surface, not only an
optional preview. The
[archived file/preview plan](../../.archive/10-12-file-preview-git/implement.md)
records the historical delivery reference.
