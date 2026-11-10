# ui-syntax — syntax resources and neutral incremental parsing

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-syntax` owns validated syntax/theme resources and toolkit-neutral
incremental parsing: a UTF-8 source type with LF byte offsets, color-independent
scopes, line checkpoints, worker-owned parser state and cancelable replies. It
takes no UI framework dependency and holds no editor surface. Domain stores
neutral IDs; backend admits and persists language/theme preferences.

Read here for bundled or imported grammars/themes, failed reloads, resource
diagnostics, or the parsing contract a new editor adapter must satisfy.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `bundled`, `parsing`, `registry`
- [Syntax-resource binding contract](../../docs/spec/ui/syntax-resource-binding-contract.md)
- [Resource provenance and supported format](resources/syntax/README.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [build.rs](build.rs), [bundled.rs](src/bundled.rs), [resources](resources/syntax) | Automatically discovered embedded grammar/theme closure, upstream source and licenses | [Resource provenance](resources/syntax/README.md) |
| [registry.rs](src/registry.rs) | Resource catalogs/diagnostics, bounded discovery/import, candidate validation and independent accepted revisions | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [parsing.rs](src/parsing.rs) | Neutral UTF-8 source, color-independent scopes, line checkpoints and cancelable worker-owned parsing | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |

## Removed with the GPUI renderer (2026-11-09)

The retained editor adapter (`editor::EditorSyntax`, `SyntaxAppearance`,
`SyntaxDispatch`, `SyntaxReply`, the parser reply gate), the readonly code cache
(`readonly::ReadonlySyntax`, `set_readonly_resources`, `ForegroundHighlights`) and
the app resource service (`SyntaxResources`, `ResourceChanged`) were deleted with
the renderer, together with their GPUI tests. Their invariants remain binding for
any replacement adapter and are recorded in the
[migration records](../../docs/plans/11-06-nsh-ui-migration/records.md); in short:
parse keys are exact source + canonical language + accepted syntax allocation and
revision, theme-only changes remap scopes without reparsing, checkpoints stay on
their worker thread with only `ScopeDocument` crossing the channel, superseded
results are rejected by generation and asset checks, and dropping a leaf cancels
its task and disconnects its worker without a global content cache.

## Tests and scoped checks

```sh
cargo ck -p octarium-ui-syntax
cargo nextest run -p octarium-ui-syntax --lib
cargo clippy -p octarium-ui-syntax --all-targets -- -D warnings
```

## Delivery status

The binding contract documents implemented boundaries and bounded controls, not
complete language-task/native acceptance. The
[archived parent plan](../../.archive/10-12-file-preview-git/implement.md) records the
historical language-child delivery reference with missing archive evidence.
This index does not reconstruct that evidence or turn the source into a broader
acceptance claim. Resource provenance also limits format/grammar compatibility;
file presence does not imply support for every Sublime/VS Code extension.
