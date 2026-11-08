# octarium-daemon-manager

Unified background-only lifecycle entrypoint. No GPUI, application-client,
backend execution, business DTOs or agent dependencies.

- `src/lib.rs`: `DaemonManager<Connector>`, authenticated connection leases and
  change plans. Every new lane shares the same backend identity binding.
- `src/model.rs`: captured local profile, rights, safe errors and read-only status.
- `src/local.rs`: stable owner-only locks, atomic management documents and local
  supervisor connection/bootstrap.
- `src/supervisor.rs`: host process ownership, bounded stderr diagnostics and
  start budget. `apps/octarium-supervisor` is the independent host entrypoint.

Managed profiles may start; attach-only profiles never modify files or start,
stop or adopt processes. Only missing/refused business endpoints permit start;
authentication, identity, compatibility and timeout errors do not. The daemon
still owns the authoritative business-store lock. Management owns only its
`data/manager/local` documents and process handles, never business persistence.

The first authorized configuration pins the companion paths and captured runtime
environment. Later clients may have different PATH/TMPDIR or application paths:
these do not block an authenticated connection and do not silently update the
pinned deployment. Recovery still uses that original launch. Changing the socket
or session/store roots is rejected; replacing an unavailable pinned artifact
requires explicit deployment reconfiguration, not an implicit update.

The local on-demand supervisor detaches from the UI session. Worker failure is
recorded and recovered on a new authorized connection (at most three starts per
minute); no failed business operation is replayed. This is **M1**, not a claim of
login-service persistence, automatic updates or logout/reboot survival. Update,
rollback and stop plans remain explicitly blocked until the backend provides an
atomic idle/drain lease and quarantine/checkpoint guarantees. Remote is deferred.

Tests: `cargo ck -p octarium-daemon-manager`, `cargo ckt -p octarium-daemon-manager`,
`cargo nextest run -p octarium-daemon-manager --lib`. Real daemon/socket lifecycle
acceptance lives in `crates/client-daemon-tests/tests/management.rs`.
