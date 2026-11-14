# octarium-quic

QUIC transport adapter for the remote backend connection. It sits beside
`octarium-transport`: the `Transport` trait and shared handshake driver live there,
while this crate owns the endpoint, TLS identity, optional client authentication,
enrollment primitives and framed lanes. It does not know business operations:
`octarium-protocol` owns frames and the handshake, and `octarium-wire` owns payloads.

The current slice exposes the control handshake and independent request /
subscription streams. Business dispatch, bulk stream policy, recovery and the server
application are later steps.

| Entry | Purpose |
| --- | --- |
| [src/lib.rs](src/lib.rs) | Boundary rules and re-exports |
| [src/identity.rs](src/identity.rs) | Server identity, SPKI pinning, client CA and certificate issuance |
| [src/endpoint.rs](src/endpoint.rs) | QUIC server/client endpoint configuration |
| [src/session.rs](src/session.rs) | Control handshake and independent stream opening |
| [src/stream.rs](src/stream.rs) | `QuicStream`: one framed lane implementing `octarium_transport::Transport` |
| [src/error.rs](src/error.rs) | Typed QUIC errors |
| [src/tests.rs](src/tests.rs) | SPKI pin, PinnedServerVerifier, optional/mTLS client auth, TLS exporter, handshake, 256 KiB frames, request/subscription/control routing |

## Rules

- ALPN is the current protocol identifier (`octarium`, protocol 4); 0-RTT and datagrams are
  disabled.
- The server certificate is verified by an SPKI pin, not the public Web PKI.
- Client authentication is optional at TLS level; the application decides whether
  a certificate-less connection may enroll only. `QuicServer::accept` does not make
  that policy decision.
- A `QuicStream` moves one complete protocol frame per `receive`; it never splits or
  merges frames.
- The per-stream adapter may block on QUIC flow control in `send`. The bounded
  writer for the application link will report `Backpressure` instead.
- `QuicStream` is a synchronous bridge: call it from the application's worker threads,
  not from inside the Tokio runtime that drives the endpoint.
- QUIC stream identifiers never cross into `octarium-wire`.

## Checks

```sh
cargo ck -p octarium-quic
cargo nextest run -p octarium-quic --lib
```
