# Internationalization design

## Summary

Add an application-owned localization service to the existing GPUI window.
The service owns the resolved locale, embedded Fluent catalogs, fallback, and
locale-sensitive formatting. `AppView` owns the service and rerenders the same
window when the user changes language.

Pi sessions, runtime processes, protocol payloads, workspace data, and
conversation projections remain locale-neutral. The implementation translates
only application chrome and application-authored diagnostics.

This task delivers the design only. Product-code changes, dependencies, and
locale resources belong to a separate follow-up implementation task.

## Architecture

```text
Operating-system locales ----+
                              |
UiMetadata.locale_override ---+--> resolve SupportedLocale
                                      |
                                      v
                              I18n service in AppView
                              |  primary Fluent bundle
                              |  en-US fallback bundle
                              |  locale formatters
                              |  diagnostics
                                      |
              +-----------------------+-----------------------+
              |                       |                       |
       GPUI render text         cached placeholders    persisted preference
              |
       cx.notify() rerender

Pi RPC / session JSONL / extension payloads / workspace files
              |
        typed domain state
              |
     verbatim values passed as arguments, never translated
```

## Module and resource layout

Keep the first implementation consistent with the repository's flat module
layout:

```text
src/
  i18n.rs
  app.rs
  domain.rs
  persistence.rs
  main.rs
locales/
  en-US.ftl
  zh-CN.ftl
```

`src/i18n.rs` owns:

- `SupportedLocale`
- operating-system locale normalization and resolution
- `MessageId` and the catalog key list
- owned `UiText` and `UiValue` types for delayed formatting
- Fluent resource loading and fallback
- relative time, absolute timestamp, count, byte-size, and duration formatting
- development diagnostics for missing keys and formatting failures

`main.rs` only registers the module. It must not own locale state.

## Dependency contract

The follow-up implementation declares these direct dependencies:

```toml
fluent-bundle = "0.16.0"
unic-langid = "0.9.6"
sys-locale = "0.3.2"
jiff = "0.2.35"
```

Use Jiff's default features so `std`, system timezone detection, and supported
platform timezone data remain available. Do not rely on transitive copies from
GPUI Kit or another dependency. `fluent-bundle` stays on the GPUI thread; the
design does not require its concurrent bundle variant.

## Locale model

```rust
enum SupportedLocale {
    EnUs,
    ZhCn,
}

struct I18n {
    locale: SupportedLocale,
    // active bundle, stable English fallback, cached formatting state,
    // and deduplicated diagnostics
}
```

`SupportedLocale` is the only locale type used by rendering code. Raw strings
are accepted only at persistence and operating-system boundaries.

### Startup resolution

Resolve the locale in this order:

1. A valid `UiMetadata.locale_override` value.
2. The first compatible operating-system locale reported by `sys-locale`.
3. `en-US`.

Normalize underscores to hyphens and compare case-insensitively. Compatibility
is deliberately narrow:

- `en`, `en-US`, and other `en-*` variants resolve to `en-US`.
- `zh`, `zh-CN`, `zh-SG`, and `zh-Hans*` resolve to `zh-CN`.
- `zh-TW`, `zh-HK`, `zh-MO`, and `zh-Hant*` do not map to Simplified Chinese;
  they fall through to the next preference or `en-US`.
- Malformed and unsupported values do not fail startup.

The language selector exposes `System default`, English (United States), and
Simplified Chinese as direct choices. An explicit locale continues to override
operating-system changes. Choosing `System default` clears
`locale_override`, resolves the current ordered operating-system preferences
again, and immediately applies the result.

## Persistence contract

Add this field to top-level `UiMetadata`:

```rust
#[serde(default)]
locale_override: Option<String>,
```

The persisted value is either `"en-US"`, `"zh-CN"`, or absent. Absence means
`System default`, not `en-US`. Keep metadata version 1 because the field is
optional and older binaries ignore unknown JSON fields. A strict enum is not
used at the serialization boundary because an unknown future locale must not
reset unrelated panel, session-order, or workspace preferences.

