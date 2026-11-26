# octarium-acp

ACP client connections over the official `agent-client-protocol` SDK. Maps accepted ACP
updates onto the same `SessionEvent` vocabulary used by the other adapters.

**Layer**: agent adapter. Uses the SDK's `process` feature for spawn helpers while
owning process shutdown and reaping.

## Entry points

| Module | Owns |
| --- | --- |
| `connection.rs` | typed connection, prompt receipts, cancellation, event wake, bounded application queue |
| `driver.rs` | ordered SDK startup/config/mode callbacks, concurrent prompt/cancel, terminal custody |
| `stream/` | update-to-event projection |
| `permissions/` | SDK responders, bounded pending decisions, deadlines, consumer cancellation |
| `process.rs` | owned child/process-group termination and child wait |
| `history.rs` | history mapping |
| `storage.rs` | native storage references |
| `agent/runtime.rs` | per-session connection, load/history and installed run state |
| `agent/product.rs` | product key, native store and captured process authority |
| `agent.rs` | the neutral port implementation |

## Boundaries

- The SDK owns JSON-RPC, request correlation and stdio; this crate owns the process
  lifetime and the product-level policy.
- One ACP client serves several products. `Product` carries only the native
  facts the neutral port needs: opaque locator namespace, the store that process
  authority is captured against, and model/command provenance. Registration
  profiles (display name, capabilities, launch command) stay with the product.
- Terminal custody is reserved and bounded; a late reply never revives a cancelled
  prompt.
- Neither the ACP server nor the underlying agent is installed by this crate.
- Codex ACP: `codex-acp` on `PATH` or `OCTARIUM_CODEX_ACP_PATH`.
- Antigravity: `agy` on `PATH` or `OCTARIUM_AGY_PATH`, launched as `agy acp` and
  reusing the CLI's cached sign-in.
- A slow handshake is prepared outside the runtime writer lock
  (`prepare_start`/`install_start`); only installation is serialized with other
  sessions.
- A real-server control is evidence for one version pair, not acceptance for the
  current UI.

Overview: [Agent](../../docs/business/agents.md).

## Verify

```sh
cargo nextest run -p octarium-acp --lib
```
