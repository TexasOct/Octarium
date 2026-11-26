# octarium-client

The desktop client package. Produces one `octarium-ui` binary that runs the same NSH app on
either platform host: AppKit by default, or the GPUI Fast host when built with the `gpui`
feature (`--no-default-features --features gpui`).

**Layer**: L5 composition root. This is the only package that depends on every UI feature
crate; its graph excludes the backend execution crates.

## Entry points

| Path | Owns |
| --- | --- |
| `main.rs` | the single binary entry; the `appkit`/`gpui` host features select which host runs |
| `lib.rs` | `Connection`, `RemoteClient`, `RemoteWorkspace`, `RemoteBackend` framing boundary, plus the two crate-root NSH entries the generated `nsh` workspace calls |
| `ipc/` | daemon connection, typed backend adapters, files/Git/PTY lanes, unix + remote dial |
| `daemon/` | offline daemon registrations; worker-only connect flow |
| `runtime/` | app runtime composition: acquisition, admission, observation intake, snapshot publication |
| `preferences.rs` | client-owned preference bootstrap and document decoding |
| `logging.rs` | client logging instance |
| `nsh/` | NSH implementation: app, windows, pages, launch |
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
- `lib.rs` exposes `#[native_components(macos)] app_components`, the native component set, and
  `#[native_module("octarium-client/native")] native`, an empty UI set: the app draws its own Rust
  root and ships no TSX screens, but `nsh.json` names this crate as the app's Rust crate, so the
  generated workspace needs both entries to build (`nsh build`).

Source-level boundary guards live in `tests/architecture.rs`.

## Verify

```sh
cargo nextest run -p octarium-client --lib
cargo check -p octarium-client --all-targets
```
