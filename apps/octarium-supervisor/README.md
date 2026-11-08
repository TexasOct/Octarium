# octarium-supervisor

Local, UI-independent host process owner using `octarium-daemon-manager`.
`octarium-supervisor --deployment <private-directory>` reads a captured owner-only
configuration, serializes ownership with a stable lock and serves a private Unix
management socket. No remote transport, business requests or native credentials
are implemented here. Run beside `octarium-daemon` and `octarium-ui`.

This initial adapter survives the UI process exiting but is not yet a platform
login service. Logout/reboot/service-restart guarantees and safe updates are not
advertised; see `crates/daemon-manager/README.md` and the management proposal.

Checks: `cargo ck -p octarium-supervisor`. Real isolated integration tests are
owned by `crates/client-daemon-tests/tests/management.rs`.
