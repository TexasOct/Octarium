# ui-files — retained navigator and file editors

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`minipi-ui-files` owns the lazy Files tree, canonical retained editor surfaces,
UI-side draft capture and file/preview presentation. Backend policy and injected
jobs retain containment, I/O admission, durable drafts and save authority.

Read here for file-open deduplication, stale results, editor lifetime, save/close
controls, language selection, search, readonly image tabs or Markdown/Mermaid previews.

- [Manifest](Cargo.toml)
- [Facade, exports and compatible save-key initialization](src/lib.rs): forwards registration to `minipi_component::shortcuts`; Files retains the focused save handler.
- [File/backend boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md)
- [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [surface.rs](src/surface.rs) | Opaque retained owner, open/restore requests, canonical resources, capture, locale and event sink | [File/workspace boundaries](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [client.rs](src/client.rs), [ports.rs](src/ports.rs) | Policy/job/draft delivery ports and directory-service adapter; synchronous calls stay memory-only where specified | [File authority](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [navigator.rs](src/navigator.rs), [model](src/navigator/model.rs), [projection](src/navigator/projection.rs), [icons](src/navigator/icons.rs) | Lazy expansion, loading/error rows, request invalidation, runtime Atom Material icons and toolkit-facing tree projection | [Workspace file ownership](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [editor.rs](src/editor.rs), [wake](src/editor/wake.rs) | One retained toolkit buffer, policy outcomes, completion wake and editor rendering | [Retained editor binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [batch](src/editor/batch.rs), [save.rs](src/save.rs) | All-resource UI capture preflight and neutral focused-save action | [File/draft policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [language](src/editor/language.rs), [search](src/editor/search.rs) | Compact applied-language choice and search controls over the retained editor | [Language/search preservation](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [image](src/editor/image.rs) | Generation-fenced background raster decoding, readonly fit-to-panel display and intrinsic metadata | [File authority](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [preview](src/editor/preview.rs) | Draft-bound preview requests and off-thread Mermaid rasterization | [Markdown preview navigation](../../docs/spec/ui/markdown-rendering-contract.md#markdown-file-preview-navigation) |
| [host.rs](src/host.rs), [panel.rs](src/panel.rs) | File codec, registration, exact close settlement, Dock tab icon/title and thin Dock view | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [copy.rs](src/copy.rs) | Typed localized Files copy without replacing retained views | [I18n keys](../../docs/spec/ui/i18n-key-contract.md) |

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
  expansion, stale replies, refresh and teardown.
- [Surface controls](src/surface/tests/controls.rs) and
  [canonical controls](src/surface/tests/controls/canonical.rs):
  alias reuse, original open/close requests, real typing, save and conflicts.
- [Batch controls](src/editor/batch/tests/controls.rs),
  [delivery/status tests](src/client/tests.rs) and
  [wake tests](src/editor/wake/tests.rs): capture,
  operation provenance, failure presentation and nonspinning completion.
- [Preview tests](src/editor/preview/tests.rs) cover
  Mermaid output and retirement; retained preview toggles live in surface controls.
- [Host tests](src/host/tests.rs) cover codec and close mapping.
  Cross-feature switching/preferences need the application tests routed by its page.

The [root README](../../README.md) controls verification policy:

```sh
cargo check -p minipi-ui-files --all-targets --locked --offline -j1
cargo test -p minipi-ui-files --lib --locked --offline -j1 -- --test-threads=1
```

## Delivery status

The [active file integration plan](../../docs/plans/10-12-file-preview-git/implement.md)
keeps parent acceptance open. Preview's administrative archive preserves partial
Markdown/Mermaid delivery and remaining acceptance; it is not full preview/native
acceptance. [Git tracking](../../docs/plans/10-12-git-readonly-tracking/implement.md)
remains a planning child, not an implemented module in this crate. Syntax binding
also retains its own bounded evidence. Read current source/tests rather than old
plan commands naming the former catch-all UI package.

Logging diagnosis observes policy-owned `admitted_io_count` (unknown for adapters
without this evidence),never infers zero or performs file I/O for collection.
Concrete Desktop counts queued physical requests until their results are observed.
