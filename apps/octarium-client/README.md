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
GPUI. The daemon uses that headless library in its integration tests. Public
connection/backend types remain re-exported from the crate root.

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
- Remote VT parser replies use a bounded worker-local buffer, drained outside the
  terminal lock between parse turns. They never consume the foreground input queue.

## Production and fixture boundaries

The default `ui` build excludes host/service/session execution, concrete agent
adapters, installed Git execution and physical PTY dependencies. It never falls
back to an in-process backend. `legacy-test-support` explicitly enables the old
in-process integration fixtures; their startup, Git and physical PTY code lives
in named `legacy`/`process_fixture` modules and is not a production launch path.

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

## Checks

From the repository root:

```sh
cargo ck -p octarium-client
cargo ckt -p octarium-client
cargo nextest run -p octarium-client --lib
cargo ckt -p octarium-client --features legacy-test-support
cargo nextest run -p octarium-daemon --features ui-tests --test client_startup
cargo build -p octarium-supervisor --locked --offline
cargo nextest run -p octarium-daemon --test management --run-ignored only --locked --offline
```

`tests/` contains client surface and retained local-fixture tests. Actual socket,
agent, filesystem, Git and PTY process tests live in
[`octarium-daemon/tests`](../octarium-daemon/tests/), where the server binary and
its disposable store can be owned by a cleanup guard. Never run ignored installed
provider controls as part of an offline migration check.

See [the project documentation](../../docs/README.md),
[code index](../../docs/code-index/README.md) and
[GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md).
