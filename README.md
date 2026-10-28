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
- `minipi-pi`: Pi protocol, subprocess I/O, saved history, and offline SDK discovery.
- `minipi-backend`: local file services, retained session state, persistence, workspace policy, and service construction.
- `minipi-i18n`: typed messages and embedded Fluent catalogs.
- [`minipi-logging`](crates/logging/README.md): standalone safe client logging, paired text/JSONL storage, temporary diagnostics and health; application integration is pending.

Project contracts and design references are indexed in [docs/README.md](docs/README.md).

Run checks across the workspace explicitly:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
```

Offline commands require the locked dependencies in the Cargo cache. SDK discovery tests require Node, either on `PATH` or selected with `MINIPI_NODE_PATH`. UI acceptance tests use GPUI virtual windows; native OS interaction requires separate verification.

Build internal macOS arm64 `.app`/`.dmg` and Linux x86_64 `.deb`/`.AppImage` with
`python3 packaging/distribute.py` on the native target. Packages contain MiniPi only;
users supply compatible Node, Pi agent newer than 1.2.0, and plugins. See the
[packaging runbook](docs/plans/desktop-distribution/packaging.md) for prerequisites,
manual upgrades, signing, artifact CI and outstanding native acceptance. Formal
macOS arm64 tag builds use a separate protected workflow that creates a draft
release only; see [release setup and native acceptance](docs/plans/desktop-distribution/macos-release.md).

For the local pi-subagents 0.81.0 desktop full-tree patch, run
`node scripts/patch-pi-subagents-full-tree.mjs` (optional package directory argument).
The patch is version/hash guarded, validates original backups even on repeat
installation, and supports `--restore`. Desktop launch enables full nested
ingestion before extensions load. Historical bounded registries reject full
projection because their missing facts cannot be recovered by this patch.
Existing Pi processes keep cached modules; use a fresh desktop process to adopt
it. See the [subagent contract](docs/spec/sessions/subagent-observation-contract.md#desktop-full-async-status-compatibility-pi-subagents-0810).
