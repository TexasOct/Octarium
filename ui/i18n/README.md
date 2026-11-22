# octarium-i18n

[Core index](../../docs/code-index/core/README.md)

GPUI-free application localization, typed message keys and locale-sensitive
display formatting. Read this crate when adding UI copy, changing arguments or
catalog coverage, adjusting fallback diagnostics or formatting dates/counts.
External Pi, extension and file text stays owned by its producer.

Message keys describe feature behavior. Reuse an existing key when its meaning
and arguments match, and keep migration or visual-style names out of the
registry. The registry groups keys by feature; both catalogs contain the same
set of identifiers and variables.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-i18n`; domain, Fluent, language ID and time dependencies; Fluent syntax dev dependency |
| [src/lib.rs](src/lib.rs) | I18n facade: active locale, deferred text rendering, diagnostics and format helpers |
| [Typed key contract](../../docs/spec/ui/i18n-key-contract.md) | Authority for registry, catalogs, variables and strict coverage checks |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [message](src/message.rs) | Single variants-only registry generating MessageId/key lookup, owned UiText and typed argument values | [Typed key declarations](../../docs/spec/ui/i18n-key-contract.md) |
| [message/key](src/message/key.rs) | Private const PascalCase-to-kebab-case conversion used by registry expansion | [Key derivation](../../docs/spec/ui/i18n-key-contract.md) |
| [catalog](src/catalog.rs) | Embedded Fluent resources, active-to-English fallback and delayed rendering | [Resource/argument contract](../../docs/spec/ui/i18n-key-contract.md) |
| [en-US catalog](locales/en-US.ftl), [zh-CN catalog](locales/zh-CN.ftl) | Shipping bytes consumed by both production and strict catalog tests | [Exact registry coverage](../../docs/spec/ui/i18n-key-contract.md) |
| [format](src/format.rs) | Absolute/relative time, bytes, counts, countdowns and injectable timezone source | [Locale/display behavior](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [diagnostics](src/diagnostics.rs) | Sanitized/deduplicated catalog and timezone fallback diagnostics | [Typed key/fallback boundary](../../docs/spec/ui/i18n-key-contract.md) |

The facade owns its resolved locale; [domain locale values](../domain/src/settings/locale.rs)
define identities. [Client preference injection](../../apps/octarium-client/src/nsh/app/preferences.rs)
and the [Settings preference owner](../ui/ui-settings/README.md) resolve and supply
client locale preferences before presentation. Fluent formatting is separate from external
message content and runtime selection policy.

## Resource ownership

Shipping English and Chinese `FluentResource` values are parsed once per process
and shared as immutable `Arc`s. Each `Catalog` still owns its bundles, formatter
memoizers and diagnostics; each `I18n` owns its locale. The cache does not merge
mutable formatters or window locale authorities across threads. Parse-failure
flags are replayed into each catalog’s own diagnostics, whose logger is captured
at catalog construction. The two shipping resources live until process exit;
custom test resources remain isolated.

## Tests and scoped checks

| Entry | What to inspect |
| --- | --- |
| [message tests](src/message/tests.rs) | Registry/key derivation and typed deferred-text behavior |
| [catalog tests root](src/catalog/tests.rs) | Declares strict contract and tolerant-rendering test children |
| [catalog contract](src/catalog/tests/contract.rs) | Exact locale/registry sets, variables, duplicates, syntax/value failures and direct formatting without fallback |
| [catalog rendering](src/catalog/tests/rendering.rs) | Production rendering/fallback and verbatim behavior |
| [format tests](src/format/tests.rs) | Deterministic locale/time/count/byte cases and timezone fallback |
| [private test support](src/test_support.rs) | Crate-local fixtures, kept outside the public facade |

The [root README](../../README.md) is command authority. Package-scoped forms:

```sh
cargo check -p octarium-i18n --all-targets --locked --offline
cargo clippy -p octarium-i18n --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-i18n --all-targets --locked --offline -- --test-threads=1
```

The key contract's focused route is
`cargo test -p octarium-i18n --lib catalog --locked --offline -- --test-threads=1`.
Use the root README for formatting and combined gates; offline checks need the
locked dependency cache and require no GUI startup for this crate.

## Related owners and evidence limits

[Domain](../domain/README.md) owns locale preference values;
[UI Settings](../ui/ui-settings/README.md) and the client own preference resolution
and client-document persistence, not the execution Backend. The
[client preference contract](../../docs/spec/workspace/client-preference-persistence-contract.md)
and [live-locale contract](../../docs/spec/sessions/session-stream-controls-contract.md)
route changes that extend beyond catalog presentation.

The typed registry and strict catalog test source are current. Existing checks
target completeness and sampled formatting; they do not certify translation
quality, every caller's arguments, every Fluent branch or migration of every UI
literal. This index records test entrypoints, not fresh test execution or native
language-switch acceptance. Follow [test organization](../../docs/spec/engineering/testing-guidelines.md)
when adding or moving fixtures.

## Explicit diagnostic injection

`diagnostics::install_logger` replaces only the optional clone captured by future
`Diagnostics::default`/`Catalog::new`, before catalog load. Existing instances
retain their handle; `None` disables future capture without initializing anything.
Tests use `Diagnostics::with_logger` for isolation. Entries/per-instance dedup
remain intact. The owner inventory emits finite locale/kind and opaque key refs,
never rendered arguments/Fluent errors. Recurrent notices are advisory-bounded;
no stderr fallback or hidden environment/logger initialization exists.
