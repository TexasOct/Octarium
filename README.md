# MiniPi

MiniPi is a desktop UI for local Pi sessions. Run it from the workspace root:

```sh
cargo run --locked --bin minipi-ui
```

The workspace defaults to `apps/minipi-desktop`, which owns the launch binary and the `markdown-native-fixture` example. The `minipi_ui` library lives in `crates/ui` and owns GPUI views, application composition, theme tokens, and UI tests.

The other libraries own the capabilities used by the UI:

- `minipi-domain`: session projections, workspace identities, and persisted appearance identities.
- `minipi-pi`: Pi protocol, subprocess I/O, saved history, and offline SDK discovery.
- `minipi-backend`: local file services, retained session state, persistence, workspace policy, and service construction.
- `minipi-i18n`: typed messages and embedded Fluent catalogs.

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
manual upgrades, signing, artifact CI and outstanding native acceptance.
