# octarium-daemon

The local execution owner. The daemon opens the backend store, chooses the
built-in agent products, owns workspace runtimes, and serves authenticated
operations over a Unix-domain socket. The client owns rendering and client-only
state; a disconnected observer does not stop accepted execution.

## Source map

| Entry | Responsibility |
| --- | --- |
| [src/main.rs](src/main.rs) | Process entrypoint, hook-helper dispatch, socket accept loop and signal-driven drain |
| [src/agents.rs](src/agents.rs), [src/agents/](src/agents/) | Pi/Codex/ACP product profiles, factories, catalogs and default selection; deterministic fixture registration |
| [src/backend.rs](src/backend.rs), [src/backend/](src/backend/) | Store lock, host composition, workspace ownership, execution and shutdown |
| [src/backend/files.rs](src/backend/files.rs), [src/backend/project_validation.rs](src/backend/project_validation.rs) | File/path authority, atomic saves, bounded images and native directory watches |
| [src/backend/state.rs](src/backend/state.rs) | Authenticated permission grants, per-grant withdrawal custody and connection cleanup |
| [src/backend/state/recovery.rs](src/backend/state/recovery.rs) | Connection/workspace recovery grants, exact claim/ACK custody and release/EOF revocation |
| [src/backend/state/removal.rs](src/backend/state/removal.rs) | Captured registry authority, release proof, resource drain and fenced removal |
| [src/backend/git.rs](src/backend/git.rs) | Daemon-owned Git controllers, origin-scoped jobs and cancellation |
| [src/backend/pty.rs](src/backend/pty.rs) | Physical PTYs, bounded output replay, process cleanup and managed terminal-agent custody |
| [src/ipc.rs](src/ipc.rs), [src/ipc/](src/ipc/) | Authentication, framing, request ledger, subscriptions and typed operation dispatch |

A production module is declared beside its namesake file. Agent adapter crates
provide mechanisms, not product registrations; the redundant `builtin-agents`
crate has been removed. Test registration fixtures in adapter crates are not
production composition entrypoints.

## Protocol and ownership

- The socket directory is `0700`; the socket and authentication token are `0600`.
  Handshake authentication and protocol/schema negotiation precede operations.
- A process-lifetime store lock excludes a second daemon from the same backend.
  Backend identity survives restarts; the process epoch invalidates old handles.
- `backend.bootstrap`, registry operations and workspace acquisition precede
  `backend.query`/`backend.command`, snapshots/events, permissions and subagent
  observation. Business payloads use explicit owned `octarium-wire` DTOs.
- The bounded request ledger attaches duplicate pending requests and replays
  retained outcomes. It never re-executes a mutation with an unknown outcome.
  API observer IDs are translated between each remote client and the backend
  sequence, including commands inside retained queries. Stable queue operation
  and recovery identities are never translated; mappings expire with their
  originating connection or retained ledger entry.
- `workspace.release` removes observation interest; it is not connection EOF.
  EOF also revokes that authenticated connection's uncommitted session-close
  preparations, including queued/capture-waiting close commands. The service
  removes their fences without stopping/removing sessions or replaying rejected
  prompts. An already executing close commit continues its exact release.
  `workspace.retire`, explicit session stop and daemon shutdown are distinct
  destructive operations; ordinary accepted execution survives observer loss.
- Permission decisions carry the exact authenticated connection/workspace grant,
  captured when the client queues the command. Each grant has independent
  host-local withdrawal custody through queued and unsent decisions; another
  responder cannot keep a released grant's authority alive. Explicit release and
  EOF revoke that custody, without replaying an accepted decision. The last
  responding controller guard releases its grant even while its socket survives.
  Schema 6 retains the schema-5 permission authority guarantees and rejects
  peers that cannot preserve them.
- Queue recovery uses a separate connection/workspace-scoped grant. Commands
  require that exact live grant; release and EOF revoke host-local custody before
  acknowledgment. Service maintenance reclaims withdrawn unacknowledged claims,
  while matching ACK retains bounded idempotency evidence. Recovery transfer and
  claim tokens stay stable through observer-ID translation. This does not provide
  durable proof that a different client's draft imported a payload.
- Named PTY admission attaches to the same process after reconnect and returns
  the daemon-issued terminal id plus its retained byte window. A client starts a
  new observer at the mapped `first` cursor; `pty.mapping` can refresh that
  mapping by terminal id. A saved managed leaf may attach using the agent's
  currently observed exact native locator rather than its original launch
  intent. A different product or native target is rejected without invalidating
  an otherwise valid connection. Closing terminals refuse attachment until
  physical cleanup finishes; retained exited output never blocks a replacement
  process with the same Dock identity. VT parsing stays in the client;
  physical PTY and agent configuration cleanup stay here. A replay gap remains
  explicit so the client resets its parser instead of joining discontinuous bytes.
  A bounded VT protocol checkpoint follows the evicted edge of the 1 MiB replay
  window. Reads at that edge include a synthetic `replay_prelude`, independent of
  byte cursors, so fresh/reset client parsers retain native mouse/input modes
  even after startup sequences are evicted. It is not a screen/scrollback snapshot.
- Git operations use daemon-validated workspace roots, captured controller
  identity and one-shot cancellation. Mutation receipts and refresh failures
  remain separate; failed observation is not a reason to repeat a mutation.
- Filesystem scope is validated on the daemon. Watch/image handles are origin-
  and workspace-scoped; EOF, scope release, idle expiry and shutdown revoke them.
  Image read allocation is reserved before IO and chunks retain a verified immutable
  snapshot. Saves preserve explicit conflict and recreate decisions.
