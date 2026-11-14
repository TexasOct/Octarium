# Typed i18n keys and catalog tests

[UI contracts](README.md) · [Spec index](../README.md)

## Scope and trigger

Apply this contract when adding or removing application-owned message keys,
editing `crates/i18n/locales/en-US.ftl` or
`crates/i18n/locales/zh-CN.ftl`, changing message variables,
or maintaining catalog validation. The key registry lives in
`crates/i18n/src/message.rs`; Fluent loading and fallback live in
`crates/i18n/src/catalog.rs`.

Keep UI, Pi, extension, file, and protocol ownership boundaries unchanged.
External content is a verbatim value, never a translation lookup key.

Application-owned keys describe their feature and behavior. Reuse an existing
key when its meaning and arguments match; equal wording alone does not establish
equal meaning. Do not prefix keys with a toolkit, visual style or migration wave.
User-facing copy names sessions, terminals, files, tabs and panes rather than
internal resource identities or backend ownership.

## Signatures and declaration source

One variants-only `messages!` invocation generates the `MessageId` enum and both APIs:

```rust
pub const ALL: &'static [Self];
pub const fn key(self) -> &'static str;
```

Lookup takes a typed key:

```rust
pub fn tr(
    &mut self,
    locale: SupportedLocale,
    id: MessageId,
    args: &[(&'static str, UiValue)],
) -> String;
```

The `I18n` facade supplies its current locale. `UiText::Message` retains
`MessageId` and owned arguments for delayed formatting. Keep existing public
signatures and stable FTL identifiers. Do not maintain `ALL` separately or
derive translation keys from source text or runtime values.

## Resource and argument contracts

- Rust variants use ASCII PascalCase identifiers containing only letters and
  digits and starting with an uppercase letter. Const evaluation derives
  lowercase kebab-case static key bytes, preserving acronym runs and digits
  (`FileFilenameNotUtf8` becomes `file-filename-not-utf8`). Invalid identifiers
  fail const evaluation. Key lookup uses safe UTF-8 conversion without allocation.
- Registry values and key strings are unique, and the registry is nonempty.
- Each shipping locale's complete top-level message-ID set equals the
  registry. Compare actual sets, not counts or only the two locales.
- Message IDs have a usable value. An attribute-only entry does not satisfy
  the value-based lookup API. Helper terms do not count as message IDs.
- Duplicate message and term IDs fail before set construction or resource
  overriding can hide them.
- Corresponding locale messages use the same variable-name set. Walk select
  selectors, every variant, nested placeables, and function arguments.
- Reference expressions require supported variable traversal or an explicit
  unsupported-reference failure. Never skip those expressions silently.
- Smoke fixtures explicitly define a typed value for each variable name and
  give each message only its own arguments. Unknown fixture names fail.
- Production and tests consume the same embedded FTL bytes. Tests parse and
  format each locale directly, while production retains its tolerant fallback.

Name Fluent AST types through a direct dev dependency on
`fluent-syntax = "=0.12.0"`, matching the current lockfile. A transitive
dependency is insufficient for direct imports. Preserve runtime dependency
pins and existing dev dependencies.

## Validation and error matrix

| Condition | Required test failure |
| --- | --- |
| Missing or undeclared message | Locale and sorted missing/extra IDs |
| Duplicate registry key | Key identifying the alias collision |
| Duplicate message or term | Locale and duplicate identifier |
| FTL parse error or junk | Locale and parser diagnostics/source spans |
| Attribute-only message | Locale and key with missing value |
| Locale variable-name mismatch | Key and both variable sets |
| Unknown fixture variable | Key and argument name |
| Unsupported message/term reference | Locale, key, and reference identity |
| Fluent formatting error or blank result | Locale, key, and fixture case |

Reject `FluentResource::try_new` errors even when they contain a partial
resource. Check `FluentBundle::add_resource` errors; do not use overriding
loads to make contract tests pass. `format_pattern` collects errors separately
from its returned text, so a returned string alone is not proof of success.

## Good, base, and bad cases

Base: the existing `LocaleEnglish` declaration derives `locale-english`, has a
value in both locale resources and formats without arguments.

Good: a new key is declared once, both locale resources contain the same
message ID and variables, and any new variable gets an explicit typed fixture.

Bad: Chinese omits a registered key and the test calls runtime `tr`, which
falls back to English. That test cannot establish Chinese catalog coverage.

## Required tests and extension procedure

Registry unit tests belong next to the macro. Strict resource checks and
their in-memory negative fixtures belong in the normal test child module
`crates/i18n/src/catalog/tests/contract.rs`. They run through ordinary
`cargo test -p octarium-i18n`
without GUI startup, ignored tests, or a custom test feature.

Assert exact locale/registry sets, duplicate and syntax failures, value
presence, variable agreement, and direct formatting with numeric cases
0, 1, and 2. Include a missing Chinese key with a valid English counterpart,
variables appearing only in a nested/select branch, and blank/error output.
Keep separate exact count/time/byte/plural tests, fallback diagnostics, and
verbatim-preservation tests.

To add a message:

1. Add the PascalCase `Variant` to the existing macro invocation; its derived
   kebab-case key must match the intended Fluent ID and remain unique.
2. Add its value to both FTL files, with matching variables.
3. Define typed fixtures for new variable names and semantic assertions for
   new formatting behavior.
4. Use the enum variant at call sites.
5. Run `cargo test -p octarium-i18n --lib catalog --locked --offline -- --test-threads=1`, then the full workspace gates in [Directory Structure](../architecture/directory-structure.md).

Removal deletes the declaration and both locale entries together. Rust checks
remaining variant references; catalog tests check stale translation entries.
When adding a direct dependency, refresh the member's local package record in
the root lockfile
before running checks with `--locked`; do not upgrade resolved crates.

These tests establish catalog completeness and sampled message formatting.
They do not prove translation quality, every UI literal's migration, every
call site's argument correctness, or all possible Fluent branch behavior.

## Wrong and correct coverage checks

Wrong: compare catalog lengths, compare only the locale sets, format through
fallback, accept partial parse results, or pass every known variable to every
message.

Correct: compare each locale's exact message-ID set to the registry, reject
structural errors before deduplication, and format that locale's own messages
directly with per-message fixture arguments and checked Fluent errors.