`resolved_locale` is runtime state and is never persisted. Locale writes use
the existing atomic `UiMetadataStore` path. They never read or modify Pi session
JSONL.

If persistence fails after a selection, the open window still switches locale
and shows a localized recovery banner containing the verbatim error detail.
The next launch resolves locale from the last successfully written metadata.

## Message contract

### Stable identifiers

FTL keys use semantic kebab-case identifiers, not English source text:

```text
session-action-new
session-action-archive
runtime-state-running
conversation-phase-streaming
workspace-preview-too-large
queue-message-count
```

`MessageId` gives Rust call sites a typed key and exposes an `ALL` list for
catalog validation. Renaming English copy does not rename the identifier.

The inventory uses dotted logical names for readability. Map them explicitly to
PascalCase Rust variants and kebab-case FTL keys. For example,
`workspace.preview.too_large` becomes `MessageId::WorkspacePreviewTooLarge`
and `workspace-preview-too-large`. Do not derive keys from arbitrary strings.

### Delayed formatting

Application-authored state must not store already translated strings. Replace
mixed fields such as `banner: Option<String>`, application diagnostics, and
activity labels with an owned representation:

```rust
enum UiText {
    Message {
        id: MessageId,
        args: Vec<(&'static str, UiValue)>,
    },
    Verbatim(String),
}

enum UiValue {
    Text(String),
    Integer(i64),
    Unsigned(u64),
    Decimal(f64),
}
```

The exact container may change during implementation, but it must own its
arguments and defer Fluent formatting until render. External values use
`UiText::Verbatim` or `UiValue::Text` inside a localized wrapper. They are never
looked up as message identifiers.

Domain and protocol types expose semantic states, not localized labels.
Presentation adapters map `RuntimeState`, conversation phase, activity state,
standard role, preview state, and application error kind to `MessageId`.

### Whole messages

Each translatable sentence is one message. Do not concatenate translated nouns,
verbs, punctuation, or unit fragments. Translator comments identify arguments
that contain paths, command names, extension text, or operating-system errors
and must remain unchanged.

Example:

```ftl
workspace-read-failed = Could not read { $path }: { $reason }
queue-message-count = { $count ->
    [one] 1 queued message
   *[other] { $count } queued messages
}
```

The Chinese catalog owns complete equivalents rather than sharing fragments.

## Resource loading and fallback

Embed both FTL files with `include_str!`; there is no runtime file lookup or
remote catalog delivery.

For each requested message:

1. Format from the active-locale bundle.
2. If the key is absent or formatting fails, format the same key from the
   `en-US` bundle.
3. If both fail, return the semantic message identifier and record a diagnostic.

Resource parse and bundle-add errors are captured as diagnostics. A malformed
non-English resource falls back to English without aborting application startup.
An English catalog failure still returns message identifiers rather than
panicking or producing empty text.

Debug and test builds report each unique locale/key failure once and expose
diagnostics to tests. Catalog contract tests require every `MessageId` to exist
and format in both shipping catalogs, so runtime fallback is resilience rather
than a way to ship incomplete translations.

## Locale-sensitive formatting

All formatting lives behind `I18n`; render code does not choose date patterns,
plural forms, precision, or unit labels.

### Relative time

Compute signed whole seconds from `now` and use these exact buckets:

| Absolute difference | Display |
| --- | --- |
| `0..=9` seconds | localized "just now" |
| `10..=59` seconds | whole seconds |
| `60..=3_599` seconds | floor to whole minutes |
| `3_600..=86_399` seconds | floor to whole hours |
| `86_400..=604_799` seconds | floor to whole days |
| `>=604_800` seconds | absolute local timestamp |

Past values use localized "ago" messages. Future values beyond the just-now
window use localized "in ..." messages through six days, then an absolute
timestamp. Pass the numeric value to Fluent. English uses plural variants;
Chinese uses a single grammatical form.

### Absolute timestamps

Convert `SystemTime` to the operating system's local offset when available,
falling back to UTC when it is not. Use explicit locale patterns:

- `en-US`: zero-padded month/day/year and 12-hour time with AM/PM, for example
  `09/21/2026, 4:30 PM`
