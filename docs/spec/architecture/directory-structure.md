# Cargo workspace and module ownership

[Architecture contracts](README.md) · [Spec index](../README.md)

> Navigation status: package counts and the table below include earlier extraction
> stages. Use the [current crate map](../../code-index/README.md) and
> [workspace manifest](../../../Cargo.toml) for the complete current inventory.

## 1. Scope and trigger

Use this contract when moving modules, changing member dependencies or public
facades, registering Cargo targets, or relocating embedded resources and tests.
The root is a virtual Cargo workspace. Product source belongs to six substantive
members; the root owns shared dependency declarations and the lockfile.

Current B5 work supersedes that historical six-member inventory: actual Cargo
and the historical [decomposition plan](../../../.archive/10-04-extract-backend-capabilities/prd.md)
govern the feature split. The user-directed shared test library adds the eighteenth
member after the seventeen-package feature extraction. Later registrations (for example `octarium-ui-theme`) and the 2026-11-11 retirement
of `octarium-ui-app`/`-shell`/`-workspace`/`-framework` change that historical
inventory; re-read Cargo metadata rather than hard-coding a member count. Do not recreate historical
UI facades below to repair intentionally deferred production Desktop assembly.

## 2. Packages and entry points

| Package | Location | Responsibility |
| --- | --- | --- |
| `octarium-client` | `apps/octarium-client` | Default NSH `octarium-ui` binary (`src/nsh.rs`, `src/nsh/`): bootstrap, connection/workspace admission, App root, layout and navigation; `src/ipc` owns the typed remote backend and adapts it to feature seams (Files `WorkspaceService`/`SourceFiles`/`GitService`, Terminal `Pty`/`PtyOpen`, the Settings store opener). Feature workers, state and views live in their `ui-*` crates, including the session mailbox (`ui-sessions::controller::mailbox`) |
| `octarium-daemon` | `apps/octarium-daemon` | Backend storage and execution owner; product agents, filesystem/watch resources, Git and physical PTYs behind authenticated IPC |
| `octarium-client-daemon-tests` | `crates/client-daemon-tests` | Unpublished public-seam integration suite; owns cross-boundary fixtures and app processes without app-to-app test dependencies |
| `octarium-agent-protocol` | `crates/agent-protocol` | Neutral profile/registry/factory, catalog, runtime and optional ports |
| `octarium-domain` | `crates/domain` | Session projections, workspace identities/restore traits, persisted appearance identities |
| `octarium-pi` | `crates/pi` | Protocol decoding, subprocess I/O, saved history, embedded SDK helper |
| `octarium-i18n` | `crates/i18n` | Typed messages, formatting, embedded Fluent catalogs |
| `octarium-ui-theme` | `ui/ui-theme` | Material theme identity, embedded theme set, design tokens, font preferences, the one NSH style adapter (`style`) |
| ~~`octarium-component`~~ | ~~`crates/ui-component`~~ | Deleted 2026-11-09 with the GPUI renderer; shortcuts moved to `octarium-domain::settings::shortcuts` |
| ~~`octarium-ui-framework`~~, ~~`octarium-ui-app`~~, ~~`octarium-ui-shell`~~, ~~`octarium-ui-workspace`~~ | ~~`crates/ui-*`~~ | Deleted 2026-11-11; consumed values moved to the client App, see the [ledger](../../../.archive/nsh-client-ui-boundary/README.md) |
| `octarium-ui-syntax` | `ui/ui-syntax` | Syntax resources, worker-local incremental parsing, the syntax service and the NSH editor highlighter |
| `octarium-ui-files` | `ui/ui-files` | Files tree actor, retained canonical editor, read-only Git, NSH drawers, New file validation and receipt recovery presentation |
| `octarium-ui-settings` | `ui/ui-settings` | Preference selection, per-category save custody, the coordinator worker and the Settings page |
| `octarium-ui-terminal` | `ui/ui-terminal` | Terminal controller and VT observer, the PTY I/O seam, input encoding, frames, launch settlement, the macOS terminal leaf and localized terminal tab projection |

The client is the sole default member. The former desktop package and shared
builtin-agents composition crate have been removed. Production modules follow
their physical filenames. Cross-boundary tests use real app processes in the
independent `octarium-client-daemon-tests` package; client in-process execution
fixtures have been removed.
Preserve these commands and entry points:

```sh
cargo run --locked --bin octarium-ui
cargo build --bin octarium-ui --locked --offline
cargo test -p octarium-ui-theme --test native_markdown_width --locked --offline
cargo test -p octarium-ui-theme --test native_input_width --locked --offline
```

```rust
// apps/octarium-client/src/nsh.rs: the client owns the NSH window root.
platform::run_app(
    platform::AppSource::Rust(
        platform::Root::of::<ui::app::App>().tokens(octarium_ui_theme::style::tokens()),
    ),
    options,
);
```

`nsh::ui::app::App` is the application-owned root; feature views take theme
values from `octarium_ui_theme::style`, never from the client shell. UI
descendants keep their restricted visibility. Backend feature modules export
selected neutral types through their facades; private implementation paths are
not a cross-package API.

## 3. Dependency, module and resource contracts

- Domain has no dependency on Pi, backend, i18n or UI. Pi and i18n consume
  domain; backend consumes domain and agent-protocol; Desktop injects concrete registrations
  and launches UI. Backend owns agent lookup and project/session routing.
  Backend/UI normal and build graphs must exclude Pi and Codex; explicit
  Pi dev dependencies are permitted for adapter fixtures. Shared message/history/
  activity facts are imported from domain; model catalogs, recorded selections
  and observation metadata from agent-protocol, including in UI tests. Concrete
  adapters do not provide alternate re-export paths for these neutral values. Domain/Pi/backend/i18n must exclude GPUI from normal,
  build and dev dependency graphs.
- Files, drafts, persistence and workspace validation remain together in
  backend. The retained GPUI editor/controller lives in
  `ui/ui-files/src/editor.rs`; backend owns file resource policy
  and `crates/backend/src/files/editor/io.rs`.
- Persisted `AppearancePreference` and `ThemePreset` identities live in
  `crates/domain/src/settings/appearance.rs`. The `octarium-ui-theme` traits supply
  palette and presentation helpers. The shared widget kit this bullet used to name
  (`octarium-component`) was deleted on 2026-11-09; **no** shared GPUI widget owner
  widgets; feature crates depend on both directly, with no re-export facade.
  Preserve their serde values, defaults and backend `UiStateV3`
  (`METADATA_VERSION = 3`). Dock wire types remain in backend and GPUI
  conversion remains in UI.
- Declare owned modules with `foo.rs` and optional `foo/` children, including
  test modules. A module's name equals its file name: `foo.rs` is declared
  `mod foo;` with no `#[path]`, and a file registered through `#[path]`
  resolves its own children from its containing directory rather than from a
  same-named directory. `#[path]` is reserved for test-only modules
  (`#[cfg(test)]`, `tests/`, `*/tests.rs`); moving production code moves the
  file instead of remapping the name. Do not introduce `src/**/mod.rs`,
  duplicate source copies, empty forwarding crates, or production `include!`
  fragments. New and relocated test placement follows
  [Test organization](../engineering/testing-guidelines.md).
  `apps/octarium-client/tests/architecture.rs` enforces this by rejecting any
  `#[path]` registration outside a `#[cfg(test)]` scope in crate and app sources.
- Bundled UI artwork and syntax resources live under workspace-root
  [`assets/`](../../../assets/README.md). Product icons and built-in syntax are
  embedded at build time; user-imported syntax is separate.
- All project-owned JavaScript uses ESM `.mjs` (no TypeScript build step).
  Third-party packages and frozen evidence keep their original filenames.
  Catalogs live in `crates/i18n/locales/`. Pi's embedded JavaScript helpers,
  extensions and independent observer modules live in `crates/pi/assets/`, with one
  Rust inventory in `src/assets.rs`. Node regressions live in
  `crates/pi/tests/node/`; the Rust driver addresses
  `/tests/node/offline-settings.test.mjs` relative to that member's manifest.
  Installed/current producer controls live in `tests/node/installed/`, and
  synthetic OS/process controls in `tests/node/process-safety.test.mjs`.
  Executable helpers live in `tests/support/`. Fork-bound native capture tools
  are deleted; installed scenarios certify only public-observer capabilities.
  Superseded source-transforming observer tools and their dedicated tests are
  deleted rather than retained as legacy alternatives. No scripts live under Rust
  `src/` or data-only `tests/fixtures/`. Pi loads `assets/app-bridge.mjs` by explicit
  path, not ambient extension discovery. `source-layout.test.mjs` guards these rules.
  Shared agent intents/operations belong to `octarium-agent-protocol`; native command
  names and image/prompt wire encoders belong to the implementing agent, not domain.
