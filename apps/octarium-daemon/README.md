# octarium-daemon

The local execution owner. The daemon opens the backend store, chooses the
built-in agent products, owns workspace runtimes, and serves authenticated
operations over a Unix-domain socket. The client owns rendering and client-only
state; a disconnected observer does not stop accepted execution.

## Source map

| Entry | Responsibility |
| --- | --- |
| [src/main.rs](src/main.rs) | Process entrypoint, hook-helper dispatch, Tokio Unix accept/classification, native `FrameLane` construction, signal-driven drain |
| [src/logging.rs](src/logging.rs) | Daemon-owned logging guard, default log root and bounded lifecycle/client-connection event inventory |
| [src/agents.rs](src/agents.rs), [products](src/agents/products.rs), [src/agents/](src/agents/) | Pi/Codex/ACP product profiles, factories, catalogs and default selection; deterministic fixture registration |
| [src/backend.rs](src/backend.rs), [host](src/backend/host.rs), [src/backend/](src/backend/) | Store lock, host composition, workspace ownership, execution and shutdown |
| [src/backend/files.rs](src/backend/files.rs) | Project-root validation, file/path authority, atomic saves, bounded images and native directory watches |
| [src/backend/state.rs](src/backend/state.rs) | Authenticated permission grants, per-grant withdrawal custody and connection cleanup |
| [src/backend/state/recovery.rs](src/backend/state/recovery.rs) | Connection/workspace recovery grants, exact claim/ACK custody and release/EOF revocation |
| [src/backend/state/removal.rs](src/backend/state/removal.rs) | Captured registry authority, release proof, resource drain and fenced removal |
| [src/backend/state/provisioning/execution.rs](src/backend/state/provisioning/execution.rs) | Retained original execution, internal workspace interest and durable historical native ACK on the existing executor |
| [src/backend/git.rs](src/backend/git.rs) | Daemon-owned Git controllers, origin-scoped jobs and cancellation |
| [src/backend/pty.rs](src/backend/pty.rs), [foreground](src/backend/pty/foreground.rs) | Physical PTYs, bounded output replay, process cleanup, managed native adapters and ordinary-shell foreground agent identity |
| [src/ipc.rs](src/ipc.rs), [src/ipc/](src/ipc/) | Local auth, control lane, request ledger, domain streams, PTY binary lane and typed dispatch |
| [src/ipc/auth.rs](src/ipc/auth.rs), [outcome](src/ipc/outcome.rs) | Owner-only `0600` token lifecycle/authorization and shared wire outcome constructors |
| [src/ipc/control.rs](src/ipc/control.rs), [writer](src/ipc/control/writer.rs), [ledger](src/ipc/control/ledger.rs) | Business connection facade, one async writer per socket with bounded Pong/receipt reserves, terminal close reasons and request ledger |
| [control/serve.rs](src/ipc/control/serve.rs), [upload](src/ipc/control/upload.rs) | Async business reader and ordered frame routing, chunk reassembly, ledger admission and cancellation routing |
| [control/tasks.rs](src/ipc/control/tasks.rs), [query](src/ipc/control/query.rs), [command](src/ipc/control/command.rs) | Tokio IPC admission budgets, async receipt waiting and bounded blocking dispatch, stream bootstrap and origin cleanup |
| [src/ipc/unix.rs](src/ipc/unix.rs) | Readiness adapter retaining the native decoder across partial reads and PTY handoff; writes have one deadline across partial progress |
| [src/ipc/dispatch.rs](src/ipc/dispatch.rs), [src/ipc/dispatch/](src/ipc/dispatch/) | Named operation router split by `session`, `workspace`, `registry`, `grants`, `retained` and observer `receipts` |
| [src/ipc/streams.rs](src/ipc/streams.rs), [src/ipc/streams/](src/ipc/streams/) | Bounded subscription table and domain streams (`subscription`, `session_detail`, `members`, `git_overview`, `files_tree`) with resync barriers |
| [src/ipc/pty_lane.rs](src/ipc/pty_lane.rs), [admission](src/ipc/pty_lane/admission.rs), [pump](src/ipc/pty_lane/pump.rs) | Dedicated PTY output Bind/token admission before one-shot grant redemption and carrier-independent `OutputLease` credit/input pump |

