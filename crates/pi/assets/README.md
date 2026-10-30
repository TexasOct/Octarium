# Pi runtime assets

[Crate owner and Rust module routes](../README.md)

These are canonical production sources, not repository maintenance scripts.
Rust embeds them through [`src/assets.rs`](../src/assets.rs); a distributed
MiniPi binary does not read the checkout's `scripts/` directory.

| Asset | Pi-specific responsibility |
| --- | --- |
| [offline-settings.mjs](offline-settings.mjs) | Session-free Node/SDK discovery, read-only catalog and legacy history normalization |
| [app-bridge.mjs](app-bridge.mjs) | Explicit Pi extension entry composing both app extensions |
| [liveness.mjs](liveness.mjs) | Pi extension publishing owner-scoped session liveness |
| [subagents_bridge.mjs](subagents_bridge.mjs) | Pi extension transporting subagent observation, inspection and controls |
| [subagents_preload.mjs](subagents_preload.mjs) | Process-private loader hooks, guarded producer adaptation and durable detached-runner asset publication |
| [pi-subagents-monitoring.mjs](pi-subagents-monitoring.mjs) | Structured observation of foreground/detached producer facts |
| [patch-pi-subagents-monitoring-current.mjs](patch-pi-subagents-monitoring-current.mjs) | Version/hash-guarded source transformation used by the preload; optional installer for isolated copies |
| [pi-subagents-monitoring-current.patch.json](pi-subagents-monitoring-current.patch.json) | Reviewed producer version, source hashes and observer hash |

## Runtime ownership

`process::LivenessBridge` materializes the bridge inventory into one private
lease directory and removes the same inventory after the last process lease.
All owned scripts use ESM `.mjs`, without a TypeScript build step. Pi receives
`app-bridge.mjs` by explicit absolute path: its ambient directory discovery does
not recognize `.mjs`. The installed-SDK startup control loads this exact entry.
Extracted basenames and sibling layout
are part of the runtime contract: preload/patcher imports use `import.meta.url`.
Do not split those siblings without changing extraction and detached publication
together. Partial materialization is cleaned through the same lease owner.

Detached runners can outlive the parent. Their preload points at immutable,
content-addressed private cache assets, never the temporary parent lease or this
source directory. Do not alter cache lifetime, permissions, hash gates, version
refusals or runner argv as part of a source move. Observation never patches the
user's global installation. The root
[`scripts/patch-pi-subagents-monitoring-current.mjs`](../../../scripts/patch-pi-subagents-monitoring-current.mjs)
only forwards the optional repository CLI and exports to this implementation.

The SDK helper is embedded and evaluated with the selected workspace/runtime;
its source directory must not become a new SDK/settings resolution root.

## Tests and tooling

Direct resource controls live in [`tests/node/`](../tests/node/):

```sh
node --test crates/pi/tests/node/*.test.mjs
node --test crates/pi/tests/node/installed/*.test.mjs
TMPDIR=/tmp node --test --test-concurrency=1 crates/pi/tests/node/native/*.test.mjs
```

Installed-producer/SDK checks require their documented installations; optional
installed-SDK controls skip without `MINIPI_PI_SDK_PATH`. See the
[subagent contract](../../../docs/spec/sessions/subagent-observation-contract.md)
and [settings contract](../../../docs/spec/sessions/session-settings-contract.md).
On macOS, use a short temporary root for Unix sockets and run native controls
serially: they probe real PID/executable/cwd identity under fixed deadlines.
Concurrent suites can produce transient identity-probe refusals; never weaken
those checks to make a relocation pass.

Native capture tooling lives under [`tools/native-fixtures/`](../tools/native-fixtures/README.md);
its synthetic unit tests are not native execution acceptance. Historical
0.81.0 controls live under `tests/node/legacy/` and require an explicit compatible
producer copy; do not include them in the ordinary current-producer suite.
`source-layout.test.mjs` guards placement, ESM suffixes and observer hashes.
The hash-pinned observer and patcher are excluded from automatic formatting by
`.prettierignore`; changing reviewed bytes requires compatibility review, not
merely regenerating a hash to silence a failure. Frozen capture provenance and
historical receipts retain their original paths/hashes.

Shared agent operations belong to `minipi-agent`, not these assets. A new agent
owns its own protocol resources rather than importing Pi extensions.
