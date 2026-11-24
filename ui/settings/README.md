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
  `PreferenceChange`; window contribution `view::SettingsPage`
- [Activated preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [state.rs](src/state.rs) | Preference snapshot/intents, pending explicit overrides, late adoption, closing refusal and save feedback | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [selection.rs](src/selection.rs) | `Selection`: one custody per persisted category (submission, admitted revision, durable watermark, outstanding Flush), so one category's write never clears another's | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [preferences.rs](src/preferences.rs) | `Preferences`: the worker. `start(open)` runs the injected store opener on its thread, publishes validated hydration once, then schedules each category on the one coordinator and routes receipts by category; bounded Flush receipts; Drop requests retirement and `PreferenceShutdown::wait` supplies a receipt-backed executable-exit barrier with one two-second deadline | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [view.rs](src/view.rs), [view/](src/view/) | The Settings `WindowPage`: `SettingsPage` wraps `panel::SettingsPanel` (destination, trigger, appearance, toast feedback, unified Save, read-only live projections) and the preset, fonts, locale and syntax-theme sections | [Modern preview](../../docs/previews/modern.html) |

## Rules that must not change

- Early explicit choices, including System/inherit/reset, win over late
  validated hydration; only still-dirty categories resubmit after it.
- Only a matching persisted revision clears unsaved; a failure below the
  category's durable watermark is stale. An admitted failed write retries by
  Flush of the original revision; a refused choice resubmits its current value.
- The worker never chooses a connection: the client injects the opener
  (`apps/octarium-client/src/preferences.rs::open_profile_preferences`).
  Production uses `Preferences::start_with_local_on(runtime, load, open)`.
  The shared background task waits for activation and routes bounded commands
  and wake-driven receipts without polling timers; the local read, store opener
  and coordinator write turns run on the blocking pool. The local read publishes
  `LocalLoaded` before the opener can run. The shell applies
  all global projections, then calls `activate_preferences` after its answer
  commit. `local_ready` is separate from online validated/write-ready hydration;
  offline choices remain pending until that hydration. `start(open)` retains
  eager behavior for callers without a local phase. The coordinator remains the
  only physical writer; no second schema, store or writer exists.
- The App does not keep a second selection policy: it reads `locale_preference`,
  `font_family`, `resolved_ui_font_family` and `theme_preset`/`syntax_themes`
  from the panel.

## NSH full-window presentation

`view/navigation.rs` owns one retained document containing Appearance (including
Theme & colors presets and material), Fonts, Code highlighting and Language.
`view/navigation/document.rs` owns only its eleven stable section anchors, measured
scroll geometry and current directory highlight; it never submits preferences.
The additive integration projections are:

- `SettingsPanel::sidebar(&self) -> impl IntoElement + use<>`: Settings title,
  native search filtering localized category/section names, always-expanded
  Interface/Preferences groups with eleven section destinations, and Return to
  workspace. Filtering the directory does not hide or rebuild document controls,
  select a destination, scroll, or submit preferences.
- `SettingsPanel::page(&self) -> impl IntoElement + use<>`: one Modern card and
  vertical scroll region; a centered form column capped at 864pt including
  responsive insets, with compact category groups/rows. Each group has its own
  explicit Reset group action, bound to that category rather than scroll position. Theme
  choices and font fields align beside their labels on wide windows and stack
  below them at the Settings row breakpoint. Accent choices use compact circular
  swatches without rectangular card borders. Font, interface-language and the
  independent light/dark syntax choices share the bounded native Select recipe;
  font popups retain an inset editable search field. Selected popup rows carry a
  checkmark without shifting other captions; popup placement keeps a safe window
  inset. The retained custom-family input aligns beneath its selector. Open selectors use an accent border and
  contained selection fill, distinct from keyboard focus. Resource import has a
  restrained accent treatment, separate from the quiet Reload action. These
  directory jumps scroll to measured section anchors; normal wheel/drag scrolling
  updates the selected entry and category title. Near the document end, jumps
  clamp to the real scroll extent without adding artificial blank space. These
  UI-only transitions retain the existing typed intents, IME guards, persistence
  and resource operations. Resets do not affect unrelated categories; the one
  Save action still retries outstanding choices across all categories.
- `SettingsPanel::title(&self) -> Memo<octarium_i18n::message::MessageId>`:
  the highlighted section's category caption key for the shell titlebar.
- `SettingsPanel::navigation_requests(&self) -> Memo<u64>`: a view-only revision
  for each explicit directory activation, including repeated activation. The
  shell dismisses its compact drawer on this request, not on scrollspy or resize.
- `SettingsPanel::is_dark(&self) -> Memo<bool>` and `toggle_dark(&self)`: the
  real effective appearance and an explicit opposite Light/Dark preference,
  using the existing appearance worker. System follows NSH's ambient appearance.
- `SettingsPanel::material_preferences(&self) -> Memo<MaterialPreferences>`: the
  requested exterior-only native material switch and 0–100% tint coverage (default
  enabled/72%). The Appearance slider publishes every drag change before release;
  disk updates use the same coalescing preference writer and independent Materials
  custody/receipts. Disabling keeps the chosen percentage. The shell owns effective
  full-screen/accessibility fallback without rewriting these choices. Appearance
  page reset restores both defaults, leaving other categories untouched.

Mount sidebar/page once and change visibility; the workspace subtree must remain
mounted too. The client now mounts these projections once and consumes the
category title/effective appearance in its titlebar. The superseded `panel()`
entry point and feature-local narrow list/detail pager are removed; the shell
owns the retained navigation overlay at Modern's 560pt compact breakpoint.
All four groups participate in the same normal-flow document; there are no
mutually exclusive category bodies. Filtering, resizing and close/reopen keep
input identities and drafts. An open settings Select pins directory activation
and close until dismissed. Native font and search marked text block directory
activation, close, group reset, titlebar appearance toggling and existing
selection/Apply/resource actions. This is presentation state, not a second
preference writer. Scrollspy never submits an intent or dismisses a drawer. No preview-only font-size, reading or shortcut settings are
fabricated; material controls are real persisted preferences consumed by the shell.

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

- `preferences::LocalStateHandle` saves the active-workspace hint, not Dock snapshots.
  The workspace presentation Store owns Dock layouts, Inspector state, file-tree
  disclosure and project-local order. Scheduling is not durable acknowledgement.
- `LocalStateHandle::file_tree` exposes a validated effective tree preference;
  it is absent until hydration succeeds. `save_file_tree` uses the same bounded
  worker and sole coordinator, without inventing a Settings category. Refused
  admission leaves the effective value unchanged. Successful admission updates
  desired state, not durable state; worker failure remains visible through
  `LocalStateHandle::error`, including backend identity/bootstrap failures.
  File-tree changes preserve unrelated categories and workspace snapshots.
- The client starts the shared `ui-syntax` worker and passes it and a platform
  file picker to `SettingsPanel::attach_syntax_service`. Settings adopts the
  catalog, claims reload/import receipts and renders the light/dark previews
  from accepted scopes. Light/dark choices use the existing preference writer.
  Picker cancellation admits nothing and pins navigation only while the dialog
  is live. Settings releases preview bindings when closed. Directory
  highlighting does not deactivate either preview in the retained document.
  The native source editor palette is a separate framework limitation.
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
resize and reopen, explicit group-reset isolation, marked-text guards and real
appearance toggling. `view/panel/tests/continuous.rs` drives layout callbacks and
platform scroll acknowledgements to verify all eleven normal-flow anchors,
directory jumps, manual scrollspy, deferred/repeated jumps, coalesced notch-wheel
reports and retained input/draft identity. Client shell tests verify compact
drawer dismissal only on explicit directory activation. None establish native AppKit appearance,
keyboard, focus, accessibility or a pre-close flush barrier.
