# ui-settings — the Settings feature

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-settings` owns application preferences end to end: renderer-neutral
selection and late-load merging, per-category save custody, the preference
worker over the one `store::ClientPreferenceCoordinator` writer, and the
Settings NSH page. The client only says how the store is reached (profile,
namespace, import, remote registry) and fans the effective projection out.

Read here for appearance, preset, fonts, language, syntax-theme controls,
Retry/Flush feedback, early-choice versus late-hydration rules or the Settings
page layout.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `SettingsState`, `SettingsPreferences`, `SettingsIntent`,
  `PreferenceChange`; modules `preferences`, `selection`, `view`
- [Activated preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [state.rs](src/state.rs) | Preference snapshot/intents, pending explicit overrides, late adoption, closing refusal and save feedback | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [selection.rs](src/selection.rs) | `Selection`: one custody per persisted category (submission, admitted revision, durable watermark, outstanding Flush), so one category's write never clears another's | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [preferences.rs](src/preferences.rs) | `Preferences`: the worker. `start(open)` runs the injected store opener on its thread, publishes validated hydration once, then schedules each category on the one coordinator and routes receipts by category; bounded Flush receipts; Drop requests retirement and `PreferenceShutdown::wait` supplies a receipt-backed executable-exit barrier with one two-second deadline | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [view.rs](src/view.rs), [view/](src/view/) | The Settings NSH page: `panel::SettingsPanel` (destination, trigger, appearance, toast feedback, unified Save, read-only live projections) and the preset, fonts, locale and syntax-theme sections | [Modern preview](../../docs/previews/modern.html) |

## Rules that must not change

- Early explicit choices, including System/inherit/reset, win over late
  validated hydration; only still-dirty categories resubmit after it.
- Only a matching persisted revision clears unsaved; a failure below the
  category's durable watermark is stale. An admitted failed write retries by
  Flush of the original revision; a refused choice resubmits its current value.
- The worker never connects by itself: `Preferences::start` receives the opener
  (`apps/octarium-client/src/ipc/preferences.rs::open_profile_preferences`).
  The coordinator stays the only physical preference writer; no second schema,
  store or writer exists.
- The App does not keep a second selection policy: it reads `locale_preference`,
  `font_family`, `resolved_ui_font_family` and `theme_preset`/`syntax_themes`
  from the panel.

## NSH full-window presentation

`view/navigation.rs` owns four retained category pages: Appearance (including
existing Theme & colors presets), Fonts, Code highlighting and Language.
The additive integration projections are:

- `SettingsPanel::sidebar(&self) -> impl IntoElement + use<>`: Settings title,
  native search filtering localized category names only, Interface/Preferences
  navigation groups and Return to workspace.
- `SettingsPanel::page(&self) -> impl IntoElement + use<>`: one Modern card and
  vertical scroll region; a centered, token-defined 720pt reading column with
  responsive insets, category intro/groups/rows and Reset this page. Each reset
  uses the existing category selection/custody path; it does not reset unrelated
  preferences.
- `SettingsPanel::title(&self) -> Memo<octarium_i18n::message::MessageId>`:
  the current category's typed caption key for the shell titlebar.
- `SettingsPanel::is_dark(&self) -> Memo<bool>` and `toggle_dark(&self)`: the
  real effective appearance and an explicit opposite Light/Dark preference,
  using the existing appearance worker. System follows NSH's ambient appearance.

Mount sidebar/page once and change visibility; the workspace subtree must remain
mounted too. The client now mounts these projections once and consumes the
category title/effective appearance in its titlebar. The superseded `panel()`
entry point and feature-local narrow list/detail pager are removed; the shell
owns the retained navigation overlay at Modern's 560pt compact breakpoint.
Hidden categories, filtering, resizing and
close/reopen keep input identities and drafts. Native font and search marked
text block category changes, close, page reset, titlebar appearance toggling
and existing selection/Apply/resource actions. This is
presentation state, not a second preference writer. Search never selects a page
or submits preferences. No preview-only material, font-size, reading or shortcut
settings are fabricated.

`SettingsPanel::set_copy(&self, copy: view::copy::SettingsCopy)` adds a reactive
localization seam without changing existing method signatures. Its callback is
`Rc<dyn Fn(MessageId, &[(&'static str, String)]) -> String>`; route these IDs
and owned arguments through the client's existing `octarium_i18n::I18n` catalog
(`UiValue::Text` for each argument). The callback must read the active locale
reactively. Callers that have not installed the callback use the same MessageId
catalog in English; the client must connect its window locale authority for
live language switching. No custom caption enum or translated fallback table
exists. The standalone English formatter is lazy: constructing the panel does
not construct a fallback catalog until its callback is actually used. It captures
the optional diagnostic logger at that first use, then retains the formatter.
Installing the window callback before use avoids that catalog altogether. Font
pickers borrow the shared inventory when building items; their owned item labels,
custom drafts, search and composition state remain independent.

## Open seams

- App workspace selection and Dock snapshots use `preferences::LocalStateHandle`
  on the existing sole coordinator; layout restore is mounted. Scheduling
  admission is not durable-save acknowledgement. Full-window exit coordination
  remains open.
- The client attaches its shared syntax worker through `attach_syntax_resources`,
  `publish_syntax_operation` and `set_syntax_preview`. Light/dark choices use the
  existing preference writer; the two code previews project accepted scopes with
  the selected themes, including missing-ID fallback diagnostics. Native import
  cancellation admits nothing and pins navigation only while the dialog is live.
  Reload/import receipts come from the resource owner, independently of preference
  persistence. `syntax_preview_active` lets the client release preview bindings
  when the page closes or another category is selected. The native source editor
  palette is a separate framework limitation, not established by these previews.
- `SettingsPanel::set_font_catalog(Result<Vec<String>, String>)` accepts actual
  platform family names independently of preferences. The client copies AppKit
  `NSFontManager::availableFontFamilies` on the main thread and publishes owned
  names on the NSH engine. Each font row has one primary searchable Select,
  including System/inherit and an explicit custom-entry choice. Custom entry
  reveals the retained native input and Apply/Cancel actions only on request;
  hiding it does not discard its draft or recreate the input. Stored unavailable
  names and System/inherit remain usable when enumeration fails. Catalog values
  are prefixed separately from action values, so family names cannot collide
  with System/inherit or custom-entry actions. All writes use the same preference
  coordinator. The native Select owns search IME, so
  page navigation/reset/close is conservatively pinned for the whole popup lifetime.
- Terminal font preferences are bound to the mounted retained terminal leaf;
  actual-face/native acceptance remains open. See [Terminal](../ui-terminal/README.md)
  for its integration and open gates.

## Tests and scoped checks

```sh
cargo ck -p octarium-ui-settings
cargo ckt -p octarium-ui-settings
cargo nextest run -p octarium-ui-settings --lib
cargo clippy -p octarium-ui-settings --all-targets -- -D warnings
cargo fmt -p octarium-ui-settings -- --check
```

State tests cover early choices versus late adoption; worker tests cover
hydration, category receipts, Flush and finalization over a real
`ClientPreferenceStore` in a temporary directory; panel tests mount both the
legacy destination and split projections on NSH's approximate text engine.
They cover localized search, typed title, input identity/draft retention through
resize and reopen, per-page reset isolation, marked-text guards and real
appearance toggling. None establish native AppKit appearance,
keyboard, focus, accessibility or a pre-close flush barrier.
