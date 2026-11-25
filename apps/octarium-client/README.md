# octarium-client

The desktop client package. Produces `octarium-ui` (NSH, default) and `octarium-ui-gpui`
(GPUI Fast host on macOS).

**Layer**: L5 composition root. This is the only package that depends on every UI feature
crate; its graph excludes the backend execution crates.

## Entry points

| Path | Owns |
| --- | --- |
| `main.rs` / `gpui_main.rs` | binary entry; both run the same NSH App |
| `lib.rs` | `Connection`, `RemoteClient`, `RemoteWorkspace`, `RemoteBackend` framing boundary |
| `ipc/` | daemon connection, typed backend adapters, files/Git/PTY lanes, unix + remote dial |
| `daemon/` | offline daemon registrations; worker-only connect flow |
| `runtime/` | app runtime composition: acquisition, admission, observation intake, snapshot publication |
| `preferences.rs` | client-owned preference bootstrap and document decoding |
| `logging.rs` | client logging instance |
| `nsh/` | NSH implementation: app, windows, pages, launch, diagnostics |
| `async_runtime.rs` | the client's async executor seam |

## Boundaries

- `Connection` never spawns; `RemoteClient` owns its single reader thread so interleaved
  responses reach the matching pending request.
- Frames are encoded and decoded with the negotiated limits, never a local default.
- The client opens no backend store and constructs no agent runtime; toolkits and
  synchronous IO never cross into the native UI thread.
- Feature owners keep their own state, originals and fences: session intents cross
  through the `ui-sessions` mailbox pair, Files/Git intents go to their `ui-files` actors.
- Explicit connections (saved profiles, `--socket`) are attach-only: no start, no
  restart, no process takeover.
- Registrations and leases are never persisted.

Source-level boundary guards live in `tests/architecture.rs`.

## Verify

```sh
cargo nextest run -p octarium-client --lib
cargo check -p octarium-client --all-targets
```