- Pi/domain integration tests live in `crates/pi/tests/`, including
  the saved-entry and session-title fixtures. UI architecture guards live in
  `apps/octarium-client/tests/architecture.rs`; humanizer fixture data is owned by
  `ui/ui-text/tests/fixtures/` and `ui/ui-sessions/tests/fixtures/`, and
  the performance fixture data by `ui/ui-sessions/tests/fixtures/`.
- The sole performance `include!` exception remains the exact
  `CARGO_MANIFEST_DIR` plus `/tests/fixtures/session_performance_fixture.rs`
  expression under the test-only performance module in
  `ui/ui-sessions/src/controller/tests.rs`; do not add another.
- The `native_markdown_width` and `native_input_width` targets belong to
  `octarium-ui-theme` with `harness = false` and read their source/width/theme inputs
  from `ui/ui-theme/tests/`. Preserve those inputs.
- Inherit existing runtime dependencies from the workspace without changing
  versions or features. UI's dev GPUI dependency stays exactly `=0.7.0` with
  `test-support`; registry GPUI Base 0.7.0 stays unpatched. Update only local
  package lock records during structural extraction.

### Test configuration across packages

`octarium-test-support` centralizes shared fixtures. Feature consumers select it
only through dev-dependencies and cfg(test) imports. Its headless default provides
Backend composition/control, summary builders and performance observations; ui
optionally selects Shared/Kit test initialization. Keep distinct initialization
orders and all original fixture assertions. The test library must not depend on
its feature consumers, and production normal/build consumer graphs must exclude
it. Preserve GPUI-free Domain/API/Pi/Backend/i18n normal/build/dev graphs.
Owner-private observation methods stay with their actual types; do not add
production accessors or hidden features merely to externalize a test fixture.
Helper reuse scopes and fixture placement follow
[Test organization](../engineering/testing-guidelines.md).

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
| Native width targets execute or virtual UI tests pass | Compilation/virtual evidence only; native launch and OS behavior remain separate |

## 5. Good, base and bad cases

Good: Pi owns protocol-to-domain integration assertions, while domain still
builds and tests without Pi or GPUI. Base: root launch selects desktop and its
unchanged binary name. Bad: retaining a second original `src/` tree or adding
a UI dev dependency to backend to recover a test helper defeats the extraction.

## 6. Required tests and assertion points

```sh
cargo metadata --locked --offline --no-deps --format-version 1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
cargo check -p octarium-domain -p octarium-pi -p octarium-backend -p octarium-i18n --all-targets --locked --offline
cargo test -p octarium-domain -p octarium-pi -p octarium-backend -p octarium-i18n --all-targets --locked --offline -- --test-threads=1
cargo tree -p octarium-domain -e normal,build,dev --locked --offline
cargo tree -p octarium-pi -e normal,build,dev --locked --offline
cargo tree -p octarium-backend -e normal,build,dev --locked --offline
cargo tree -p octarium-i18n -e normal,build,dev --locked --offline
cargo nextest run -p octarium-client --test architecture --locked --offline
cargo nextest run -p octarium-ui-sessions --lib --locked --offline
cargo test -p octarium-pi --lib installed_sdk_discovery_regressions --locked --offline -- --test-threads=1
node --test crates/pi/tests/node/offline-settings.test.mjs
```

Offline checks require cached locked dependencies; SDK discovery requires Node
on PATH or `OCTARIUM_NODE_PATH`. Keep one Cargo owner per checkout/target, actual
exits and complete logs. Compare source/resource destinations, file modes,
external lock records, test identities and assertions with the accepted live
baseline. Preserve serialization, generation/command order, close policy,
selection and retained resource identities. Virtual-window acceptance follows
[Quality Guidelines](../engineering/quality-guidelines.md).

## 7. Wrong and correct

Wrong: add `octarium-pi` as a dev dependency of domain to retain a protocol fixture.
Correct: keep pure reducer tests in domain and place the decoder/projection
integration assertions in Pi's `tests/domain_projection.rs`.

Wrong: keep `crates/x/src/owner.rs` and expose it as `mod stream_owner`
through `#[path = "owner.rs"]`.
Correct: name the file `stream_owner.rs`, or rename the module to `owner` and
update its callers; keep `#[path]` for test modules only.

Wrong: run root `cargo test` and report a workspace pass.
Correct: use the artifact runner with `cargo test --workspace --all-targets`
and the locked/offline, single-owner and serialized-test flags above.
