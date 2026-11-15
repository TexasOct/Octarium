# octarium-client

The client owns the native UI, rendering, input, navigation and client-only
preferences/drafts. `octarium-ui` is the application binary. There is no separate
`octarium-desktop` crate.

The `octarium-ui` entry uses NSH. Its worker captures
`managed_profile_from_environment` and connects through the shared lane factory backed by
[`octarium-daemon-manager`](../../crates/daemon-manager/README.md).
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

## Logging

For normal launches, both client executables start one file-backed
`octarium-logging` instance after CLI parsing, with `process_role` set to
`client`. The default directory is `$HOME/.octarium/logs`; `OCTARIUM_LOG_DIR`
keeps authority. `--help`, parse errors and the isolated `--scroll-memory`
diagnostic create no product log files. Startup and exit, daemon connect outcomes and
worker failures are recorded without raw paths, errors, credentials or
protocol payloads; connect and worker failures are warnings. The guard is shut
down with the same 500 ms budget as the daemon.

## Source map

| Entry | Responsibility |
| --- | --- |
| [src/main.rs](src/main.rs), [src/nsh.rs](src/nsh.rs), [src/nsh/README.md](src/nsh/README.md) | Official NSH executable, CLI/native launch and session UI; no agent hooks or product registrations |
| [src/gpui_main.rs](src/gpui_main.rs), [src/nsh/gpui.rs](src/nsh/gpui.rs), [src/nsh/gpui/native.rs](src/nsh/gpui/native.rs) | Opt-in `octarium-ui-gpui` validation host for the same NSH App; GPUI Fast native surfaces retain the AppKit composer/terminal |
| [src/nsh/ui.rs](src/nsh/ui.rs), [src/nsh/ui/](src/nsh/ui/) | App root, shell chrome, dock topology/tabs, conversation and retained-host mounting; window state is separate; feature panes are mounted from their crates in [ui/app.rs](src/nsh/ui/app.rs) |
| [src/nsh/runtime.rs](src/nsh/runtime.rs), [src/nsh/runtime/](src/nsh/runtime/), [src/nsh/model.rs](src/nsh/model.rs) | App runtime (worker lifecycle, workspace acquisition, feature composition, intent admission and session close) and the App's published model; no native controls or daemon execution |
| [src/nsh/window.rs](src/nsh/window.rs), [src/nsh/window/session/agent.rs](src/nsh/window/session/agent.rs) | Window-owned Pane/selection and composition pins, lifecycle/session/pane submodules, created-session navigation for an agent change (`AgentActions` injected into the `ui-sessions` selector) and the frame poll |
| [src/ipc.rs](src/ipc.rs), [src/ipc/](src/ipc/) | Headless socket client, correlation, remote Backend, workspace observation, Git and PTY adapters |
| [src/ipc/files/](src/ipc/files/), [src/ipc/git/service.rs](src/ipc/git/service.rs) | Files seams over the acquired lane: tree `WorkspaceService` + daemon watch, editor `SourceFiles`, Git `GitService`; all Wire encoding stays here |
| [src/ipc/connector.rs](src/ipc/connector.rs), [src/ipc/control.rs](src/ipc/control.rs), [src/ipc/import.rs](src/ipc/import.rs) | Captured management profile and connector; typed registry/control, `control/{daemon,permission}.rs` custody, and migration envelope validation; no App document codec or local preference store |
| [src/logging.rs](src/logging.rs) | Executable-scoped client logging: process role, default log root, lifecycle/connect/worker events and the 500 ms shutdown budget |
| [src/preferences.rs](src/preferences.rs) | App-owned worker-only preference bootstrap: missing-only import, document decoding, local store assembly and the Settings store opener; remote operations use typed IPC contracts |

