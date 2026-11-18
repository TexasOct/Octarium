# octarium-transport

[Core index](../../docs/code-index/core/README.md)

Frame transport and opening handshake for a remote Backend connection. A transport
moves one complete, already-encoded frame per call; the session driver borrows the
transport to run the `Hello`/`Ready` exchange exactly once. This crate holds no
service operations, no request bookkeeping and no UI types, so `octarium-client` can
drive any transport with the same code.

The in-memory duplex exists for loopback tests and for running the public
`octarium-api` semantics against the same client code path. This crate owns the
trait, the local Unix/in-memory lanes and the shared handshake driver. Remote
adapters live in their own crates: TCP/TLS and QUIC implement the same trait as
separate authenticated lanes, not a second message protocol. Keeping `quinn`,
`rustls` and Tokio out of this crate lets local daemon builds avoid the async
network stack. The local endpoint profile, socket path and token are owned by
`octarium-bootstrap`.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-transport`; depends on `octarium-protocol` and `libc` only |
| [src/lib.rs](src/lib.rs) | Module declarations, re-exports and the boundary rules |

## Contract

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [lane](src/lane.rs) | `FrameLane` owns explicit reader/writer/cancel handles; `DuplexTransport` adapts native I/O without requiring socket cloning in IPC drivers | This README |
| [transport](src/transport.rs) | `Transport` trait: blocking frame I/O, optional timeout/cancel hooks, typed `TransportError` | [Remote protocol decisions](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [session](src/session.rs) | `connect`/`accept` handshake driver, negotiated `Session`, `HandshakeError` | [Remote contracts](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |

## Implementations

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [lanes](src/lanes.rs) | Re-exports the concrete `Transport` implementations; no protocol logic | [Remote protocol decisions](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [lanes/memory](src/lanes/memory.rs) | `duplex(bound)` bounded in-memory lane pair with backpressure, independent cancellation and peer-drop wakeup; ordinary peer drop preserves queued frames | [Remote contracts](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [lanes/unix](src/lanes/unix.rs) | `UnixAcceptor::bind` (0700 dir / 0600 socket, stale-socket replacement), `connect`, `UnixTransport` frame IO | [Remote protocol decisions](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |

## Rules

- Concurrent IPC drivers consume `FrameLane`; `Transport` has no clone hook. Its
  adapter must provide bounded writes and cancellation that wakes both directions
  independently of the writer lock. `UnixTransport::into_lane` owns socket
  duplication; other adapters may supply independent non-cloneable handles.
  This is one lane, not a universal stream/multiplexing framework.
- One frame per call. A transport never splits a header from its payload, so the
  caller's buffer equals the frame the peer encoded.
- In-memory `send` reports `Backpressure`. Unsplit Unix setup uses blocking
  write/flush. Split Unix lanes use nonblocking sockets with readiness polling.
  Production business/output writers use `send_frame`: it asks `send_from` for
  nonblocking progress, waits on `wait_writable` for `Backpressure`, and resumes at
  the exact byte offset. Each frame has one 10-second deadline, including time
  spent waiting for the peer. `WriteTimeout` records the written prefix length
  and requires lane closure because the peer may already hold a partial frame.
  Unix lanes poll `POLLOUT` during backpressure. Cancellation through `shutdown`
  wakes the wait. `send_frame_interruptible` also checks the caller's authority
  flag during backpressure in readiness waits capped at 25 ms. Adapters implement
  their own I/O guarantees for the optional timeout and cancellation hooks.
- `receive` blocks: the caller owns the thread it waits on. Callers run these
  paths off the UI thread and report progress through their own channels.
- [output](src/output.rs) provides an explicitly injected `OutputConnector` and
  coalesced `OutputSignal`. `OutputLane` re-exports `FrameLane`: PTY keeps its own
  connector and protocol semantics, not a duplicate I/O ownership type.
  `UnixOutputConnector` opens another connection to the same listener, obtains
  handles through `into_lane`, then sends OutputBind. A failed Bind cancels that
  lane without retrying the single-redemption grant.
  Windows Named Pipe and remote QUIC output adapters are not implemented here.
- `accept_first_frame` continues a business handshake after a listener classifier
  has already read Hello; OutputBind does not create another business origin.
- The handshake consumes the transport and returns the negotiated session, so no
  caller can send a frame before `Ready` was accepted. `Session` carries the
  negotiated limits and highest common payload schema.
- Admission runs after the peer's `Hello` reached this process (credentials or
  policy may still refuse it), and refusals travel as a `Refuse` frame rather than
  a dropped connection.
- Bounds come from the negotiated `Limits`, not from transport-local constants.
- The Unix lane reads the 12-byte header before allocating and refuses a payload
  above `Limits::CEILING`; an empty read is `Closed`, a half frame is malformed.

## Tests and check entrypoints

| Entry | What to inspect |
| --- | --- |
| [memory tests](src/lanes/memory/tests.rs) | Both directions, bounded backpressure, cancellation of blocked reads, last-peer drain vs handle drop, capacity requirement |
| [unix tests](src/lanes/unix/tests.rs) | Paired-lane round trip, `0600` socket, stale vs live socket, close vs truncation, partial input survives splitting, actual write timeout and cancellation waking both blocked directions, nonblocking backpressure without a timeout error, and offset-resumed partial frames |
| [output tests](src/output/tests.rs) | Real Unix Bind/Ready/credit exchange through the shared lane; failed Bind cancels independently and preserves the original error |
| [session tests](src/session/tests.rs) | Symmetric negotiated session, client-side version/limit refusal, server refusal delivery, hello-first ordering, oversized header refusal before payload |

Run from the workspace root:

```sh
cargo check -p octarium-transport --all-targets --locked --offline
cargo clippy -p octarium-transport --all-targets --all-features --locked --offline -- -D warnings
cargo nextest run -p octarium-transport --lib
```

Formatting and combined workspace checks remain in the root README.
