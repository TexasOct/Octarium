# Octarium

Octarium is a desktop UI for local coding-agent sessions. Run it from the workspace root:

```sh
cargo build --locked -p octarium-client -p octarium-daemon -p octarium-supervisor \
  --bin octarium-ui --bin octarium-daemon --bin octarium-supervisor
cargo run --locked --bin octarium-ui
```

The workspace defaults to `apps/octarium-client`, which owns `octarium-ui`,
native window wiring, rendering and client-only preferences/drafts. The adjacent
`octarium-daemon` owns backend storage, agent products, sessions, workspace files,
Git and PTYs. Development startup uses the unified daemon manager and adjacent
`octarium-supervisor` to start the local daemon on demand, including after a
refused stale socket. Control and workspace reconnections share that authority;
failed business operations are never replayed. The supervisor survives UI exit,
but is not yet a login service or safe update controller. Explicit external
connections are attach-only. Remote management is deferred. There is no separate
`octarium-desktop` or `builtin-agents` crate. Current NSH views live in the client
and the `octarium-ui-sessions`, `octarium-ui-subagents`, `octarium-ui-files`,
`octarium-ui-settings` and `octarium-ui-terminal` feature crates; their READMEs
separate mounted features from pending migration and native acceptance.
The former GPUI native-width targets are no longer registered. The former
`ui-app`/`ui-shell`/`ui-workspace`/`ui-framework` crates were retired on 2026-11-11;
their consumed values live with the client App
([ledger](.archive/nsh-client-ui-boundary/README.md)).
`octarium-ui-message` retains the production transcript projection without GPUI;
`octarium-ui-text` now paints selectable rich text and bounded images with NSH.
Shared libraries sit below them: `octarium_ui_theme` in
`crates/ui/ui-theme` owns the Material theme identity, design tokens and the one NSH
style adapter, and `octarium_ui_syntax` in `crates/ui/ui-syntax` owns syntax resources with the retained
editor highlight adapter. Legacy GPUI reference sources have been removed;
Git history retains them, not a supported rollback product. The NSH UI lives in `apps/octarium-client/src/nsh/`
and reuses production behavior owners instead of maintaining a parallel message
projection. Source-level UI architecture guards live in
`apps/octarium-client/tests/architecture.rs`; they do not establish NSH acceptance.

The other libraries own the capabilities used by the UI:

- `octarium-domain`: session projections, workspace identities, and persisted appearance identities.
- [`octarium-agent-protocol`](crates/agent-protocol/README.md): neutral profile, registry/factory, runtime, catalog and optional feature ports. The daemon composes Pi, Codex and ACP products; shared business libraries and the normal client graph exclude concrete adapters.
- `octarium-pi`: Pi protocol, subprocess I/O, saved history, and offline SDK discovery.
- [`octarium-codex`](crates/codex/README.md): native App Server adapter, selectable through the project agent-first picker. Opaque native identity, public resume/history and fixture coverage exist; real-provider parity and native Desktop acceptance remain open.
- [`octarium-daemon`](apps/octarium-daemon/README.md): authenticated IPC, store ownership and execution resources; `octarium-host`, `octarium-service`, `octarium-sessions` and `octarium-store` provide the underlying headless mechanisms.
- [`octarium-daemon-manager`](crates/daemon-manager/README.md) and [`octarium-supervisor`](apps/octarium-supervisor/README.md): unified local lifecycle, process ownership, backend binding and bounded crash recovery; no remote management or unsafe automatic updates.
- [`octarium-client`](apps/octarium-client/README.md): native UI plus a separately buildable headless IPC client. Its graph excludes local backend/agent/process executors. The former independent `octarium-client-daemon-tests` suite has been retired; the remaining wrapper's explicit-command mode prepares daemon/supervisor artifacts, not a replacement integration suite.
- `octarium-i18n`: typed messages and embedded Fluent catalogs.
- [`octarium-logging`](crates/logging/README.md): standalone safe client logging, paired text/JSONL storage, temporary diagnostics and health; injected into Desktop/Pi/Backend/UI owners. The [logging task is archived](.archive/unified-client-logging/archive-note.md) with logging-only acceptance and separate whole-product/native limits.