`nsh` and `scroll-memory` are default features; `octarium-ui` is the default binary.
The scroll-memory diagnostic only runs with the explicit `--scroll-memory` flag;
normal startup is unchanged. For example, `cargo run -p octarium-client --
--scroll-memory --messages 1000 --cycles 30` runs an isolated synthetic reader
without loading the user profile or connecting to a daemon/provider. This is a
fresh-observation canary, not command-application or leak acceptance; see the
[measurement protocol and results](../../docs/plans/11-14-scroll-memory/README.md).
NSH source is part of this package and the normal workspace lockfile; there is no separate
`octarium-ui-nsh` package. The current NSH native host supports macOS only and is
not full-session/native acceptance. There is no GPUI rollback executable.
The former `ui` feature and legacy GPUI reference sources have been removed.
Previous implementations remain in Git history, not a second application or
compatibility guarantee. Replaced `nsh-neutral-surfaces` Rust snapshots have a
[retirement record](../../.archive/nsh-reference-cleanup/neutral-surfaces-retirement.md)
and immutable manifest in the cleanup archive. Removing reference sources does
not establish behavior parity or close pending NSH work.
The production message projection is retained in `ui-message`; rich
text and image painting use NSH in `ui-text`.
`default-features = false` builds only IPC, without either toolkit.
The retired independent client/daemon integration suite used that headless library;
only focused Unix output tests now run real daemon children in
[src/ipc/pty/output/tests.rs](src/ipc/pty/output/tests.rs). They do not replace
the whole retired suite. Neither application imports the
other for tests. Public connection/backend types remain re-exported from the crate root.

## Experimental GPUI Fast host (macOS)

`nsh-gpui` adds `octarium-ui-gpui` without changing the default AppKit executable.
This is the same NSH App, theme, session projection and daemon client under
`nsh-platform-gpui` 0.5.1; the lockfile currently resolves GPUI Fast 0.1.15. It is
not a restoration of the retired GPUI application. Build the companion binaries
for managed startup, then build/run the opt-in release host:

```sh
cargo build --release --locked -p octarium-daemon -p octarium-supervisor \
  --bin octarium-daemon --bin octarium-supervisor
cargo build --release --locked -p octarium-client --no-default-features \
  --features nsh-gpui --bin octarium-ui-gpui
./target/release/octarium-ui-gpui
# Attach-only alternative; never starts a daemon:
./target/release/octarium-ui-gpui --socket /path/to/daemon.sock
```

Without `--socket`, this host uses the same managed profile and client documents
as `octarium-ui`; use separate data/client/session roots for isolated tests.
The `runtime-shaders` backend feature compiles Metal shaders at runtime, avoiding
a build-time Metal Toolchain requirement; first-launch shader compilation is
part of the startup cost. Packaging remains AppKit-only. The same isolated
`--scroll-memory` fixture, driver and transcript now run on either host. Build
the GPUI diagnostic with defaults plus `--features nsh-gpui`, or explicitly use
`--no-default-features --features nsh-gpui,scroll-memory`, then run:

```sh
./target/debug/octarium-ui-gpui --scroll-memory --messages 1000 --cycles 1
```

The diagnostic branches before profile/backend initialization and records its
host. Without `scroll-memory`, it is rejected rather than opening the product
App. AppKit and GPUI need separate measurements; a passing AppKit trace is not
GPUI acceptance. The [generalization plan](../../docs/plans/11-14-scroll-memory/generalization.md)
requires shared geometry/windowing algorithms and a second non-message consumer;
that reusable optimization is not yet implemented.

The composer and terminal keep their existing AppKit views, responder/IME paths,
protocols and frame mailbox. They are composed as native surfaces above the NSH
scene, not converted to GPUI text or GPU terminal rendering. While a hosted
TextKit editor is first responder, the host delivers arrow key-downs directly to
that responder before GPUIView's competing input context can consume them.
The original event, modifiers and repeat flag stay intact; TextKit/IME still
owns navigation and selection. This routing is scoped to the visible native
subtree and its window, removed on unmount, and does not intercept terminal
input or printable/menu shortcuts. The host repairs
NSH's stock Edit menu items to use AppKit responder-chain actions;
this lets menu Paste and `⌘V` reach the composer's existing image/file capture
without bypassing draft custody. Unhandled actions retain GPUI's delegate
fallback. This repair is deliberately limited to the stock NSH Edit-menu
prefix; custom application menus are left unchanged because this backend does
not expose their role metadata. The older `gpui_native_edit` target requires a
visible window and remains a manual-only diagnostic, not an unattended regression.
It skips execution unless explicitly enabled with `OCTARIUM_TEST_VISIBLE_WINDOWS=1`.
It checks menu/keyboard routing, exact PNG bytes and proposal authority, plain
text, disabled-state behavior, custom-menu callbacks and stock-menu restoration,
using a process-local named pasteboard rather than the user's clipboard. It does
not exercise provider upload or send.

