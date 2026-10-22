# Cargo workspace and module ownership

## 1. Scope and trigger

Use this contract when moving modules, changing member dependencies or public
facades, registering Cargo targets, or relocating embedded resources and tests.
The root is a virtual Cargo workspace. Product source belongs to six substantive
members; the root owns shared dependency declarations and the lockfile.

Current B5 work supersedes that historical six-member inventory: actual Cargo
and the historical [decomposition plan](../../../.archive/10-04-extract-backend-capabilities/prd.md)
govern the feature split. The user-directed shared test library adds the eighteenth
member after the seventeen-package feature extraction. A later concurrent
`minipi-ui-framework` registration brings observed membership to19; re-read Cargo
metadata rather than hard-coding either count. Do not recreate historical
UI facades below to repair intentionally deferred production Desktop assembly.

## 2. Packages and entry points

| Package | Location | Responsibility |
| --- | --- | --- |
| `minipi-desktop` | `apps/minipi-desktop` | `minipi-ui` binary, GPUI initialization, native Markdown example |
| `minipi-domain` | `crates/minipi-domain` | Session projections, workspace identities/restore traits, persisted appearance identities |
| `minipi-pi` | `crates/minipi-pi` | Protocol decoding, subprocess I/O, saved history, embedded SDK helper |
| `minipi-backend` | `crates/minipi-backend` | File I/O and resource policy, retained sessions/runtime receipts, persistence, workspaces, startup config/services |
| `minipi-i18n` | `crates/minipi-i18n` | Typed messages, formatting, embedded Fluent catalogs |
| `minipi-ui` | `crates/minipi-ui` | `minipi_ui` library, GPUI composition, retained views/controllers, theme helpers, UI tests |

The desktop is the sole default member. Preserve these commands and entry points:

```sh
cargo run --locked --bin minipi-ui
cargo build --bin minipi-ui --locked --offline -j1
cargo check -p minipi-desktop --example markdown-native-fixture --locked --offline -j1
```

```rust
// Desktop initializes Kit and themes before constructing the window.
gpui_kit::init(cx);
minipi_ui::theme::register_themes(cx);
minipi_ui::app::open_app(cx); // pub fn open_app(cx: &mut gpui_kit::App)
```

`minipi_ui::app::open_app` delegates to the preserved `minipi_ui::ui::open_app`
facade. UI descendants keep their existing `crate::ui` ancestry and restricted
visibility. Backend feature modules export selected neutral types through their
facades; private implementation paths are not a cross-package API.

## 3. Dependency, module and resource contracts

- Domain has no dependency on Pi, backend, i18n or UI. Pi and i18n consume
  domain; backend consumes domain and Pi; UI composes the headless members;
  desktop launches UI. Domain/Pi/backend/i18n must exclude GPUI from normal,
  build and dev dependency graphs.
- Files, drafts, persistence and workspace validation remain together in
  backend. The retained GPUI editor/controller lives in
  `crates/minipi-ui/src/ui/files/editor/`; backend owns file resource policy
  and `crates/minipi-backend/src/files/editor/io.rs`.
- Persisted `AppearancePreference` and `ThemePreset` identities live in
  `crates/minipi-domain/src/settings/appearance.rs`. UI traits supply palette
  and presentation helpers. Preserve their serde values, defaults and
  backend `UiStateV3` (`METADATA_VERSION = 3`). Dock wire types remain in
  backend and GPUI conversion remains in UI.
- Declare owned modules with `foo.rs` and optional `foo/` children, including
  test modules. Do not introduce `src/**/mod.rs`, duplicate source copies,
  empty forwarding crates, or production `include!` fragments.
- Catalogs live in `crates/minipi-i18n/locales/`. The paired SDK `.mjs` files
  live in `crates/minipi-pi/src/`; the Rust regression driver addresses
  `/src/offline-settings.test.mjs` relative to that member's manifest.
- Pi/domain integration tests live in `crates/minipi-pi/tests/`, including
  the saved-entry and session-title fixtures. UI architecture, humanizer and
  performance fixtures live in `crates/minipi-ui/tests/`.
- The sole performance `include!` exception remains the exact
  `CARGO_MANIFEST_DIR` plus `/tests/fixtures/session_performance_fixture.rs`
  expression under the UI controller's test-only performance module.
