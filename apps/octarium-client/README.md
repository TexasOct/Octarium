# octarium-client
[Core index](../../docs/code-index/core/README.md)
Client side of a remote Backend: it opens one handshake per connection and moves
typed frames under the negotiated bounds. The crate exists so a future
`Backend` implementation can be written once and driven by any transport —
in-memory duplex in tests, TCP/TLS or QUIC in production.
The typed adapter (`RemoteBackend`) is deliberately not here yet: it needs the
operation DTOs that turn `octarium-api` commands, queries and snapshots into wire
values. Until those exist this crate stops at the connection boundary.
| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-client`; depends on `octarium-protocol` and `octarium-transport` |
| [src/lib.rs](src/lib.rs) | Module declarations, re-exports and the boundary rules |
## Module routes
| Source | Responsibility | Contract route |
| --- | --- | --- |
| [connection](src/connection.rs) | `Connection::open` handshake, typed `send`/`receive`, `ConnectionError` | [Remote protocol decisions](../../docs/plans/10-04-define-remote-protocol/decisions.md) |
## Rules
- The caller owns the thread `receive` blocks on. `Connection` never spawns a
  reader, so the adapter decides where the blocking read runs.
- Frames are always encoded and decoded with the negotiated limits, never with a
  local default: a peer cannot widen its own bound after `Ready`.
- An oversized frame is refused before it reaches the transport. The lane stays
  usable, which is what the adapter needs to report a bounded failure instead of
  dropping the connection.
- Protocol values stay wire values. `octarium-api` types are mapped before they
  enter this crate and after they leave it.
- A refusal is a completed handshake: `Connection::open` returns
  `HandshakeError::Refused`, not a transport failure.
## Tests and check entrypoints
| Entry | What to inspect |
| --- | --- |
| [connection tests](src/connection/tests.rs) | Handshake over a duplex lane, typed frame round-trip, local refusal of an oversized frame with the lane still open, server refusal surfaced without a session |
Run from the workspace root:
```sh
cargo check -p octarium-client --all-targets --locked --offline
cargo clippy -p octarium-client --all-targets --all-features --locked --offline -- -D warnings
cargo nextest run -p octarium-client --lib
```
Formatting and combined workspace checks remain in the root README.