The automated navigation regression attaches the production TextKit editor to an unordered
(offscreen) AppKit window and invokes the production navigation router
synchronously. It never opens or activates a window, runs an application event
loop, posts to the system event queue, or injects system keys. It checks unchanged
text and caret/selection, arrow repeat and modifiers, Unicode, multiple lines,
and routing guards for foreign windows, hidden hosts and non-text responders.
This isolates tests from user input; it does not claim end-to-end GPUIView event
arbitration or IME acceptance. Pure GPUI virtual windows cannot host the retained
AppKit editor.

```sh
cargo test -p octarium-client --no-default-features --features nsh-gpui \
  --test gpui_native_navigation --locked --offline
```

Initial inspection
of NSH 0.5.0 found full native bounds rather than ancestor clipping; native
surfaces could overlap NSH popovers or escape ancestor/rounded clips. Clipping
needs revalidation on the current 0.5.1 host. GPUI Tab order and modal focus
trapping are not integrated with these AppKit responders. Verify these cases,
IME/selection, resize, pane parking and close/teardown on a real window before
treating this host as a replacement. Compilation and callback tests do not
establish native parity.

For renderer comparisons, keep history, window size, fonts, appearance and
interaction identical. NSH's layout, scrolling and transcript projection are
shared; GPUI Fast's per-view retention/scroll caches are not automatically
per-message caches for NSH's single painted surface. No performance improvement
or long-history virtualization is claimed by this host.

Validation checkpoint (2026-11-14): the arm64 release UI and both companions
build; an isolated attach-only launch renders the disconnected shell in a real
1180×780 window (confirmed by WindowServer and a window-specific screenshot).
The temporary profile does not exercise composer/terminal mounting or real
sessions. Owner tests pass 166/166 and architecture tests pass 29/29; GPUI-feature
client tests pass 227/228, with the shared-workspace presentation test failing
at `src/nsh/ui/app/tests.rs:75` (`no entry found for key`). Workspace check and
scoped library Clippy pass. Full-workspace Clippy/format and the test suite are
not green in the concurrent worktree; these results are a checkpoint, not native
input, accessibility, overlay or performance acceptance.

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
- Production Unix PTY output uses a separate authenticated binary connection, a
  256 KiB unparsed window and event-driven pull/parsed ACK, not `pty.read` polling.
  [output adapter](src/ipc/pty/output.rs) coalesces bounded inbox Data and ACKs.
  Scope/control invalidation clears buffered output before asynchronous cleanup;
  reacquiring never revives old handles. Detach does not close the physical PTY.
- VT parser replies use a bounded worker-local buffer and the same ordered
  control-writer FIFO as user input, outside the terminal lock. Actual receipts
  complete input; unknown outcomes are never replayed.

### Opt-in terminal capacity diagnostic

`OCTARIUM_TERMINAL_MEMORY=1` emits sampled, content-free terminal host/grid/
capacity counters to stderr every five seconds. Default appearance and startup
remain unchanged; this is not heap profiling or a below-500-MB claim. See the
[terminal memory plan](../../docs/plans/11-14-scroll-memory/terminal-memory.md)
for supported/estimated fields, privacy, isolated fixture commands and remaining
physical-footprint acceptance. Do not enable it by attaching to existing agents
for a benchmark; use a new fixture-owned process and data/socket roots.

## Production and fixture boundaries

The default `nsh` build and headless IPC build exclude host/service/session execution,
concrete agent adapters, installed Git execution and physical PTY dependencies. It never falls
back to an in-process backend. Cross-boundary integration tests were owned by the
retired `octarium-client-daemon-tests` package; they are not retained here. The
client contains no local startup, Git executor or physical PTY fixture
implementation.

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
multi-client/EOF tests belonged to the retired shared suite's `backend_events`
target; they are not a currently runnable regression target.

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