- `zh-CN`: zero-padded year/month/day and 24-hour time, for example
  `2026/09/21 16:30`

The exact Jiff `strftime` patterns are:

- `en-US`: `%m/%d/%Y, %-I:%M %p`
- `zh-CN`: `%Y/%m/%d %H:%M`

When local offset discovery fails, append a localized `UTC` indicator so the
fallback is not mistaken for local time. The exact outputs are
`09/21/2026, 4:30 PM (UTC)` for `en-US` and
`2026/09/21 16:30（UTC）` for `zh-CN`. The wrapper is a complete Fluent
message, not punctuation appended by render code.

Use this Jiff boundary inside `i18n.rs`:

1. Convert `SystemTime` with `jiff::Timestamp::try_from`.
2. Resolve `jiff::tz::TimeZone::try_system`, falling back to
   `jiff::tz::TimeZone::UTC` on error and recording a diagnostic.
3. Convert with `Timestamp::to_zoned`.
4. Format through `Zoned::strftime` using the selected locale's fixed pattern.

An out-of-range `SystemTime` also returns a localized unavailable timestamp
rather than panicking.

### Counts and plurals

Pass numeric values to Fluent selectors. Never branch on `count == 1` in GPUI
render code. Message-specific plural rules remain in FTL.

### Byte sizes

Use binary thresholds:

- `0..=1_023`: exact integer bytes
- `1_024..=1_048_575`: KiB
- `1_048_576..=1_073_741_823`: MiB
- `>=1_073_741_824`: GiB

For KiB and larger, use positive half-up rounding to the nearest tenth. Given
byte count `N` and unit divisor `D`, compute the displayed tenths as
`(u128::from(N) * 10 + u128::from(D) / 2) / u128::from(D)`. Render the integer
and one decimal digit, then remove a trailing `.0`. This avoids overflow at
`u64::MAX` and fixes half-value behavior. Boundary examples include:

- `1_023` bytes -> `1,023 B`
- `1_024` bytes -> `1 KiB`
- `1_279` bytes -> `1.2 KiB`
- `1_280` bytes -> `1.3 KiB` (exact half rounds up)
- `1_536` bytes -> `1.5 KiB`
- `1_048_576` bytes -> `1 MiB`

The formatter returns a complete localized message; unit text is not appended
by the caller. Values beyond one GiB continue in GiB because TiB is outside the
approved first-release unit set.

### Durations

Timeout countdowns remain whole seconds at every length. A positive fractional
remainder rounds up so the UI does not display zero before expiry. Fluent owns
the singular/plural sentence. Extension-supplied timeout values remain numeric
data; only the surrounding application chrome is translated.

The first release uses explicit, tested rules for `en-US` and `zh-CN`. ICU4X
is deferred because its broader CLDR data is unnecessary for two known locales.
The `I18n` API is the replacement boundary if more locales require it later.

## Live language switching

### Selector placement and behavior

Add a compact top toolbar above the existing three-panel layout so the language
control remains reachable when either side panel is hidden. A globe icon opens
a menu with these rows in this order:

1. `System default`
2. `English (United States)`
3. `简体中文`

The active preference has a checkmark. When `System default` is selected, the
checkmark stays on that row even though the resolved display locale is English
or Chinese. The globe button has a localized tooltip and accessibility label.
The menu uses native language names so each choice remains identifiable in
either interface locale.

The locale action performs five operations on the existing `AppView`:

1. Resolve and replace the active `I18n` state.
2. Store the selected explicit locale, or clear `UiMetadata.locale_override`
   for `System default`, and request an atomic save.
3. Refresh cached application-owned placeholders in `InputState` and
   `TextareaState` through their setter APIs.
4. Leave extension-provided placeholders and prefills unchanged.
5. Call `cx.notify()`.

It must not call `AppView::new`, `open_app`, `ensure_runtime`, or replace the
`RuntimeSupervisor`. The following objects and values retain identity:

