# ui-files — toolkit-neutral Files behaviour

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-files` owns what a Files surface *decides*, not how it paints: the
lazy tree model and its projection, the workspace and directory ports, the git
port, the file policy and draft protocol, and the localized tree copy. It takes
no UI framework dependency and holds no panel, editor, preview or diff view.

Read here for file-open deduplication, stale results, draft capture/retirement,
close and editor status transitions, the tree's watch set or tree copy.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `client`, `copy`, `git`, `navigator`, `ports`
- [File/backend boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md)
- [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [navigator/model.rs](src/navigator/model.rs) | Lazy tree nodes, expansion/currentness, load requests, error states, projection revision and the watch-directory set (no filesystem enumeration) | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [navigator/projection.rs](src/navigator/projection.rs) | Ordered visible rows and the projection-model trait a renderer implements | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [client.rs](src/client.rs) | File policy, job factory, draft store/restore/retirement, editor status/effects and close state; no I/O of its own | [Draft and delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [ports.rs](src/ports.rs) | Workspace service (`list_dir`, `watch`), node and error values, directory-watch trait | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [git/port.rs](src/git/port.rs) | Read-only git observation port consumed by a Files surface | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [copy.rs](src/copy.rs) | Localized tree copy by `MessageId`; English and per-locale bindings | [Typed i18n](../../docs/spec/ui/i18n-key-contract.md) |

## Removed with the GPUI renderer (2026-11-09)

The navigator view, canonical editor surface, Markdown/Mermaid preview, git
changes/details/diff views, image tabs, the panel registry (`FilePanel`,
`FilesSurface`, `FileSeed`/`FilesSeed`, `FilesEvent*`), save-key installation and
the wake helper were deleted with the renderer (about 16k lines, including their
GPUI tests). The attachments' invariants stay binding for a replacement surface
and are recorded in the [migration records](../../docs/plans/11-06-nsh-ui-migration/records.md).
Short version: one canonical buffer per file with revision-checked saves,
canonical-alias dedup before binding, save-in-flight edits never overwrite a
newer buffer, draft payloads are committed before acknowledgement, close waits on
persistence, git symbols are `A/M/D/R/C/T/U/?/·`, and syntax never replaces diff
backgrounds, alignment or original-source copy.

Two follow-ups this removal exposed, both recorded rather than silently patched:
`FilePolicyFactory::image_loader` returned `octarium_ui_text::image::ImageLoader`,
which the NSH migration had already removed (the hook is gone; a new surface
supplies its own verified reader), and the git symbol table plus tree artwork
(`resources/atom-material-icons/`, still on disk) now have no code consumer.

## Tests and scoped checks

```sh
cargo ck -p octarium-ui-files
cargo nextest run -p octarium-ui-files --lib
cargo clippy -p octarium-ui-files --all-targets -- -D warnings
```

## Delivery status

The neutral core is compiled and tested. The client's compiled
[`nsh/controller/files.rs`](../../apps/octarium-client/src/nsh/controller/files.rs)
now consumes the original tree/projection through its already-acquired remote
file service on a dedicated actor. It provides read-only directory loading,
disclosure and manual refresh. The current
[`ui/files/panel.rs`](../../apps/octarium-client/src/nsh/ui/files/panel.rs) consumes
that projection reactively inside the existing Modern pane, displaying loading and
admission errors and dispatching exact scope/path controls. Its mounted Core
regression is not native OS acceptance. File activation now opens the separate
workspace-owned [`controller/editor.rs`](../../apps/octarium-client/src/nsh/controller/editor.rs)
and [`ui/editor.rs`](../../apps/octarium-client/src/nsh/ui/editor.rs): a text-editor
recovery slice reusing FileResource saves/conflicts and scoped draft persistence,
not a session composer or a restored GPUI renderer. Native preview, image
decoding, watching and git remain outside this slice. The
[archived file/preview plan](../../.archive/10-12-file-preview-git/implement.md)
records the historical delivery reference.
