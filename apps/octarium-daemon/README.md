# octarium-daemon
[Core index](../../docs/code-index/README.md)
The backend daemon: the only process that owns the local backend. It opens the
UI store and drafts, composes the built-in agents, hosts `LocalBackendOwner` and
advertises that backend's identity, epoch and limits over a Unix-domain socket.
Clients complete `Hello`/`Ready`, keep the lane with `Ping`/`Pong`, look the
backend up with `backend.info`, and are refused by name for any operation whose
schema is not served yet.
The daemon is thin on purpose. It composes crates that already exist
(`octarium-backend` for the owner, `octarium-builtin-agents` for the agent set,
`octarium-protocol` for the envelope, `octarium-transport` for framing and the
handshake) instead of growing its own wire code. `SIGTERM`/`SIGINT` start an
orderly shutdown: the accept loop stops, the owner drains within its deadline,
then the socket is removed.
| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-daemon` binary; depends on backend, builtin-agents, protocol, transport, anyhow |
| [src/main.rs](src/main.rs) | Argument parsing, socket binding, pollable accept loop, signal handling, per-connection serving |
| [src/host.rs](src/host.rs) | Opens the store, composes the agents, owns the backend and drains it on shutdown |
| [src/dispatch.rs](src/dispatch.rs) | `backend.info` answer; every other operation is refused by name |
## Module routes
| Source | Responsibility | Contract route |
| --- | --- | --- |
| [main](src/main.rs) | `--listen` path (default `$XDG_RUNTIME_DIR/octarium/daemon.sock`), private parent directory, pollable accept loop, signal-started shutdown | [Remote protocol decisions](../../docs/plans/10-04-define-remote-protocol/decisions.md) |
| [host](src/host.rs) | Backend ownership: store paths, built-in agents, workspace capacity, drained shutdown | [Backend services split](../../docs/plans/10-04-workspace-remote-refactor/backend-services.md) |
| [dispatch](src/dispatch.rs) | Operation routing: `backend.info` today, refusals by name for the rest | [Remote protocol decisions](../../docs/plans/10-04-define-remote-protocol/decisions.md) |
## Rules
- The socket directory is created and kept at `0700`; the socket itself is bound
  at `0600` by `octarium-transport`. A live socket is never stolen; a stale one is
  replaced.
- Every connection performs the handshake before any other frame. Admission is
  the local user for now; credentials arrive with the TCP/TLS transport.
- The backend identity is the owner's id with a start-time epoch, so a restarted
  daemon invalidates client caches instead of pretending to be the old process.
- The daemon owns execution and retention: a client never opens the same store,
  and the store is only written by the process holding the owner.
- The socket is bound only after the backend is owned, so a successful connect
  always reaches a daemon that can answer.
- Termination drains before exit. A connected client does not keep the process
  alive, and the socket file is removed on the way out.
- Unknown frame kinds are logged, not echoed: the daemon never fabricates a
  result for an operation it does not implement.
## Tests and check entrypoints
| Entry | What to inspect |
| --- | --- |
| [handshake test](tests/handshake.rs) | Starts the real binary on a temporary socket, connects with `octarium-client`, asserts the advertised identity/epoch, a `Ping`→`Pong` round trip, the `backend.info` answer with refused unknown operations, and a `SIGTERM` shutdown that leaves no socket behind |
Run from the workspace root:
```sh
cargo check -p octarium-daemon --all-targets --locked --offline
cargo clippy -p octarium-daemon --all-targets --all-features --locked --offline -- -D warnings
cargo nextest run -p octarium-daemon --lib --test handshake
```
Formatting and combined workspace checks remain in the root README.
