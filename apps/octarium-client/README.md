# octarium-client

The client owns the native UI, rendering, input, navigation and client-only
preferences/drafts. `octarium-ui` is the application binary. There is no separate
`octarium-desktop` crate.

Production startup connects through `RemoteStartup` and an injected shared lane
factory backed by [`octarium-daemon-manager`](../../crates/daemon-manager/README.md).
A managed local profile permits the adjacent `octarium-supervisor` to start
`octarium-daemon` on missing/refused endpoints, including stale sockets; auth,
schema and identity failures never authorize startup. `OCTARIUM_DAEMON_PATH` and
`OCTARIUM_SUPERVISOR_PATH` override the companion paths. Explicit external
profiles are attach-only. Closing a client releases observations, not execution.
The supervisor is independent of UI exit, not yet a login service or updater.
After a wire-schema change, rebuild all three binaries and replace processes
only after their current work is safe to stop. Restarting only the UI can still
reuse an older daemon; a schema mismatch is deliberately refused, not upgraded
by terminating it or replaying its requests.

Default owned data is under `$HOME/.octarium`: the daemon stores activated
backend state there, the client uses `client/`, sessions use `sessions/`, the
socket uses `run/daemon.sock`, and logs use `logs/`. Explicit overrides remain
supported; see [`octarium-paths`](../../crates/paths/README.md). Old platform
stores are left intact rather than moved while another daemon may own them.

## Source map

| Entry | Responsibility |
| --- | --- |
| [src/main.rs](src/main.rs), [src/composition.rs](src/composition.rs) | UI executable and toolkit/logging initialization; no agent hooks or product registrations |
| [src/ipc.rs](src/ipc.rs), [src/ipc/](src/ipc/) | Headless socket client, correlation, remote Backend, workspace observation, Git and PTY adapters |
| [src/app/startup/remote.rs](src/app/startup/remote.rs), [src/ipc/managed.rs](src/ipc/managed.rs) | Captured local management profile and shared connector for control/workspace lanes; client-state import and independent persistence |
| [src/windows/](src/windows/) | Native application adapters and actual `RemoteStartup` composition |
| [src/workspaces/](src/workspaces/) | UI workspace ownership and terminal rendering; remote terminals retain only a client VT parser |
| [src/files/](src/files/) | Editor/draft and Git UI adapters |
| [src/loader/](src/loader/) | Snapshot restoration, capture and scoped discovery |
| [src/logging/](src/logging/) | Client logging lifetime |
| [src/locale.rs](src/locale.rs) | UI locale resources and selection |

`ui` is the default feature. `default-features = false` builds only IPC, without
GPUI. The independent client/daemon integration suite uses that headless library;
neither application imports the other for tests. Public connection/backend types
remain re-exported from the crate root.

## Ownership rules

- Agent product profiles, launch defaults and registration live in the daemon.
  The client renders daemon-owned `SettingsControls` and dispatches exact
  advertised actions. It neither constructs the product list nor infers settings
  availability or provider policy.
- Negotiated frame limits, bounded pending calls and exact request correlation
  apply to every lane. Unknown mutating outcomes are never automatically replayed.
- Initial connection, control reconnection and workspace replacement use the
  same captured management profile, backend binding and connector factory.
  Reconnection acquires the exact workspace key and a new snapshot. Epoch changes
  invalidate old handles; observer release is distinct from destructive retirement.
  A failed workspace observation bridge also publishes a workspace-local typed
  invalidation before waking subscribers; a healthy transport is not sufficient
  to keep a dead observer usable. Its replacement never replays business commands.
- The socket token must be owner-only. Authentication and schema refusals remain
  typed errors, not silent fallback to an in-process backend.
- `OCTARIUM_CLIENT_DATA_DIR` addresses client documents, drafts and syntax resources.
  Client preference writes must not update the daemon's backend-state file.
- Blocking IPC and persistence belong on background executors, not UI callbacks.
  Projected session snapshots have a separate bounded query lane so discovery or
  deferred history reads cannot prevent a newly created session from opening.
  Both query lanes share the original request-ID sequence; commands remain ordered.
- A terminal observer starts from the daemon's PTY mapping, not from byte zero.
  The mapping carries the retained `first`/`next` range for an existing process,
  so reconnecting or replacing a client does not turn normal initial replay into
  a permanent terminal error. An actual replay gap resets the client VT parser
  and is logged; the daemon remains the process and configuration owner.
  A fresh/reset parser consumes the bounded `replay_prelude` before the retained
  bytes to restore native mouse, alternate-screen and input modes at `first`.
  Continuing parsers never apply it again; synthetic bytes do not move cursors.