- The native example belongs to desktop and references the UI renderer
  through a relative module path. Preserve its source/width/theme inputs.
- Inherit existing runtime dependencies from the workspace without changing
  versions or features. UI's dev GPUI dependency stays exactly `=0.7.0` with
  `test-support`; registry GPUI Base 0.7.0 stays unpatched. Update only local
  package lock records during structural extraction.

### Test configuration across packages

`minipi-test-support` centralizes shared fixtures. Feature consumers select it
only through dev-dependencies and cfg(test) imports. Its headless default provides
Backend composition/control, summary builders and performance observations; ui
optionally selects Shared/Kit test initialization. Keep distinct initialization
orders and all original fixture assertions. The test library must not depend on
its feature consumers, and production normal/build consumer graphs must exclude
it. Preserve GPUI-free Domain/API/Pi/Backend/i18n normal/build/dev graphs.
Owner-private observation methods stay with their actual types; do not add
production accessors or hidden features merely to externalize a test fixture.

A dependency does not inherit its consumer's `cfg(test)`. Backend's production
`SessionRuntimeHost<F>` and `PendingIntent` remain concrete; `DeferredIntent`
is prompt-only. UI owns its test-only `PendingRename` compatibility queue,
version sequencing, coalescing, retry and accepted-delivery bookkeeping.
Do not add a generic production payload or a hidden feature to restore a
dependency's former test-only variant.

Pure session resource tests belong to backend. Controller tests stay in UI and
retain runtime, draft and entity-identity assertions. The original logical
scroll-anchor assertion is covered by backend's
`settled_runtime_release_retains_the_logical_scroll_anchor`; it does not require
exposing synthetic scroll state as production API.

## 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| Root command omits `--workspace` | Only default desktop targets are selected; do not claim complete test coverage |
| Domain test needs Pi decoding | Move the integration test to Pi; never add a reverse domain dev dependency |
| Headless normal/build/dev graph reaches GPUI | Boundary regression; move GPUI ownership back to UI/desktop |
| Consumer needs a dependency's `cfg(test)` item | Give compatibility behavior to the consumer test harness; preserve assertions |
| Fixture/catalog/helper path is absent after a move | Migration is incomplete; attach the original resource to its owning member |
| Lock refresh changes an external record or checksum | Restore the accepted external resolution and update local records only |
| Native example compiles or virtual UI tests pass | Compilation/virtual evidence only; native launch and OS behavior remain separate |

## 5. Good, base and bad cases

Good: Pi owns protocol-to-domain integration assertions, while domain still
builds and tests without Pi or GPUI. Base: root launch selects desktop and its
unchanged binary name. Bad: retaining a second original `src/` tree or adding
a UI dev dependency to backend to recover a test helper defeats the extraction.

## 6. Required tests and assertion points

```sh
cargo metadata --locked --offline --no-deps --format-version 1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
cargo check -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1
cargo test -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1 -- --test-threads=1
cargo tree -p minipi-domain -e normal,build,dev --locked --offline
cargo tree -p minipi-pi -e normal,build,dev --locked --offline
cargo tree -p minipi-backend -e normal,build,dev --locked --offline
cargo tree -p minipi-i18n -e normal,build,dev --locked --offline
cargo test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib ui::sessions::controller::tests::deferred --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-pi --lib installed_sdk_discovery_regressions --locked --offline -j1 -- --test-threads=1
node --test crates/minipi-pi/src/offline-settings.test.mjs
```

Offline checks require cached locked dependencies; SDK discovery requires Node
on PATH or `MINIPI_NODE_PATH`. Keep one Cargo owner per checkout/target, actual
exits and complete logs. Compare source/resource destinations, file modes,
external lock records, test identities and assertions with the accepted live
baseline. Preserve serialization, generation/command order, close policy,
selection and retained resource identities. Virtual-window acceptance follows
[Quality Guidelines](./quality-guidelines.md).

## 7. Wrong and correct

Wrong: add `minipi-pi` as a dev dependency of domain to retain a protocol fixture.
Correct: keep pure reducer tests in domain and place the decoder/projection
integration assertions in Pi's `tests/domain_projection.rs`.

Wrong: run root `cargo test` and report a workspace pass.
Correct: use `cargo test --workspace --all-targets` with the locked/offline,
single-owner and serialized-test flags above.
