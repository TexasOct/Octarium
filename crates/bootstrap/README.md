# octarium-bootstrap

Daemon bootstrap profiles shared by the client and its daemons.

**Layer**: L1.

| Module | Owns |
| --- | --- |
| `local.rs` | private runtime directory, default socket, owner-only `0600` token |
| `remote.rs` | client-side remote profile: host/port and pinned server SPKI |

## Boundaries

- The client and daemon must derive the same default socket without either trusting a
  world-writable shared directory. Default is `$HOME/.octarium/run`.
- Token publication is atomic and owner-only; an explicit data root isolates its
  runtime socket too.
- TLS/QUIC identity, enrollment and transport stay in `octarium-quic`; process
  lifecycle stays in `octarium-daemon-manager`.
- No business operations, no daemon startup.

## Verify

```sh
cargo nextest run -p octarium-bootstrap --lib
```