- Remote VT parser replies use a bounded worker-local buffer, drained outside the
  terminal lock between parse turns. They never consume the foreground input queue.

## Production and fixture boundaries

The default `ui` build excludes host/service/session execution, concrete agent
adapters, installed Git execution and physical PTY dependencies. It never falls
back to an in-process backend. Cross-boundary integration tests live in the
independent [`octarium-client-daemon-tests`](../../crates/client-daemon-tests/README.md)
package and use the production remote startup path; the client contains no local
startup, Git executor or physical PTY fixture implementation.

Files, save conflicts, path containment, image resources and native directory
watches belong to the daemon. The client retains editing state, drafts, display
and bounded invalidation mailboxes. Image transfer uses bounded chunks, not a
larger global frame ceiling. Watch destruction on the UI thread only revokes the
mailbox and wakes its worker; daemon EOF/scope release also reclaims resources.

Captured registry removal flushes client references, validates the original
registry authority and daemon-observed release proof, retires captured execution
resources, then performs a fenced store update. It is not an unguarded delete.
After disconnection, selecting the same workspace reacquires a new observation
incarnation and snapshot; old handles remain invalid and commands are not replayed.
New registry/settings operations also replace a closed control lane before sending,
with a backend-identity check. Original request outcomes, subscriptions and permission
grants stay bound to their original lane. A failed operation is never resubmitted.
There is no invisible automatic UI rebind or infinite background reconnect loop.

Permission interest follows the last responding controller guard, not the socket
or backend object's lifetime. Foreground clients retain the nonblocking
`Backend::request_permission_consumer` result and continue observing while it is
pending; no local guard is published before the daemon validates registration.
Dropping pending or completed-but-unclaimed interest withdraws its eventual grant.
The synchronous factory remains only for explicit blocking compatibility callers.
A serial control worker acknowledges the old grant's release before a new epoch
can acquire another; guard destruction only enqueues cleanup. Failed registration or unacknowledged withdrawal closes the original
connection so daemon EOF revokes authority. Decisions capture the exact grant
when queued and never borrow a later epoch's grant. This does not cancel or replay
an already accepted decision. Headless control-lane regressions live in
[`permissions/tests.rs`](src/ipc/backend/permissions/tests.rs); authenticated
multi-client/EOF tests live in the shared suite's `backend_events` target.

Queue recovery has its own consumer and serial control lane, independent of
permission responders and business-queue capacity. Registration returns a pending
consumer without waiting for socket IO; commands report `Busy` until its grant is
ready, using the controller's bounded retry schedule. Commands capture the exact
recovery grant at submission. Final consumer Drop queues release; Drop during
registration withdraws the eventual grant before a replacement can acquire.
Invalid registration or a mismatched release ACK closes the original connection.
A new consumer cannot borrow the old grant. Claim/ACK retries are explicit protocol
operations in the typed session controller, not replay of unknown business
mutations. Import receipts live with that controller's draft resource, not in
the transport. Headless socket regressions are in
[`recovery/tests.rs`](src/ipc/backend/recovery/tests.rs).

The native shell injects `SessionDraftStore` through `SessionDraftPersistence`
from the sibling `session-drafts-v1` client directory, separate from generation
file drafts. Its worker hydrates and commits composer text/images with import
proofs, off the foreground path. Only a confirmed local import transaction permits
ACK; sending or clearing text does not erase proof. Same-namespace resource/worker
recreation is covered by the UI real-store regression, not a cross-client sync or
whole-desktop crash guarantee.

Slash discovery submits `DiscoverSessionCommands` directly; the Backend retains
startup and discovery under its original request. Agent-specific session creation
submits `CreateSessionWithProjectAgent` through the same asynchronous registration
path for local and remote workspaces. It does not write the project preference
first. Only the original successful creation receipt, followed by the existing
source/workspace/navigation checks, permits a new tab. Real-wire coverage lives in
[`session_commands.rs`](../../crates/client-daemon-tests/tests/backend_events/session_commands.rs).

## Checks

From the repository root:

```sh
cargo ck -p octarium-client
cargo ckt -p octarium-client
cargo nextest run -p octarium-client --lib
python3 scripts/test_client_daemon.py --features ui-tests --test client_startup --test client_ui
python3 scripts/test_client_daemon.py --test management --run-ignored only
```

`tests/` retains client-only writer controls. Socket, startup, UI integration,
agent, filesystem, Git and PTY process tests live in the independent
[`shared suite`](../../crates/client-daemon-tests/README.md). Its runner builds
both app companions and passes Cargo-reported executable paths to cleanup-owned
fixtures. Never run ignored installed-provider controls as part of an offline check.

See [the project documentation](../../docs/README.md),
[code index](../../docs/code-index/README.md) and
[GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md).
