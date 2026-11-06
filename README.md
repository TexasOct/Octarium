# Octarium

Octarium is a desktop UI for local coding-agent sessions. Run it from the workspace root:

```sh
cargo run --locked --bin octarium-ui
```

The workspace defaults to `apps/octarium-desktop`, which owns the launch binary and
the window/native launch wiring. The platform native width checks are
`octarium-ui-theme`'s `harness = false` targets `native_markdown_width` and
`native_input_width` in `crates/ui-theme/tests/`. Feature crates own the GPUI views
and application composition: `octarium-ui-app`, `octarium-ui-shell`,
`octarium-ui-workspace`, `octarium-ui-sessions`, `octarium-ui-subagents`,
`octarium-ui-files`, `octarium-ui-settings`, `octarium-ui-terminal`, `octarium-ui-text`
and `octarium-ui-message`. Shared libraries sit below them: `octarium_ui_theme` in
`crates/ui-theme` owns the Material theme identity and design tokens,
`octarium_component` in `crates/ui-component` owns the shared widgets,
`octarium_ui_framework` in `crates/ui-framework` owns docking and window hosting,
and `octarium_ui_syntax` in `crates/ui-syntax` owns syntax resources with the retained
editor highlight adapter. UI architecture checks live in
`crates/ui-framework/tests/`.

The other libraries own the capabilities used by the UI:

- `octarium-domain`: session projections, workspace identities, and persisted appearance identities.
- [`octarium-agent-protocol`](crates/agent-protocol/README.md): neutral profile, registry/factory, runtime, catalog and optional feature ports. Desktop injects Pi and Codex registrations; Backend owns project defaults, immutable session bindings and implementation dispatch. Backend/UI production graphs exclude concrete adapters.
- `octarium-pi`: Pi protocol, subprocess I/O, saved history, and offline SDK discovery.
- [`octarium-codex`](crates/codex/README.md): native App Server adapter, selectable through the project agent-first picker. Opaque native identity, public resume/history and fixture coverage exist; real-provider parity and native Desktop acceptance remain open.
- `octarium-backend`: local file services, retained session state, persistence, workspace policy, and service construction.
- `octarium-i18n`: typed messages and embedded Fluent catalogs.
- [`octarium-logging`](crates/logging/README.md): standalone safe client logging, paired text/JSONL storage, temporary diagnostics and health; injected into Desktop/Pi/Backend/UI owners. The [logging task is archived](.archive/unified-client-logging/archive-note.md) with logging-only acceptance and separate whole-product/native limits.

Project contracts and design references are indexed in [docs/README.md](docs/README.md).

For the edit/compile inner loop, check only the package you touched. Avoid
`--all-targets` there: it builds every integration-test binary and is the most
expensive way to get feedback.

```sh
cargo ck -p <crate>     # cargo check --message-format=short
cargo ckt -p <crate>    # include that package's test targets
```

Run scoped tests with nextest (`test-threads = 4` in
`.config/nextest.toml`; `-j num-cpus` for speed, `-j 1` if a suite shares fixed
OS resources). Doctests still need `cargo test --doc`:

```sh
cargo nextest run -p <crate> --lib
```

Cold builds in fresh worktrees or CI can set `RUSTC_WRAPPER=sccache`; local
incremental builds do not benefit from it.

Run the full workspace checks before hand-off or publishing:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

These commands intentionally omit `-j`: Cargo uses the host's configured job
count (a host-level `[build] jobs` override, otherwise the available cores).
Tests stay serial through `--test-threads=1`.

Offline commands require the locked dependencies in the Cargo cache. SDK discovery tests require Node, either on `PATH` or selected with `OCTARIUM_NODE_PATH`. UI acceptance tests use GPUI virtual windows; native OS interaction requires separate verification.

Build internal macOS arm64 `.app`/`.dmg` and Linux x86_64 `.deb`/`.AppImage` with
`python3 packaging/distribute.py` on the native target. Packages contain Octarium only;
users supply compatible Node, Pi agent newer than 1.2.0, and plugins. See the
[packaging runbook](docs/plans/desktop-distribution/packaging.md) for prerequisites,
manual upgrades, signing, artifact CI and outstanding native acceptance. Formal
macOS arm64 tag builds use a separate protected workflow that creates a draft
release only; see [release setup and native acceptance](docs/plans/desktop-distribution/macos-release.md).

Subagent observation runs as Octarium-owned Pi extensions, without rewriting a
plugin's source, installing module-loader hooks, or pinning bundle filenames.
The parent queries documented status/RPC notifications; the public
`pi-subagents/required-child-extensions` export loads a session-local observer
into native children when available. Missing integration leaves native inventory
readable and reports partial coverage. The installed SDK/stock-producer control
currently exercises Pi 1.4.0 and pi-subagents 0.84.0; this is evidence, not a
version-equality gate. Start a fresh Pi runtime to load changed extensions.

```sh
node --test crates/pi/tests/node/installed/*.test.mjs
```

Independent captures use their own session/capture identities, not guessed
plugin run/attempt links. Native inventory keeps stock caps/omitted counters.
Exact execution outcomes, external-runner streams, delegated task attribution,
exact fork/attempt history boundaries and post-parent-exit streaming are not
claimed. See the [public extension contract](docs/spec/sessions/subagent-observation-contract.md#public-extension-observation).
The superseded source-transforming observers, patch installers/manifests and
patch-only tests have been deleted, not retained as an alternate implementation.
All project-owned JavaScript uses ESM `.mjs`. Pi runtime assets live in
`crates/pi/assets/` and Node controls/support in `crates/pi/tests/`; the Rust
source tree contains no scripts. Fork-bound native capture tools are deleted.
The installed public-observer scenarios cover foreground, detached and nested
sessions using an offline provider, not real-model or native Desktop acceptance.
Use `OCTARIUM_REQUIRE_PUBLIC_OBSERVER=1` to fail rather than skip missing installed
prerequisites.