- Pi child processes and runtime routing
- conversation projections and streaming blocks
- selected session and workspace path
- composer drafts, queue mode, and input entities
- explicit conversation `ScrollHandle`, panel dimensions, disclosure state,
  and expanded blocks
- pending extension interactions and background notifications

### Scroll-position contract

The locked GPUI stack is `gpui-kit 0.6.4` with `gpui-pre 0.3.5`. The current
`.overflow_y_scrollbar()` call uses keyed window state and normally retains its
pixel offset across consecutive `cx.notify()` frames. That state is private and
depends on a stable source location, so the follow-up implementation makes the
contract explicit:

```rust
struct AppView {
    // Existing fields...
    conversation_scroll: ScrollHandle,
}

let timeline = div()
    .id("conversation-timeline")
    .overflow_y_scroll()
    .track_scroll(&self.conversation_scroll)
    .vertical_scrollbar(&self.conversation_scroll);
```

`ScrollHandle::clone` shares the underlying offset state. The locale transition
must not replace `conversation_scroll`. This preserves the current pane's raw
pixel offset through rerender. GPUI may clamp an offset when translated content
becomes shorter or the viewport becomes larger; clamping is correct and avoids
blank space.

Translation can change row heights, so the same pixel offset may put a
different line at the top. Preserving the same message or content block as a
semantic anchor is explicitly out of scope. The design also retains the
current pane-level behavior rather than adding independent per-session scroll
positions.

For automated verification, enable GPUI Kit's `test-support` feature in test
builds and use `#[gpui_kit::test]`, `TestWindowExt::scroll`, rendered frames,
and `ScrollHandle::offset()`. Assert exact offset equality when both layouts
allow it and assert documented clamping when the translated layout is shorter.
The locked API evidence and test shape are recorded in
`research/gpui-scroll.md`.

The current 80 ms background poll already triggers periodic redraw while work
is active. Relative time and timeout values can remain stale while the app is
otherwise idle; a dedicated low-frequency clock is deferred unless manual
verification shows this is confusing.

## Translation boundary inventory

`research/string-inventory.md` and `research/string-inventory-addendum.md` are
the authoritative row-by-row planning inventory for the hashes recorded in
`research/source-snapshot.md`. Their union contains 166 surfaces: 117
application-owned or mixed rows and 49 external, protocol, internal, or test
rows. Each row records its source, ownership, logical message identifier or
keep-verbatim reason, dynamic arguments, and test gap. Re-scan before migration
if any source hash changes.

| Area | Translate | Keep verbatim |
| --- | --- | --- |
| Application shell | titles, actions, tooltips, placeholders, accessibility labels | session names, workspace names |
| Top toolbar | language button, menu labels, selected-state accessibility text | none |
| Session sidebar | runtime labels, archive state, empty states, relative time wrapper | user-defined session name |
| Conversation | standard role labels, thinking/tool/image chrome, empty and unknown wrappers | message text, thinking, tool name/input/output, raw payload |
| Activity | application activity kinds and states, queue counts | extension status text, command text, Pi error detail |
| Extension requests | Confirm/Decline/Submit/Cancel and ownership/expiry chrome | title, prompt, options, placeholder, prefill |
| Workspace | headings, actions, preview states, size/date labels | paths, file names, content, OS error detail |
| Recovery | application-authored explanation and available action | underlying Pi, filesystem, JSON, or OS detail |

## Migration map

| File | Required change |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Declare Fluent, locale identifier, `sys-locale`, and any directly used time dependency. |
| `src/main.rs` | Register the i18n module without adding global mutable locale state. |
| `src/i18n.rs` | Add locale, catalog, fallback, delayed text, formatter, and diagnostics APIs. |
| `locales/*.ftl` | Add complete English and Simplified Chinese catalogs. |
| `src/persistence.rs` | Add tolerant locale override persistence and compatibility tests. |
| `src/domain.rs` | Remove display-English ownership; separate localizable application text from verbatim external text. |
| `src/pi/protocol.rs` | Keep raw/custom payloads unchanged; move standard role presentation to i18n adapters. |
| `src/pi/activity.rs` | Localize built-in kind and fallback labels while preserving extension descriptions, commands, paths, errors, IDs, and status tokens. |
| `src/pi/session_entry.rs` | Preserve historical entry types, fields, names, summaries, provider/model values, custom data, and unknown raw entries. |
| `src/pi/runtime.rs`, `src/pi/session_index.rs`, `src/workspace.rs` | Preserve structured causes or verbatim details so `app.rs` can add localized wrappers. |
| `src/theme.rs` | Localize appearance and preset display labels while keeping theme registry names and serialized identifiers stable. |
| `src/app.rs` | Migrate every inventory surface, add the selector, and implement state-preserving locale switching. |

