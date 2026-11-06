# ui-syntax — resources, parsing and retained highlighting

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-syntax` owns validated syntax/theme resources, worker-local Syntect
parsing, the retained editor highlight adapter and its application resource
service. Domain stores neutral IDs; backend admits and persists preferences.

Read here for bundled or imported grammars/themes, failed reloads, incremental
parsing, stale completion rejection or recoloring without changing editor text.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): registry/parsing modules and
  selected editor/resource-service exports.
- [Syntax-resource binding contract](../../docs/spec/ui/syntax-resource-binding-contract.md)
- [Resource provenance and supported format](resources/syntax/README.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [build.rs](build.rs), [bundled.rs](src/bundled.rs), [resources](resources/syntax) | Automatically discovered embedded grammar/theme closure, upstream source and licenses | [Resource provenance](resources/syntax/README.md) |
| [registry.rs](src/registry.rs) | Resource catalogs/diagnostics, bounded discovery/import, candidate validation and independent accepted revisions | [Resource acceptance](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [readonly.rs](src/readonly.rs) | Owner-scoped code scopes and foreground-only ranges for Markdown and captured Git sources; existing app resource binding, no I/O | [Readonly cache below](#readonly-code-cache) |
| [parsing.rs](src/parsing.rs) | Color-independent scopes, line checkpoints and cancelable worker-owned parsing | [Source/revision binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [editor.rs](src/editor.rs), [adapter](src/editor/adapter.rs) | Per-buffer factory, parser work/replies, theme refresh, production dispatch and owner/revision guards | [Retained editor contract](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [service](src/editor/service.rs) | App-scoped resource I/O, coalesced import/reload, automatic scans and change events | [Resource service](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [reply_gate](src/editor/adapter/reply_gate.rs) | Test-only matched parser reply/mailbox control and cancellation cleanup | [Deterministic delayed-reply evidence](../../docs/spec/ui/syntax-resource-binding-contract.md) |

The production adapter's dispatch/reply seam is distinct from the `cfg(test)`
reply gate. Refreshing a binding does not transfer source-text or undo ownership
away from its existing editor entity.

## Follow a change

[ui-files](../ui-files/README.md) binds canonical buffers and language choices;
[ui-settings](../ui-settings/README.md) supplies resource controls and theme selectors.
[ui-app](../ui-app/README.md) composes the resource directory/service and
application preference delivery. [Backend](../backend/README.md) owns validated
canonical language patches and shared preference writing.

Syntect grammar resources are not Mermaid rendering. [ui-files](../ui-files/README.md)
owns diagram jobs; [ui-text](../ui-text/README.md) consumes prepared preview capability.
Every `.sublime-syntax` in `resources/syntax/grammars/` and `.tmTheme` in
`resources/syntax/themes/` is discovered at build time and embedded automatically;
there is no hand-maintained allowlist. Add the upstream dependency closure and
license/provenance alongside each new resource. `resources/syntax/fixtures/`
is excluded: its invalid GraphQL definition is test-only. Diff is bundled.
See the provenance README for stable filename-based theme IDs and format limits.

## Tests and scoped checks

- [Engine/resource tests](src/tests.rs), [bundled samples](src/tests/bundled.rs)
  and [generated manifest tests](src/bundled/tests.rs): full asset discovery,
  language detection, exact Unicode ranges, real theme palettes, import/reload
  failure/recovery, checkpoints and stale candidates.
- [Editor/service tests](src/editor/tests.rs): real
  resource refresh, retained editor/undo/selection and delayed produced replies.
- [Adapter tests](src/editor/adapter/tests.rs) cover
  stale, closed and replacement owners.
- [Reply-gate tests](src/editor/adapter/reply_gate/tests.rs)
  cover actual disconnection, canceled await ownership and parser-thread release.
- For settings import actions, canonical aliases and actual workspace release,
  use the settings/Files/application pages; adapter-local tests are narrower.

The [root README](../../README.md) owns verification commands and prerequisites:

```sh
cargo check -p octarium-ui-syntax --all-targets --locked --offline
cargo test -p octarium-ui-syntax --lib --locked --offline -- --test-threads=1
```

## Readonly code cache

`set_readonly_resources` publishes the existing application resource service's
registry and independent light/dark theme selections. `ReadonlySyntax` is retained
per mounted code leaf or selected Git source side. `highlight_file` detects a
file's canonical language from its lexical path and first line using that same
published registry; it performs no file I/O. Git parses each complete original
Before/After source, then projects foreground ranges into visible aligned rows.
Syntax never replaces diff backgrounds, alignment or original-source Copy. Its parse key is exact UTF-8 source, canonical language,
accepted syntax allocation and revision; the selected theme allocation owns
palette invalidation. Theme-only changes remap scopes without parsing or changing
fonts. Pending, unknown, absent and failed parses return no color overrides.
Parser checkpoints are constructed/reused/dropped on their worker thread; only
`ScopeDocument` crosses the channel. Generation plus key/asset checks reject
superseded results. Dropping a leaf cancels its task/generation and disconnects
its worker; it owns no global content cache. Plain/unknown output also releases
the worker, so a de-highlighted leaf cannot retain parser checkpoints for its
former document; re-entering a language restarts the worker and reparses.
Delivery follows the retained
editor's nonblocking channel/timer await, not render-frame polling or resource I/O.

## Delivery status

The binding contract documents implemented boundaries and bounded controls, not
complete language-task/native acceptance. The
[active parent plan](../../docs/plans/10-12-file-preview-git/implement.md) records the
historical language-child delivery reference with missing archive evidence.
This index does not reconstruct that evidence or turn the source into a broader
acceptance claim. Resource provenance also limits format/grammar compatibility;
file presence does not imply support for every Sublime/VS Code extension.
