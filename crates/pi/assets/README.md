# Pi runtime assets

[Crate owner and Rust module routes](../README.md)

These are canonical production ESM `.mjs` sources. Rust embeds them through
[`src/assets.rs`](../src/assets.rs); distributed MiniPi does not read repository
`scripts/` or `tools/` files. No TypeScript build step is required.

| Asset | Responsibility |
| --- | --- |
| [offline-settings.mjs](offline-settings.mjs) | Session-free SDK discovery and read-only catalog/history helpers |
| [app-bridge.mjs](app-bridge.mjs) | Explicit Pi extension entry composing liveness and observation |
| [liveness.mjs](liveness.mjs) | Existing owner-scoped liveness host; observation has no retirement authority |
| [subagents_bridge.mjs](subagents_bridge.mjs) | Documented producer status/notification reconciliation, extension commands and widget transport |
| [observer-parent.mjs](observer-parent.mjs) | Independent capture owner and private bounded socket; integration is injected |
| [subagents-registration.mjs](subagents-registration.mjs) | Thin optional adapter to the documented required-child-extensions export |
| [observer-child.mjs](observer-child.mjs) | Observe its own Pi lifecycle/messages and public persistence receipts |

## Runtime ownership

`process::LivenessBridge` materializes one private process lease and cleans the
same inventory after its last process owner. Pi receives `app-bridge.mjs` as an
explicit absolute extension path; ambient discovery does not recognize `.mjs`.
Node starts the SDK directly: no `--import`, source transformation, plugin version
hash, private Map wrapping, runner argv rewrite or observer `NODE_OPTIONS`.

The optional plugin integration resolves only its documented
`pi-subagents/required-child-extensions` export, anchored to the registered
`subagent` tool's public `sourceInfo.path`. It does not guess a global package
root, deep-import `src`/`bundle`, or install a package. Missing provenance/export,
duplicate registration or transport setup failure disables this optional capture
and leaves stock inventory/normal execution available. Required-extension load
errors still follow the producer's own public launch policy; observer event
handlers themselves never veto execution.

Child extension paths can be retained by detached/nested launches. The owner
publishes immutable private modules/wrappers under
`~/.cache/minipi/observer-extensions/<source-digest>/`, verified before reuse,
with a finite 1,024-file per-source quota. Parent close revokes the socket/token,
not the durable path; retained paths are not deleted while launch lifetime is
unknown. Quota failure is explicit degradation, never eviction of a live grant.
This cache does not grant execution or filesystem-read authority. Post-parent-exit
streaming and reconnect are not implemented.

The parent socket uses a private directory and token, one capture per connection,
authentication deadline, bounded frames and retained memory. A disconnect retains
last-known state, never invents successful completion. Inline branch history has
no `sessionFile` or final execution boundary. Canonical IDs come from public
`turn_end` receipts checked against actual entries; no text/name/time joins.

The SDK helper resolves from the selected workspace/runtime; extraction must not
become a new SDK/settings resolution root. See the
[public extension contract](../../../docs/spec/sessions/subagent-observation-contract.md#public-extension-observation).

## Tests and tooling

```sh
node --test crates/pi/tests/node/*.test.mjs
node --test crates/pi/tests/node/installed/*.test.mjs
TMPDIR=/tmp node --test --test-concurrency=1 crates/pi/tests/node/native/*.test.mjs
```

`observer-extension.test.mjs` covers public registration, receipts, bounded
history, backpressure, framing, disconnects and stock notification refresh.
The installed control exercises actual SDK extension loading and an offline
fixture provider through an unchanged stock producer, not a real-model/native
Desktop acceptance run. Configure `MINIPI_PI_SDK_PATH` and
`PI_SUBAGENTS_CURRENT_ROOT` for another installed SDK/producer; absence skips that
control. Other SDK catalog controls retain their explicit environment gates.

Superseded observer source transformations, patch installers/manifests and their
exclusive tests/helpers are deleted, not retained under a legacy directory.
`source-layout.test.mjs` guards ESM ownership and no production source injection.
Frozen historical receipts and provenance are not executable alternatives and
keep their original paths/hashes.

Native capture tooling is separately owned by
[`tools/native-fixtures/`](../tools/native-fixtures/README.md). Shared agent
operations remain in `minipi-agent`; other agents own their own resources.