`Connection::start` captures the client draft directory once and injects a
persistence factory into `Composers`. The factory lazily starts `SessionDraftStore`
on the worker through `SessionDraftPersistence`, under the sibling
`session-drafts-v1` directory, separate from generation file drafts. The draft
owner does not reread environment policy on session focus or reconnect. Its
worker hydrates and commits composer text/images with import
proofs, off the foreground path. Only a confirmed local import transaction permits
ACK; sending or clearing text does not erase proof. Same-namespace resource/worker
recreation is covered by the UI real-store regression, not a cross-client sync or
whole-desktop crash guarantee.

Slash discovery submits `DiscoverSessionCommands` directly; the Backend retains
startup and discovery under its original request. Agent-specific session creation
submits `CreateSessionWithProjectAgent` through the same asynchronous registration
path for local and remote workspaces. It does not write the project preference
first. Only the original successful creation receipt, followed by the existing
source/workspace/navigation checks, permits a new tab. Real-wire coverage was
owned by the retired `client-daemon-tests` session-command suite.

## Confirmed resource close custody

The window retains confirmed closes independently of their mounted pane. Session
placements capture their original acquisition request AND full service identity;
queued work resolves only that exact workspace/service/backend authority, never
the newest owner of a workspace key. Same-workspace reacquisition (even a failed
one) or reconnection revokes pre-commit authority. Unrelated workspace focus does
not. A prepared receipt with revoked authority submits exactly one cancellation
on its original transport and retains its original cancellation handle. Once
commit is admitted, replacement cannot redirect, replay or abort its outcome.

Pending and outer polling `Busy` retain the original request handle. A definitive
operation refusal is dismiss-only. Preparing cannot execute teardown; a terminal
prepare deadline is definite. A commit deadline is definite only for the service's
resource-free `DeadlineExceeded` receipt with exact detail
`preparation admission deadline exceeded`, refusing queued execution. Generic or
resource-scoped commit deadlines, partial teardown and ambiguous transport retain
the original owner, handle and non-dismissible capture as an Unknown tombstone,
without replay or fictional recovery polling against a replacement.

Each success settles before the next resource is admitted. Settlement ignores
only observational transcript revision: workspace, acquisition request, service,
key, opening incarnation and runtime generation must still match. Current exact
placement/capture and confirmation guards (including revision) remain intact.
Completed/active/not-yet-admitted identities survive partial failure; dismissal
and a new intent cannot close an already settled resource again. Replacements
survive old successes. Whole-leaf topology retires only when no resource remains.

File Save/Discard/KeepOpen continues through the real `Editor.close_retained`
receipt, preserving `decision_submitted` and saving/retiring phase precedence.
Terminal preparation, authority request, retired binding and matching close
request/generation fences remain unchanged. Current tracked prepare→Actor
activation acknowledgement→placement publication and exact replacement locks
remain the navigation/ownership authority, not close submission.

Production-path in-memory regressions are in
[`runtime/closing/tests.rs`](src/nsh/runtime/closing/tests.rs) and
[`window/closing/tests.rs`](src/nsh/window/closing/tests.rs), with real Editor
actor decisions in `window/closing/tests/files.rs`. They cover original handles,
replacement, exact cancellation, typed refusal/Unknown, post-confirmation revision
10→11 drift and partial settlement. Queue expiry fixtures do not run the service
scheduler; separate unchanged service admission tests establish that producer.
These checks do not establish native desktop, physical backend or real-PTY
acceptance.

## Checks

From the repository root:

```sh
cargo ck -p octarium-client
cargo ckt -p octarium-client
cargo nextest run -p octarium-client --lib
```

`tests/` retains client-only source-level controls. Socket, startup, UI integration,
agent, filesystem, Git and PTY process tests lived in the retired shared suite;
they are not retained here. The wrapper's default mode and old `ui-tests`,
`client_startup`, `client_ui`, `management` and `installed_pi` selections still
refer to that missing package and are not current checks. See the
[root README](../../README.md) for the remaining explicit-command artifact mode.
Current unit tests do not replace the retired cross-process coverage. Never run
live-provider controls as part of an offline check.

See [the project documentation](../../docs/README.md),
[code index](../../docs/code-index/README.md) and
[NSH implementation boundary](src/nsh/README.md).
