# octarium-supervisor

Local, UI-independent host process owner using `octarium-daemon-manager`.
`octarium-supervisor --deployment <private-directory>` reads a captured owner-only
configuration, serializes ownership with a stable lock and serves a private Unix
management socket. No remote transport, business requests or native credentials
are implemented here. Run beside `octarium-daemon` and `octarium-ui`.

This crate is deliberately a thin **application entrypoint**. The shared client and
host logic lives in `octarium-daemon-manager`; the client depends on that library,
not on this executable. Do not fold the manager into this app: that would make the
client depend on a host process crate and would block the planned remote manager.

Accordingly the crate stays a single-file binary: `src/main.rs` only parses
`--deployment` and calls `octarium_daemon_manager::serve_local`. There is no module
tree to group, so do not split this argument parsing into `cli`/`app` modules until
it holds behaviour of its own; new host behaviour belongs in `octarium-daemon-manager`.

This initial adapter survives the UI process exiting but is not yet a platform
login service. Logout/reboot/service-restart guarantees and safe updates are not
advertised; see `crates/daemon-manager/README.md` and the management proposal.

The target is a resident, business-blind supervisor that also orchestrates
generation handoff while a task host keeps PTY/agent children alive. Remote
administration is a separate, feature-gated management QUIC endpoint: SSH is used
only for first initialization; afterwards the client auto-pairs with a management
certificate and the pinned host SPKI. The task host, handoff and admin endpoint are
not implemented; see
[11-07 design §9.1](../../docs/plans/11-07-unified-daemon-management/design.md#91-hot-generation-handoff).

Checks: `cargo ck -p octarium-supervisor`. Real isolated integration tests are
owned by `crates/client-daemon-tests/tests/management.rs`.
