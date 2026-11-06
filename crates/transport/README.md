# octarium-transport

[Core index](../../docs/code-index/core/README.md)

Frame transport and opening handshake for a remote Backend connection. A transport
moves one complete, already-encoded frame per call; the session driver borrows the
transport to run the `Hello`/`Ready` exchange exactly once. This crate holds no
service operations, no request bookkeeping and no UI types, so `octarium-client` can
drive any transport with the same code.

The in-memory duplex exists for loopback tests and for running the public
`octarium-api` semantics against the same client code path. TCP/TLS and, later, QUIC
implement the same trait; those connections are separate authenticated lanes, not
a second message protocol.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-transport`; depends on `octarium-protocol` only |
| [src/lib.rs](src/lib.rs) | Module declarations, re-exports and the boundary rules |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [transport](src/transport.rs) | `Transport` trait: blocking `receive`, non-blocking `send`, typed `TransportError` | [Remote protocol decisions](../../docs/plans/10-04-define-remote-protocol/decisions.md) |
| [memory](src/memory.rs) | `duplex(bound)` bounded in-memory lane pair with backpressure and closed detection | [Remote contracts](../../research/remote-contracts.md) |
| [unix](src/unix.rs) | `UnixAcceptor::bind` (0700 dir / 0600 socket, stale-socket replacement), `connect`, `UnixTransport` frame IO | [Remote protocol decisions](../../docs/plans/10-04-define-remote-protocol/decisions.md) |
| [session](src/session.rs) | `connect`/`accept` handshake driver, negotiated `Session`, `HandshakeError` | [Remote contracts](../../research/remote-contracts.md) |

## Rules

- One frame per call. A transport never splits a header from its payload, so the
  caller's buffer equals the frame the peer encoded.
- `send` reports `Backpressure` instead of blocking: a full lane is a caller
  condition, not a reason to stall a transport thread.
- `receive` blocks: the caller owns the thread it waits on. Callers run these
  paths off the UI thread and report progress through their own channels.
- The handshake consumes the transport and returns the negotiated session, so no
  caller can send a frame before `Ready` was accepted.
- Admission runs after the peer's `Hello` reached this process (credentials or
  policy may still refuse it), and refusals travel as a `Refuse` frame rather than
  a dropped connection.
- Bounds come from the negotiated `Limits`, not from transport-local constants.
- The Unix lane reads the 12-byte header before allocating and refuses a payload
  above `Limits::CEILING`; an empty read is `Closed`, a half frame is malformed.

## Tests and check entrypoints

| Entry | What to inspect |
| --- | --- |
| [memory tests](src/memory/tests.rs) | Both directions, backpressure on a full lane, closed detection, capacity requirement |
| [unix tests](src/unix/tests.rs) | Paired-lane frame round trip, `0600` socket and accept path, stale-socket replacement vs live refusal, clean close vs truncated header |
| [session tests](src/session/tests.rs) | Symmetric negotiated session, client-side version/limit refusal, server refusal delivery, hello-first ordering, oversized header refusal before payload |

Run from the workspace root:

```sh
cargo check -p octarium-transport --all-targets --locked --offline
cargo clippy -p octarium-transport --all-targets --all-features --locked --offline -- -D warnings
cargo nextest run -p octarium-transport --lib
```

Formatting and combined workspace checks remain in the root README.