A production module is declared beside its namesake file. Agent adapter crates
provide mechanisms, not product registrations; the redundant `builtin-agents`
crate has been removed. Test registration fixtures in adapter crates are not
production composition entrypoints.

## Protocol and ownership

- The socket directory is `0700`; the socket and authentication token are `0600`.
  Handshake authentication and protocol/schema negotiation precede operations.
  Dedicated output admission validates its Bind and token before redeeming the
  one-shot grant. Only the authorized lease reaches the PTY driver; refusal
  cancels the lane even if writing the refusal fails. Changing an admission
  credential mechanism does not change the output pump.
- A process-lifetime store lock excludes a second daemon from the same backend.
  Backend identity survives restarts; the process epoch invalidates old handles.
- `backend.bootstrap`, registry operations and workspace acquisition precede
  `backend.query`/`backend.command`, snapshots/events, permissions and subagent
  observation. Business payloads use explicit owned `octarium-wire` DTOs.
- One daemon-owned Tokio runtime drives IPC tasks. Query, command and duplicate
  receipt waits do not occupy blocking workers. Parked commands remain bounded
  without consuming the last business slots needed by control operations. The
  workspace fence stays held through command receipt processing. Blocking
  business work, query admission and delivery, and duplicate delivery have
  separate concurrency budgets.
- Complete frames for small command, PTY attach and Git cancel receipts can
  pass queued query replies. The writer gives the regular FIFO a turn after
  bounded bursts of Pong and receipt frames. Subscription bootstrap and
  event frames stay on that FIFO in publication order. The five observation
  streams use tasks on the same runtime, not dedicated threads. Source events
  wake observers; timers still cover contention, source refresh deadlines and
  lease or registry changes without a source notification. Synchronous stream
  work has four shared blocking permits; incremental delivery waits for FIFO
  space asynchronously and does not hold one of those permits.