`octarium-ui` now starts the NSH implementation in the existing client package;
there is no separate NSH application or workspace. Default startup reuses the
existing daemon manager and companion binaries; `--socket PATH` is attach-only.
The current UI supports registered-workspace/session observation, structured
transcript rows, local text drafts, explicit Send and permission responses, but
is not yet full-session or native acceptance. It currently supports macOS only;
Linux/mobile support must not be inferred from the former GPUI packaging pipeline.
See the [NSH implementation boundary](apps/octarium-client/src/nsh/README.md).
On macOS, `octarium-ui` runs the NSH App on the
[GPUI Fast host](apps/octarium-client/README.md#gpui-fast-host-macos) by default,
retaining AppKit native surfaces for the composer and terminal.
The legacy GPUI rollback executable has been removed. Migrating its remaining feature
owners must preserve their behavior using NSH equivalents; removing a toolkit
dependency is not permission to discard functionality.

Project contracts and design references are indexed in [docs/README.md](docs/README.md).

## 验证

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
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

These commands intentionally omit `-j`: Cargo uses the host's configured job
count (a host-level `[build] jobs` override, otherwise the available cores).
Tests stay serial through `--test-threads=1`. The wrapper's `-- <command>` mode
first builds daemon and supervisor artifacts and supplies their absolute paths
as `OCTARIUM_TEST_DAEMON` and `OCTARIUM_TEST_SUPERVISOR` to that command.
Its default mode still selects the retired `octarium-client-daemon-tests` package:
do not use bare invocation, `--features ui-tests` or its old target filters as
current validation. Restoring cross-process coverage requires a separately
registered suite; current package tests do not establish equivalent coverage.

Offline commands require the locked dependencies in the Cargo cache. SDK discovery
tests require Node, either on `PATH` or selected with `OCTARIUM_NODE_PATH`.
Headless NSH tests and historical GPUI virtual-window receipts do not establish
native OS interaction or visual acceptance.

### 结构性质量（rustqual）

`rustqual.toml` calibrates the analyzer to this codebase; existing debt is
frozen in the committed `rustqual-baseline.json`, so the gate reports
regressions instead of re-listing it. The overall score amplifies each
dimension's deficit by the number of active weights — treat it as a trend, and
read the per-dimension deltas.

```sh
rustqual . --no-fail --compare rustqual-baseline.json --fail-on-regression --fail-on-warnings
rustqual . --no-fail --save-baseline rustqual-baseline.json   # refresh after paying debt down
```

`--no-fail` is required: without it any pre-existing finding fails the run, and
`--fail-on-regression` only adds the regression gate on top. For one crate, pass
the root config explicitly, since config lookup starts at the analyzed path:
`rustqual crates/<name> -c rustqual.toml`.

## 打包和发布

`cargo rel` / `cargo build --release` are optimized local/QA builds with limited
function/line debug information (`debug = 1`), no symbol stripping, and packed
split debug information. On macOS, keep each executable together with its
matching `target/release/<binary>.dSYM` for `sample`, Instruments, LLDB or `atos`;
check both UUIDs with `xcrun dwarfdump --uuid`. Optimizations remain enabled, so
inlining/elimination can still obscure individual frames and locals are omitted.
Preserve the executable/dSYM pair before another build and record its source/build
identity for comparisons. Existing running processes do not acquire new symbols
or code from a rebuild; restart explicitly when ready, not during measurement.
`cargo ship` and packaging use the size-focused `dist` profile, which explicitly
keeps debug information disabled and strips symbols; this does not change logging
verbosity or the shipped artifact policy.

The current UI supports macOS only. Build internal macOS arm64 `.app`/`.dmg` with
`python3 packaging/distribute.py` on that native target. Historical Linux packaging
support does not establish a supported NSH Linux executable. Packages contain
`octarium-ui` and its adjacent `octarium-daemon` and `octarium-supervisor` companions;
users supply compatible Node, Pi agent newer than 1.2.0, and plugins. See the
[packaging distribute script](packaging/distribute.py) for prerequisites and
[macOS release setup and native acceptance](packaging/macos-release.md).

## 子代理观察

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
