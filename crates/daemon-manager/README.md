# octarium-daemon-manager

Unified background-only lifecycle entrypoint. No GPUI, application-client,
backend execution, business DTOs or agent dependencies.

This is a **shared library**, not the supervisor executable. The client uses
`DaemonManager`, `LocalProfile`, `LocalLaunch`, `FailureKind` and
`ManagementError`; `apps/octarium-supervisor` is the thin host entrypoint that
calls `serve_local`. Keep the library separate so the client never depends on a
host application crate and the future remote manager can reuse the same API.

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

`LocalProfile::with_expected_backend` captures an optional saved BackendId pin.
A fresh manager checks it immediately after the authenticated connector returns,
before deployment writes, startup or publishing a lane; mismatch is WrongBackend,
not an unavailable endpoint. Later lanes also retain the manager-local binding.
The client owns the saved registration catalog, not this management crate.
`validate_private_directory` exposes the same ancestor safety policy as
`ensure_private_directory` without mkdir or chmod; a missing directory remains
NotFound. Both allow root-owned system aliases and sticky temporary ancestors,
not user-owned symlinks or writable non-sticky ancestors.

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

The target lifecycle is a resident, business-blind supervisor plus a task host
and daemon generation handoff; see
[11-07 design §9.1](../../docs/plans/11-07-unified-daemon-management/design.md#91-hot-generation-handoff).
Remote administration is first-initialization SSH followed by paired management
QUIC; SSH is not the normal post-init management path. This crate remains the
client-side policy/API and does not become the process owner. The task host, hot
handoff and paired admin endpoint are not implemented.

Tests: `cargo ck -p octarium-daemon-manager`, `cargo ckt -p octarium-daemon-manager`,
`cargo nextest run -p octarium-daemon-manager --lib`. Real local connection
regressions live in `apps/octarium-client/src/runtime/workspace/backend/tests.rs`
and its `tests/managed.rs`: attach/owner isolation and a managed cold worker with
an explicitly owned fixture supervisor (not detached supervisor bootstrap). Run
with `python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client
--lib -E 'test(runtime::workspace::backend::tests)'` to supply real companion artifacts.