- Preselection `RenameWorkspace` checks the full target backend before resolving
  the local ID, then uses durable name-only CAS. It returns the exact committed
  name/naming/global-revision receipt without acquiring a workspace or creating
  a runtime. Stale revisions and foreign backends cannot mutate the registry.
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
- Ordinary shell PTYs sample their own session's foreground process group every
  750 ms, independent of client reads or panel visibility. A recognized Claude,
  Codex, OpenCode or Pi executable/known JS entry admits a fresh terminal-agent
  run; a confirmed foreground departure settles it without inventing an exit
  code. PID/start-time/product changes fence replacements. Incomplete, foreign
  or ambiguous process samples are not evidence of exit. This read-only observer
  does not parse screen text or invent native session metadata. Ordinary PTYs
  also prepare private invocation wrappers through `terminal-agents::ShellIntegration`:
  supported interactive commands dynamically load native adapters into that
  same shell, with per-job endpoints/generations and bounded nonblocking ingress.
  Stopped/background jobs retain their observer until physical settlement.
  Bypassed, unsupported or explicitly configured commands retain process-only
  Unknown work/turn and Disconnected coverage. See the
  [dynamic-loading boundary](../../crates/terminal-agents/README.md#ordinary-shell-dynamic-loading). Binary
  OutputMetadata carries changed snapshots, including after OutputEnd; diagnostic
  `pty.read` also carries the latest snapshot.
- Git operations use daemon-validated workspace roots, captured controller
  identity and one-shot cancellation. Mutation receipts and refresh failures
  remain separate; failed observation is not a reason to repeat a mutation.
- Filesystem scope is validated on the daemon. Watch/image handles are origin-
  and workspace-scoped; EOF, scope release, idle expiry and shutdown revoke them.
  Image read allocation is reserved before IO and chunks retain a verified immutable
  snapshot. Saves preserve explicit conflict and recreate decisions.
- [Exclusive file creation](src/backend/files/create.rs) has a separate
  [typed route](src/backend/files/create/wire.rs), advertised on Unix as
  `files.create_file.v1`. A captured directory grant belongs to the exact origin,
  workspace generation and daemon service, expires/revokes with its scope, and is
  consumed once. Immutable evidence is checked before consumption. The workspace
  mutation fence spans effect and durable journal receipt and invalidates earlier
  release proofs. The private backend-wide journal is shared-token authority, not
  per-GUI privacy isolation. Inspect requires no current acquisition or root and
  only observes/recovers the original; it never executes it. Empty regular-file
  creation is exclusive and handle-relative; Directory is durably Unsupported
  until publication can preserve the exact created identity. Client UI mounting
  and native acceptance remain separate from these daemon contracts.
- [Durable workspace provisioning](src/backend/provisioning.rs) serves typed
  Reserve/Inspect with `workspace.provisioning.reserve.v1`. Shared-token callers
  use one daemon-owned backend-local correlation, independent of origin, window,
  socket and token rotation. Exact duplicates are historical reads before policy
  or project checks; changed originals conflict. New reservations require the
  full current service, registered project, cached no-spawn preflight and workspace
  mutation fence. Same-backend Inspect may use a new epoch and never allocates,
  acquires or executes. Reserved records prove membership, not process startup,
  input delivery, draft handoff or Send. Unopened destinations still require the
  existing acquire/committed-release flow before captured registry removal; this
  operation does not bypass removal proofs.
- Separate `workspace.provisioning.execute.v1` requires
  `workspace.provisioning.execute_pi_text.v1`. The image counterpart is
  `workspace.provisioning.execute_images.v1`, gated by
  `workspace.provisioning.execute_pi_images.v1`. Both check the exact durable original,
  arms before any startup, and forwards its private winner through the retained
  acquisition to the service-owned fresh Pathless continuation. The daemon keeps
  at most 64 process originals without eviction and at most two running Execute
  calls on its existing four request workers, leaving control workers available.
  Duplicate Execute and Inspect only observe; a historical marker never restarts
  or resends. Internal workspace interest uses no fabricated connection origin,
  invalidates release proof and fences retirement/removal. Unknown retains that
  interest for the daemon lifetime. Exact native Prompt ACK is durably recorded
  before success; write uncertainty stays Unknown. Execute/Inspect prefer durable
  evidence over process state and marker fallback, including after restart. An
  armed live worker remains Pending; a historical marker without ACK remains
  Unknown before fresh capacity, shutdown, hold or startup checks, and overrides
  a cached pre-arm refusal. Observing history consumes no new execution slot. The
  existing `AcceptedInProcess` tag retains the original service epoch, generation,
  opening, request and dispatch revision, not a current lease, task completion,
  draft settlement or replay permission. No first-Send UI is connected.
- `SIGTERM`/`SIGINT` stop admission and drain owned work. Preparation cancellation
  kills and reaps a terminal agent's version probe before daemon exit. Terminal
  hook helpers enter before normal daemon/store initialization. This signal
  behavior is not an atomic management drain lease: local manager stop/update
  plans remain blocked rather than risk active work.

The target lifecycle in [11-07 design §9.1](../../docs/plans/11-07-unified-daemon-management/design.md#91-hot-generation-handoff)
makes this daemon a replaceable generation: a task host keeps PTYs and agent
children alive, and the client reacquires leases after the epoch changes. This
README describes the current M1 behavior, not that target.

## Logging

The daemon owns one `octarium_logging::LoggingGuard` for the process lifetime and
installs one cloneable `Logger` handle in a daemon-local `OnceLock` for worker
code; the same handle is injected into the backend runtime dependencies. This is
process-wide only inside the daemon, not a global in `octarium-logging`. JSONL records use
`process_role: "daemon"`. Lifecycle events cover startup, listening, accept
failures, and one unified client-connection family:
`daemon.client.connected`, `daemon.client.disconnected`,
`daemon.client.failed`, `daemon.client.refused` and
`daemon.client.handshake_failed`. A `lane` label distinguishes `business`
sockets from `pty_output` sockets, so disconnects read as one concept without
collapsing different transports. Refusals carry a bounded `reason` (`capacity`
or an output authorization code). Events never carry raw errors, paths,
credentials or protocol payloads. Normal connects/disconnects stay at DEBUG;
refused, failed and startup-stage events are WARN/ERROR so the daily profile
retains them.

Subscriptions use a separate bounded static inventory under
`octarium::daemon::subscription`: INFO reports opened snapshots and resync
barriers handed to the writer, DEBUG reports sampled committed updates and
cancelled resyncs, WARN covers snapshot delivery failures and requested
recovery, and ERROR is reserved for a failed barrier. These records never
include event bodies, paths, raw errors, cursors or payloads.

Unless `OCTARIUM_LOG_DIR` is set, the daemon writes under
`$HOME/.octarium/logs` (the `octarium-paths` `logs/` directory) rather than the
platform log root, matching the application lifecycle contract. A logging start
failure degrades to a stderr notice and does not prevent the daemon from serving.
`--help` and native hook helpers exit before any log files are created. The
logger follows `crates/logging` profiles, filters, retention and stderr policy.

## Unix binary output

`pty.output.attach` checks the original origin/workspace/service/terminal and
issues a 32-byte, ten-second one-redemption grant. A second Unix connection on
the same listener authenticates OutputBind without creating another origin.
OutputData is raw binary; credit is cumulative parsed progress, capped at
256 KiB per observer. Replay remains 1 MiB with explicit gap/reset. OutputEnd
finishes bytes, not the metadata subscription.

Authority → result ledger → output registry is the admission lock order; no
network I/O occurs under it. Transient attach tombstones contain no secret and
are non-evictable until origin EOF (shared 4096-entry ceiling). Repeated IDs and
nonmonotonic attach/request sequences cannot issue another grant. Failed
reservation commits neither sequence nor tombstone. Live revoked pumps retain
resource slots through actual teardown: 128 grants/streams globally, 96 per
origin, at most 32 MiB outstanding credit (not total RSS).
Each output connection runs both directions on the daemon Tokio runtime,
with no dedicated IPC thread. Scope release/retire/removal, origin EOF and
shutdown wake the lane even while waiting for socket space. If interrupted
mid-frame, the lane closes rather than reusing the partial byte stream. An
observer can detach without stopping the process; physical PTY workers still
own I/O and child cleanup. Windows Named Pipe and remote QUIC output
integration are future work.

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

Daemon-internal unit tests remain here. The independent
`octarium-client-daemon-tests` package has been retired. Its former handshake,
lifecycle, roundtrip, workspace, events, files, Git, PTY, client startup/UI,
management and installed-provider controls are historical coverage, not current
test targets. Focused Unix binary-output child-process tests are now registered in the client
IPC output module; they do not establish replacement coverage of the whole suite.

Current scoped checks:

```sh
cargo ck -p octarium-daemon
cargo ckt -p octarium-daemon    # when changing tests
cargo nextest run -p octarium-daemon --bin octarium-daemon
```

Follow [preselection naming tests](src/backend/state/tests.rs),
[file service units](src/backend/files/tests.rs) and this package's other
owner-local tests for internal behavior. `OCTARIUM_DAEMON_FIXTURE_AGENT=1` selects
deterministic fixture behavior, never a live provider.

The remaining `scripts/test_client_daemon.py -- <command>` mode only builds
companions and supplies their Cargo-reported paths to the chosen command; see
the [root validation entry](../../README.md#验证). Bare invocation, `--features
ui-tests` and the old `--test management` / `--test installed_pi` selections
still select the missing package and must not be advertised as current checks.
Restoring process, managed-lifetime or live-provider coverage requires a new
registered suite and its own evidence. Live-provider execution also requires
explicit operator approval; none is implied by documentation cleanup.

See [project docs](../../docs/README.md), the
[code index](../../docs/code-index/README.md) and the
[client production/fixture boundary](../octarium-client/README.md).
Offline process controls do not certify live-provider or native OS interaction.
