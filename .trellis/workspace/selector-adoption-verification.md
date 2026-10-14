# Shared value selector verification

Scope: UI locale, light/dark syntax theme, file language, model and Thinking now
use the retained Kit Select wrapper in `ui/components/selector.rs`. The existing
Subagents Select uses the shared presentation recipe. No Trellis task was created.

Checks used the existing workspace and locked/offline stable Cargo with `-j1`.
Tests ran with `TMPDIR=/tmp`, `--test-threads=1` and GPUI virtual windows.
This receipt does not establish native desktop appearance or full-suite acceptance.

## Final receipts

Paths below are relative to this directory. All listed positive receipts have
exit 0. The standalone query test repeats one case in the session filter and does
not increase the distinct test count: 112 library cases plus 12 architecture cases.

| Check | Count | Log |
| --- | ---: | --- |
| `cargo +stable check -p minipi-ui --all-targets --locked --offline -j1` | — | `selector-verified-check.log` |
| `cargo +stable clippy -p minipi-ui --all-targets --locked --offline -j1 -- -D warnings` | — | `selector-verified-clippy.log` |
| `cargo +stable test -p minipi-ui --lib ui::app::tests::locale --locked --offline -j1 -- --test-threads=1` | 7 | `selector-verified-locale.log` |
| Same command with `ui::settings::` | 12 | `selector-verified-settings.log` |
| Same command with `ui::sessions::panel::tests::settings` | 8 | `selector-verified-session.log` |
| Same command with `ui::files::` | 68 | `selector-verified-files.log` |
| Same command with `ui::subagents::` | 17 | `selector-verified-subagents.log` |
| Same command with `pointer_search_keyboard_confirm_escape_preserve_draft` | 1, repeated | `selector-verified-query.log` |
| `cargo +stable test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1` | 12 | `selector-verified-architecture.log` |
| `rustup run stable rustfmt --edition 2024 --check --config skip_children=true` on the source manifest below | — | `selector-verified-scoped-format.log` |

Active LSP probes covered ten production files, then refreshed the selector and
session settings test after the query fix. Both probes returned zero diagnostics
with all paths supported and clean. `git diff --check` also exited 0.

The query regression genuinely failed before repair: `selector-query-red.log`
records the refreshed catalog exposing an alpha option during the active beta
search. The final query and session receipts retain the search and confirm beta.

Whole-workspace `cargo +stable fmt --all -- --check` exited 1 because of two long
type declarations in the unrelated `crates/minipi-api/src/commands.rs:204`.
See `selector-verified-format.log`; that source was not changed by this migration.
Linking still reports the large `__eh_frame` warning, and Cargo reports the
existing `block v0.1.6` future compatibility notice.

## Final source manifest

SHA256 of the newline-joined manifest below, without a trailing newline:
`2b4298cfb23f1f77d1c7bfac21a76647986dff818e1a83b606f8e5bb0e0a663a`.
The old `ui/settings/selector.rs` was removed; it is not part of this manifest.

```text
crates/minipi-ui/src/ui/components.rs 9cfbf0d1288389750edbb2121601adb5cf2237cdeddb7af86ccdaf880f346dfc
crates/minipi-ui/src/ui/components/selector.rs 11e4f4ca31cb699b1b2d75745e3e37ab83f047f098f73b9495348604af1ae47c
crates/minipi-ui/src/ui/files/panel.rs 5b37e0b61d2e3dffe30799428dbf9ef183799f76319e961e9066da0612de99b6
crates/minipi-ui/src/ui/sessions/panel.rs 17cee7d11f80b4f792ecdc5c403dd0f08c369511d860add6c73029c9fd42f913
crates/minipi-ui/src/ui/sessions/panel/composer.rs 03cbeb642dc112e003bc023ed90791dc4e23004935c6d2c584538233bc1ec839
crates/minipi-ui/src/ui/sessions/panel/settings.rs 2b0a7046e2b14c3777512e84eeda8ba9efd6943b754acddefaaf80f11d96dafa
crates/minipi-ui/src/ui/sessions/panel/tests/settings.rs 63c2d8d0c55b1622bc23e89af8d2a11a8b6d499b38918ce55b31e5778a50c99f
crates/minipi-ui/src/ui/settings.rs 6489068e80f966406c1d5be8c1d8b8b6415e3a519a47090e5a6869d8bcd23705
crates/minipi-ui/src/ui/settings/dialog.rs 9eda71c0d1cf554db1cd68eda0ad01bb619567aff7ad6220123f3ce813c2ad24
crates/minipi-ui/src/ui/settings/dialog/rework_tests.rs 6a086051604e9c256f9c1c959defd3e4a9be6dd1692530871c5dad4ad55d4baf
crates/minipi-ui/src/ui/settings/dialog/tests.rs 725c7d75ca06d6c4ee1aafe4777682bce1a315351992bc322d453a4eecc47b21
crates/minipi-ui/src/ui/settings/locale.rs 817f841e23266664c6d98aad5cee7bb51cbf3b10b7589dd1377f87a09f3c9792
crates/minipi-ui/src/ui/settings/locale/menu.rs 6b9542fe24edd441103c45c290d1ce98124090b2aead897aed26d0903e95bbd0
crates/minipi-ui/src/ui/settings/locale/selection_guard.rs e1883033ffde728a2e24774d9cf342a7f84daa99a292b8b11549c29411efc50b
crates/minipi-ui/src/ui/settings/syntax/tests.rs e7a52a3ec22dd64ce4b178ee004b7548674495286c6779713c313fd5f52382af
crates/minipi-ui/src/ui/subagents/browser.rs a9b1ddb088d0d151d9babe7a97af6a44943981a921426ddfff9072014a8d6dc5
crates/minipi-ui/src/ui/app/tests/locale.rs b703627934b8646f3f584d782e25ceada9b452835cec4ea97740fb129c10f4f2
```