## Testing strategy

### `src/i18n.rs`

- resolution priority and locale normalization table
- `System default` clears the override and re-resolves current OS preferences
- explicit protection against mapping Traditional Chinese to `zh-CN`
- catalog parsing and complete `MessageId` coverage
- active-locale missing-key fallback to English
- malformed-resource behavior without panic
- named interpolation that preserves paths and error details byte-for-byte
- English plural and Chinese count messages
- relative time, future time, absolute time, bytes, and duration fixtures
- stable fallback when both catalogs fail

### `src/persistence.rs`

- version 1 metadata without locale still loads
- unsupported locale does not reset unrelated metadata
- explicit locale round-trips through atomic save/load
- saving locale does not create or modify a Pi session JSONL fixture

### `src/domain.rs` and `src/pi/protocol.rs`

- application messages retain semantic identifiers and owned arguments
- Pi, extension, unknown, and raw values remain verbatim
- unused helpers such as `NormalizedMessage::plain_text` cannot become a future
  unlocalized export or accessibility path

### `src/theme.rs` and application entry

- appearance mode and preset display labels resolve through `MessageId`
- theme registry names, author metadata, JSON keys, and persisted identifiers
  remain stable
- the window receives an explicit localized application title

### `src/app.rs`

- the top language menu remains reachable with either side panel hidden and
  reports the selected preference independently from the resolved locale
- changing locale preserves selected session, draft, queue mode, workspace,
  expanded state, and runtime supervisor identity
- an application-owned `ScrollHandle` retains pixel offset through locale
  rerender and clamps only when the new layout requires it
- cached application placeholders update
- extension placeholders and pending requests remain unchanged

Use direct model tests to complement the GPUI Kit `test-support` render tests;
they do not replace rendered-frame verification of scroll retention. Do not
invent unsupported GPUI test helpers.

## Failure handling and observability

- Unsupported persisted or operating-system locales resolve safely and produce
  a development diagnostic.
- Missing and malformed resources never panic during startup or render.
- Formatting failures fall back without swallowing the message identifier.
- Persistence failures do not undo the in-memory locale change.
- Diagnostics deduplicate by locale, key, and failure kind to avoid render-loop
  log spam.
- No diagnostic logs user conversation content, file contents, tool results, or
  other external values.

## Rollback

Rollback is limited to the i18n module, resources, `AppView` presentation
adapters, and the optional metadata field. No migration touches Pi RPC JSON,
session JSONL, workspace files, or reducer state.

Keeping metadata version 1 makes the field harmless to an older build. Restore
English literals and remove the i18n dependencies if rollback is necessary;
the older binary will ignore `locale_override`.

## Trade-offs and deferred work

- A small explicit formatter is easier to audit for two locales, but each new
  locale increases manual date and unit-format work. Reassess ICU4X before a
  third locale or any locale with materially different numeric rules.
- Jiff adds timezone data and code size, but it provides a sound cross-platform
  system-timezone boundary and historical daylight-saving conversion. Record
  the release-build size delta during the follow-up implementation.
- Runtime catalog loading and translation updates are out of scope because
  resources ship with the binary.
- Right-to-left layout, pseudo-localization, translator tooling, and remote
  translation delivery are deferred.
- A dedicated clock-driven rerender for idle relative times and countdowns is
  deferred and should be reconsidered after manual UX testing.
- Semantic scroll anchoring and independent per-session scroll positions are
  deferred. The first release preserves the current pane's pixel offset only.
