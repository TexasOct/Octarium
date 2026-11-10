# octarium-bootstrap

Daemon bootstrap profiles shared by the client and its daemons.

This crate is the common place where a local or remote daemon connection resolves
its endpoint and trust inputs before a transport is opened. It performs no
business operations, does not start a daemon, and does not perform TLS.

| Module | Responsibility | Status |
| --- | --- | --- |
| [local](src/local.rs) | Private runtime directory, default Unix socket, owner-only token (`0600`) and token validation | Implemented |
| [remote](src/remote.rs) | Validated host/port, pinned server SPKI and the client-side remote profile | Profile data implemented; enrollment and QUIC wiring follow |

## Where the rest of the bootstrap lives

| Stage | Owner |
| --- | --- |
| Endpoint/timeout/profile selection | `octarium-bootstrap` + `octarium-daemon-manager` for local lifecycle |
| Local process start/attach and recovery | `octarium-daemon-manager` |
| Frame contract and `Hello`/`Ready` | `octarium-transport` + `octarium-protocol` |
| QUIC endpoint, TLS identity, optional client auth, CSR/exporter | `octarium-quic` |
| Enrollment UI, OS keychain and persisted profiles | Client (`apps/octarium-client`) |
| First remote initialization | Future `octarium-server` + [first SSH setup flow](../../docs/plans/11-10-quic-direct-remote/tasks/03-first-init-ssh.md) |
| Normal remote management/upgrades | Future [paired management QUIC profile](../../docs/plans/11-10-quic-direct-remote/tasks/04-paired-admin.md) (separate endpoint/ALPN) |

A future remote bootstrap should resolve its `RemoteProfile` here, pass the pin
and client identity to `octarium-quic`, complete the protocol handshake over the
control lane, and only then publish a backend link. The paired administration
profile resolves the management endpoint, host pin and management credential
reference; SSH is not part of normal post-initialization management. The local
path keeps the same shape: resolve `LocalPaths`, read the token, open the Unix
lane, handshake.

```sh
cargo ck -p octarium-bootstrap
cargo nextest run -p octarium-bootstrap --lib
```
