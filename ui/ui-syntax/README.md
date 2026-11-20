# ui-syntax — syntax resources and neutral incremental parsing

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-syntax` owns validated syntax/theme resources, incremental
parsing, the one syntax service and the NSH editor highlighter: a UTF-8 source
type with LF byte offsets, color-independent scopes, line checkpoints,
worker-owned parser state and cancelable replies. It holds no editor surface of
its own. Domain stores neutral IDs; backend admits and persists language/theme
preferences.

Read here for bundled or imported grammars/themes, failed reloads, resource
diagnostics, binding fences, or the highlighter NSH editors use.

- [Manifest](Cargo.toml): `syntect`, `octarium-sync` for registry lock recovery, and `nsh-base` for `editor` only
- [Facade](src/lib.rs): `bundled`, `editor`, `highlight`, `parsing`, `preview`, `registry`, `service`
- [Syntax-resource binding contract](../../docs/spec/ui/syntax-resource-binding-contract.md)
- [File presentation](../../docs/spec/ui/file-presentation-contract.md): highlighting is normal source behavior, not a Preview mode
- [Resource provenance and supported format](../../assets/syntax/README.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [build.rs](build.rs), [bundled.rs](src/bundled.rs), [resources](../../assets/syntax) | Automatically discovered embedded grammar/theme closure, upstream source and licenses | [Resource provenance](../../assets/syntax/README.md) |
| [registry.rs](src/registry.rs) | Accepted resource state: independent syntax/theme revisions, candidate acceptance and the cheap thread-safe handle | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [registry/catalog.rs](src/registry/catalog.rs) | Accepted `Snapshot` and the catalog types consumers read: language detection hints, theme selection, status/diagnostics | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [registry/build.rs](src/registry/build.rs) | Linking/validation of accepted grammar definitions and theme building from the bundled baseline plus user sources | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [registry/io.rs](src/registry/io.rs) | Bounded resource reads, directory discovery and atomic import of one user resource file | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [parsing.rs](src/parsing.rs) | Neutral UTF-8 source, color-independent scopes, line checkpoints and cancelable worker-owned parsing | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [highlight.rs](src/highlight.rs) | Toolkit-neutral theme projection of accepted scopes: a theme change repaints without another parse | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [preview.rs](src/preview.rs) | Retained sample binding and light/dark theme projection, with exact source and missing-theme diagnostics; ui-settings owns visibility and native rendering | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service.rs](src/service.rs) | `SyntaxService` facade: the shared worker handle and admission budgets (binding/source/receipt quotas), catalog/status/diagnostic reads and open/reload/import. One owner of the accepted registry and every parser checkpoint, on its own worker; resource receipts become `Unknown` on abnormal worker exit | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/acceptance.rs](src/service/acceptance.rs) | Source/grammar identity, accepted values (`AcceptedHighlight`, `ScopeView`, `ParseUpdate`) and the fences that reject stale worker updates | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/binding.rs](src/service/binding.rs) | `SyntaxBinding`: revision allocation, retained-update poll/settle, the worker-lost terminal and the accept/paint gate; publishes only for the newest attempted edit revision, its incarnation, canonical language and accepted grammar allocation | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/catalog.rs](src/service/catalog.rs) | `CatalogSnapshot`/`CatalogRead`/`SyntaxAppearance`: accepted catalog readers and theme projection of accepted scopes without a new parse | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/mailbox.rs](src/service/mailbox.rs) | Worker-to-service mailbox: bounded receipts and diagnostics, bootstrap error and catalog publication | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/admission.rs](src/service/admission.rs) | `SyntaxAdmissionError` plus the binding/source leases that bound admission and their reservation functions | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service/worker.rs](src/service/worker.rs) | The one worker: registry bootstrap, catalog publication, reload/import receipts and the parse scheduler over every live binding | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [editor.rs](src/editor.rs) | NSH `EditorHighlighter` over a binding: submits the editor's exact text, reports accepted scopes as NSH token kinds, one clear-token state machine for every "no current scopes" state; never parses on the engine thread. `register` re-registers only on a grammar-generation change | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |

Bundled resources start with accepted empty imported-source fingerprints. A
missing or empty resource directory therefore does not rebuild the same bundled
syntax/theme allocations during bootstrap. Discovery, real source changes,
validation failures and recovery still use the normal reload path.

Both were moved from the client (`nsh/controller/syntax.rs`, `nsh/ui/syntax.rs`)
on 2026-11-11 without behaviour changes. Consumers: the client App starts one
`SyntaxService` over its `syntax-resources` directory and injects it into the
`ui-files` editor pane, which follows the accepted catalog, calls
`editor::register` once per grammar generation (NSH editors and diff views of
this engine then highlight through it) and uses `CatalogSnapshot::detect` to
label each internal Code preview projection. The client also shares this worker
with Settings for real theme catalogs, reload/native import receipts and two
accepted-scope previews. `CatalogSnapshot::theme_background` supplies the canvas
paired with the selected token palette. Preview bindings exist only while the
Syntax category is visible and theme-only changes reproject without a new parse.
NSH 0.5.0 exposes category token colors for its retained editable source, not an
arbitrary theme-palette hook; selected `.tmTheme` colors on that normal source
surface remain open. Settings preview coverage does not establish native editor
palette or platform acceptance. Work is tracked as
[UI-FIL-02/06 and UI-SET-04](../../docs/plans/11-06-nsh-ui-migration/ui-development-backlog.md#files).

## Removed with the GPUI renderer (2026-11-09)

The retained editor adapter (`editor::EditorSyntax`, `SyntaxAppearance`,
`SyntaxDispatch`, `SyntaxReply`, the parser reply gate), the readonly code cache
(`readonly::ReadonlySyntax`, `set_readonly_resources`, `ForegroundHighlights`) and
the app resource service (`SyntaxResources`, `ResourceChanged`) were deleted with
the renderer, together with their GPUI tests. Their invariants remain binding for
any replacement adapter and are recorded in the
[migration records](../../docs/plans/11-06-nsh-ui-migration/history/records.md); in short:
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

The binding contract separates current NSH boundaries from historical GPUI
adapters and bounded controls; neither establishes complete language-task/native
acceptance. The
[archived parent plan](../../../.archive/10-12-file-preview-git/implement.md) records the
historical language-child delivery reference with missing archive evidence.
This index does not reconstruct that evidence or turn the source into a broader
acceptance claim. Resource provenance also limits format/grammar compatibility;
file presence does not imply support for every Sublime/VS Code extension.
