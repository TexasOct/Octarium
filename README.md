# MiniPi

MiniPi is a desktop UI for local Pi sessions. Run it from the workspace root:

```sh
cargo run --locked --bin minipi-ui
```

The workspace defaults to `apps/minipi-desktop`, which owns the launch binary and
the window/native launch wiring. The platform native width checks are
`minipi-ui-theme`'s `harness = false` targets `native_markdown_width` and
`native_input_width` in `crates/ui-theme/tests/`. Feature crates own the GPUI views
and application composition: `minipi-ui-app`, `minipi-ui-shell`,
`minipi-ui-workspace`, `minipi-ui-sessions`, `minipi-ui-subagents`,
`minipi-ui-files`, `minipi-ui-settings`, `minipi-ui-terminal`, `minipi-ui-text`
and `minipi-ui-message`. Shared libraries sit below them: `minipi_ui_theme` in
`crates/ui-theme` owns the Material theme identity and design tokens,
`minipi_component` in `crates/ui-component` owns the shared widgets,
`minipi_ui_framework` in `crates/ui-framework` owns docking and window hosting,
and `minipi_ui_syntax` in `crates/ui-syntax` owns syntax resources with the retained
editor highlight adapter. UI architecture checks live in
`crates/ui-framework/tests/`.

The other libraries own the capabilities used by the UI:

- `minipi-domain`: session projections, workspace identities, and persisted appearance identities.
- [`minipi-agent`](crates/agent/README.md): neutral profile, registry/factory, runtime, catalog and optional feature ports. Desktop registers Pi; Backend/UI production graphs do not depend on the implementation.
- `minipi-pi`: Pi protocol, subprocess I/O, saved history, and offline SDK discovery.
- `minipi-backend`: local file services, retained session state, persistence, workspace policy, and service construction.
- `minipi-i18n`: typed messages and embedded Fluent catalogs.
- [`minipi-logging`](crates/logging/README.md): standalone safe client logging, paired text/JSONL storage, temporary diagnostics and health; injected into Desktop/Pi/Backend/UI owners. The [logging task is archived](.archive/unified-client-logging/archive-note.md) with logging-only acceptance and separate whole-product/native limits.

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

Offline commands require the locked dependencies in the Cargo cache. SDK discovery tests require Node, either on `PATH` or selected with `MINIPI_NODE_PATH`. UI acceptance tests use GPUI virtual windows; native OS interaction requires separate verification.

Build internal macOS arm64 `.app`/`.dmg` and Linux x86_64 `.deb`/`.AppImage` with
`python3 packaging/distribute.py` on the native target. Packages contain MiniPi only;
users supply compatible Node, Pi agent newer than 1.2.0, and plugins. See the
[packaging runbook](docs/plans/desktop-distribution/packaging.md) for prerequisites,
manual upgrades, signing, artifact CI and outstanding native acceptance. Formal
macOS arm64 tag builds use a separate protected workflow that creates a draft
release only; see [release setup and native acceptance](docs/plans/desktop-distribution/macos-release.md).

Keep pi-subagents on the current version; do not downgrade for a desktop patch.
The observation adapter currently supports stock **0.83.1**. MiniPi's Node launch
automatically preloads the hash-guarded adapter before configured extensions load.
It transforms only the process's loaded modules: no global package patch, downgrade
or settings rewrite is needed. Start a fresh Pi runtime from the rebuilt MiniPi;
existing processes cannot acquire a preload retroactively.

```sh
node --test crates/pi/tests/node/installed/*.test.mjs
```

The optional `scripts/patch-pi-subagents-monitoring-current.mjs` installer remains
for controlled standalone test copies and supports `--restore`. New releases
require a reviewed adapter; unknown versions remain executable but observation
reports unsupported rather than downgrading or guessing. Tests verify actual SDK
loading and runner propagation while leaving global package bytes unchanged.
Detached runners receive an explicit preload argv using immutable private assets
under `~/.cache/minipi/subagent-observer`, not an inherited observer `NODE_OPTIONS`.
Native inventory keeps its stock caps/omitted counters. See the
[current producer contract](docs/spec/sessions/subagent-observation-contract.md#current-producer-adoption-0831).
The older 0.81.0 full-tree/history scripts remain historical compatibility tools;
their version-specific controls are under `crates/pi/tests/node/legacy/`.
All project-owned JavaScript uses ESM `.mjs`. Pi runtime assets live in
`crates/pi/assets/`, Node controls/support in `crates/pi/tests/`, and native
capture tools in `crates/pi/tools/`; the Rust source tree contains no scripts.
