# ui-settings — retained preference controls

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-settings` owns renderer-neutral preference selection and late-load
merging. It emits typed preference changes; application composition owns native
controls, live fan-out and writes. The current facade compiles only this state
owner, not the historical GPUI settings dialog.

Read here for appearance, preset, fonts, language, syntax-theme/resource controls,
scoped Reset, category navigation, dialog reopening or retained syntax previews.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `SettingsState`, `SettingsPreferences`, `SettingsIntent`
  and `PreferenceChange`.
- [Settings dialog/UI contract](../../.archive/gpui-widget-kit/ui-module-guidelines-retired.md#settings-secondary-windows)
- [Activated preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md)

## Renderer-neutral interface and NSH consumer

`SettingsState`, `SettingsPreferences`, `SettingsIntent` and `PreferenceChange`
are always exported. A consumer starts with `SettingsState::default()`, reads
`preferences()`, submits `select(intent)` and handles its optional typed change.
`adopt(loaded)` overlays early explicit choices on a late validated snapshot,
including System/inherit/reset choices; rejected selections leave the snapshot
unchanged. `set_closing(true)` refuses selections, and `save_failed(error)` retains
save feedback in `error`. Adoption and selection do not perform I/O, acknowledge
durability or create a persistence writer.

The current package has no renderer feature or GPUI dependency; its production
closure contains the domain owner only. The former GPUI view code and tests were
removed during reference cleanup; NSH owns the settings page. They are not
compiled `SettingsPage`/`SettingsView` exports or a fallback product.

The real NSH App consumes this same state through
`apps/octarium-client/src/nsh/ui/settings/{selection,panel}.rs`, with worker
coordination in `nsh/controller/preferences.rs` and the existing IPC
preference-store bootstrap. The current appearance destination follows
[Modern preview](../../docs/previews/modern.html), the highest visual authority,
without replacing the retained workspace subtree.
System/Light/Dark choices apply through NSH's native color-scheme API. Validated
hydration merges early explicit choices, and only matching persisted revisions
clear unsaved/error feedback. Store/coordinator ownership remains unchanged.
Appearance-only patches preserve unrelated preferences and snapshots; failed
writes may be retried by explicit Flush without creating a new writer. An
unadmitted choice instead resubmits that exact current preference on an explicit
Retry save; it cannot borrow an older admitted revision's success. This current
production hookup has scoped compiler evidence only: the user paused test work,
so new test scaffolding is retained unverified and is not a passing result.

The current `ui/settings/fonts.rs` accepts Unified, Ui, File and Terminal family
preferences, with per-target Apply/inherit and fonts-only Reset. Terminal is
explicitly not mounted; there is no installed-font enumeration or actual-face
acceptance claim. Requested `None` remains inheritance rather than a persisted
resolved fallback, and early clear/reset survives late validated hydration. Font intents reuse neutral
`SettingsState` and the same worker/coordinator's `schedule_fonts`. Appearance and
font submission/revision feedback remain independent; explicit Flush retries the
original admitted revision, while refused current choices require resubmission.
Root UI resolves Ui, the retained file editor independently resolves File, and
the existing native composer receives the raw resolved Ui family as a reactive
string/null prop. Marked input defers font replacement; actual face/glyph fallback
and native redraw remain unverified. No second store, schema or font owner exists.

This consumer is a bounded appearance/per-area-font slice, not all categories.
Source/Core/protocol/persistence fixtures do not prove native AppKit appearance,
keyboard, focus, accessibility or a pre-close flush barrier. Cleanup remains
best-effort off-thread finalization; those native and lifecycle gates stay open.
The historical GPUI view routes were removed during reference cleanup; NSH owns
the settings page.

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [state.rs](src/state.rs) | Preference snapshot/intents, pending explicit overrides, late adoption, closing refusal and save feedback | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |

The removed GPUI page owned appearance tiles, fonts, locale and syntax preview.
NSH owns those routes now; shared selector styling is owned by the NSH style
adapter, not a shared component crate.

## Follow a change

Use [ui-theme](../ui-theme/README.md) for live theme/font resolution and
[ui-syntax](../ui-syntax/README.md) for accepted resources, parsing and the
preview adapter. Keep layout/style work aligned with [DESIGN.md](../../DESIGN.md),
the [style contract](../../docs/spec/ui/ui-style-system.md) and the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).

For persistence scheduling, hydration generations, application close and shell
errors, follow [ui-app](../ui-app/README.md),
[ui-shell](../ui-shell/README.md) and [service](../service/README.md).
Scheduling a preference update is not durable-save acknowledgment.

## Tests and scoped checks

- [State tests](src/state/tests.rs) cover early explicit choices versus late
  adoption, invalid values and closing admission.
- The removed GPUI view tests are not retained. NSH settings tests live with the
  NSH panel/controller, not in this crate.
- Application tests remain the owner of real writer/hydration and cross-feature
  retention; local state fixtures do not substitute for those paths.

Use the [root README](../../README.md) as command authority:

```sh
cargo ck -p octarium-ui-settings --locked --offline
cargo ckt -p octarium-ui-settings --locked --offline
cargo nextest run -p octarium-ui-settings --lib --locked --offline

# Renderer-neutral production check and existing state controls:
cargo ck -p octarium-ui-settings --no-default-features --lib --locked --offline
cargo nextest run -p octarium-ui-settings --no-default-features --lib --locked --offline -E 'test(state::tests::)'

# Normal/build graph only; dev/test dependencies are intentionally separate:
cargo tree -p octarium-ui-settings --no-default-features --edges normal,build --locked --offline
```

These are active implemented seams with bounded virtual-window evidence. The
persistence and syntax contracts retain their own acceptance limits. Neither
local controls nor older source-bound receipts establish current full-suite,
OS picker, desktop appearance or accessibility acceptance.