- `SIGTERM`/`SIGINT` stop admission and drain owned work. Preparation cancellation
  kills and reaps a terminal agent's version probe before daemon exit. Terminal
  hook helpers enter before normal daemon/store initialization. This signal
  behavior is not an atomic management drain lease: local manager stop/update
  plans remain blocked rather than risk active work.

The target lifecycle in [11-07 design §9.1](../../docs/plans/11-07-unified-daemon-management/design.md#91-hot-generation-handoff)
makes this daemon a replaceable generation: a task host keeps PTYs and agent
children alive, and the client reacquires leases after the epoch changes. This
README describes the current M1 behavior, not that target.

## Default owned paths

[`octarium-paths`](../../crates/paths/README.md) supplies `$HOME/.octarium` for
activated backend state, client documents, `sessions/`, `run/daemon.sock` and
`logs/`. Standalone and supervisor-managed daemons use the same session default.
The [local supervisor](../octarium-supervisor/README.md) owns managed child
handles and survives UI exit. External standalone processes remain attach-only;
PID files do not authorize adoption or shutdown. Management state is separate
under `manager/local/`; business state and its stable store lock remain here.
`OCTARIUM_UI_DATA_DIR`, `OCTARIUM_SESSION_DIR`, explicit socket arguments and
`OCTARIUM_LOG_DIR` retain their respective override authority. Existing platform
stores are preserved, not automatically moved; native agent configuration and
credentials are not relocated. A different data directory is a distinct store,
not an automatic import of a currently running daemon's state.

## Tests and checks

Daemon-internal unit tests remain here. Cross-boundary process and client UI
controls live in the independent
[`octarium-client-daemon-tests`](../../crates/client-daemon-tests/README.md)
package, so neither application depends on the other for tests. Its fixtures use
temporary stores, sockets and roots, with cleanup guards that kill and reap only
the child they own. `OCTARIUM_DAEMON_FIXTURE_AGENT=1` selects deterministic test
behavior, never a live provider.

| Test | Coverage |
| --- | --- |
| [handshake](../../crates/client-daemon-tests/tests/handshake.rs), [lifecycle](../../crates/client-daemon-tests/tests/lifecycle.rs) | Readiness, authentication, store lock, epoch and shutdown |
| [roundtrip](../../crates/client-daemon-tests/tests/roundtrip.rs), [workspace_client](../../crates/client-daemon-tests/tests/workspace_client.rs) | Registry, exact workspace acquisition, business DTOs, replay and observation ownership |
| [backend_events](../../crates/client-daemon-tests/tests/backend_events.rs) | Fixture execution, snapshots/events, permission, cancellation, subagent correlation and payload bounds |
| [files](../../crates/client-daemon-tests/tests/files.rs), [file service units](src/backend/files/tests.rs) | Conflict/recreate, containment, large image chunks, watch limits and race-safe cleanup |
| [git](../../crates/client-daemon-tests/tests/git.rs) | Disposable repository, captured commit targets, mutation/refresh separation and cancellation |
| [pty](../../crates/client-daemon-tests/tests/pty.rs), [managed PTY](../../crates/client-daemon-tests/tests/pty/managed.rs) | Shell/agent processes, resize, reconnect, replay gaps and physical cleanup |
| [client_startup](../../crates/client-daemon-tests/tests/client_startup.rs), [client_ui](../../crates/client-daemon-tests/tests/client_ui.rs) | Actual remote startup, independent persistence, file/image surfaces, discovery, capture and writer retirement |
| [management](../../crates/client-daemon-tests/tests/management.rs) (ignored, isolated) | Real concurrent managed start, stale socket recovery, UI-independent lifetime, crash diagnostics, exact workspace reconnection and persisted start budget |
| [installed_pi](../../crates/client-daemon-tests/tests/installed_pi.rs) (ignored, opt-in) | Real installed Pi/default model, advertised settings action, repeated sends, graceful daemon restart and saved-history recovery |

```sh
cargo ck -p octarium-daemon
cargo ckt -p octarium-daemon
cargo nextest run -p octarium-daemon
python3 scripts/test_client_daemon.py
python3 scripts/test_client_daemon.py --features ui-tests
```

The shared package's optional `ui-tests` feature enables `client_startup`,
`client_ui` and the client-parser PTY replay control. Normal daemon builds and
headless client controls do not depend on GPUI. For isolated local management
tests (no provider credentials or live agents):

```sh
python3 scripts/test_client_daemon.py --test management --run-ignored only
```

The runner builds the independent companions and passes Cargo-reported artifact
paths to the tests, including with custom target directories. The tests retain
pipe-backed ownership of all children for cleanup. They do not claim logout/reboot
persistence. Ignored installed-provider tests must be requested explicitly and
are excluded from offline validation.

With operator approval, compatible installed Pi/Node and native credentials:

```sh
python3 scripts/test_client_daemon.py --test installed_pi --run-ignored only
```

This live test isolates Octarium-owned state in a temporary directory while
preserving native agent authentication. It sends three small real prompts and
stops only its own daemon. It certifies the IPC/backend flow, not pointer/keyboard
interaction in a native GPUI window.

See [project docs](../../docs/README.md), the
[code index](../../docs/code-index/README.md) and the
[client production/fixture boundary](../octarium-client/README.md).
Offline process controls do not certify live-provider or native OS interaction.
