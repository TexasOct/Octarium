# octarium-client

The client owns the native UI, rendering, input, navigation and client-only
preferences/drafts. `octarium-ui` is the application binary. There is no separate
`octarium-desktop` crate.

The `octarium-ui` entry uses NSH. Its worker captures the default
`managed_profile_from_environment` or an explicitly selected attach-only profile,
and connects through the shared lane factory backed by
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

Worker failures retain a finite typed cause, API code, scope, recovery category and
action/poll duration, with run-local opaque service/workspace/request references.
The duration is not connection uptime. Terminal failures are not advisory-coalesced.
UI notification admission is DEBUG, not a duplicate backend ERROR. These references
do not correlate different processes or logging runs.

### Earlier-history paging

Older saved-session pages contain up to 512 native records, regardless of
individual record size or page bytes. The client still applies its display
window by item count. The daemon streams the page in bounded frames, without
applying the general IPC object-size limit. Byte counters in diagnostics are
measurements, not page limits. A very large record can use more memory and take
longer to load. Metadata validation and request deadlines still apply. General
IPC limits still apply to other operations, including initial subscription
snapshots. Upgrade and restart the client and daemon together (framing protocol
6, payload schema 27).

### Diagnosing earlier-history loads

Reproduce after restarting both the client and daemon. With the default filter
(`warn,octarium=info`), look for these events in the JSONL files under
`$HOME/.octarium/logs/daily/run-*/` (or under `OCTARIUM_LOG_DIR`):

- `client.history.query` and `daemon.history.query`: compare `request_sequence`
  within the same connection and reproduction window. The client can report
  transport/timeout failures even when the query never reaches daemon dispatch.
- `daemon.history.delivery`: distinguishes queued fragments from a framing or queue
  failure. `queued` means the daemon queued the entire reply, not that the client
  received it.
- `history.page.read`: compare `backend_sequence` with the daemon query record.
  `stage` and `cause` distinguish admission, view expiration, anchor fallback,
  native read errors, and publication failure. `registry_busy` means the workspace
  registry lock was unavailable; `scope_changed` means the session scope or
  ownership could not be confirmed and the page was refused. On `Busy`, the
  client waits at least 150 ms and retries once with the same cursor if the
  session scope is still current. A scope mismatch is not auto-retried.
- `pi.history.native_failure`: gives the native open/read failure category in
  the daemon log. This record has no request sequence; use the adjacent service
  record to identify the failed query.

For client paging decisions before and after IPC, start the client with
`OCTARIUM_LOG='warn,octarium=info,octarium::ui::history=debug'`. These events use
Octarium's structured logger across crates and do not need another `tracing`
subscriber. A resubmitted query is marked `retry=true` in
`ui.history.page.requested`. These events do not include session contents, paths,
or cursor values.

## Connection health

Each physical RemoteClient has one reader and a weak-owner liveness monitor.
After 15 s without validated inbound traffic it attempts one nonce Ping, with a
2 s writer-admission deadline and a 10 s response deadline after sending. Missing
Pong reports advisory health degradation only; it does not automatically disconnect,
reconnect or replay operations. Pending Ping is serviced between complete request
frames without interleaving business batches. The daemon uses a separate bounded
Pong reserve and yields to waiting business after at most four Pongs. Synchronous
routing, total physical-write deadlines and old-peer compatibility remain open,
so this is not bounded blackhole detection. Actual EOF, malformed control
payloads and transport-write failures still fail closed. Original pending results
become Unknown rather than being resent.

Workspace resubscribe failure can withdraw only that observation while another RPC
on the transport remains usable. Runtime BackendOwner captures one profile and
control owner; the UI still has one active backend. Saved registrations and explicit
startup selection are implemented below; a simultaneous multi-backend UI, automatic
observation recovery and backend-wide background metadata/content synchronization
remain future work in the
[connection implementation plan](../../docs/plans/11-15-client-connections/README.md).

## Saved daemon registrations

Registration currently provides the flow, not remote deployment or a native
connection-management panel. Both executables accept the same commands before
logging/native initialization (replace `octarium-ui` with `octarium-ui-gpui` as needed):

```sh
octarium-ui daemons add-local work "Work" /absolute/path/to/daemon.sock
octarium-ui daemons list
octarium-ui daemons check work
octarium-ui --daemon work
# Remote daemons need not exist to save an entry:
octarium-ui daemons add-remote remote "Remote" example.test 7878
octarium-ui daemons edit-remote remote "Remote renamed" example.test 7879
octarium-ui daemons remove remote
```

`add-local`/`edit-local` take ID, label and absolute socket; remote variants take
ID, label, host, port and an optional SHA-256 SPKI hex pin. `list` is offline:
local entries show Disconnected, remote entries Unsupported, never a fabricated
online state. `check` opens a real attach-only local connection, validates the
registry, durably pins its BackendId on first success, and releases the check
connection. It does not leave a background connection running. `--daemon ID`
requires that prior verification and checks the saved backend identity on each
new lane. Missing/unsupported/wrong-identity profiles fail without falling back
to managed startup. `--daemon`, `--socket` and the scroll diagnostic are exclusive.

The version-1 catalog is `client/daemon-profiles-v1.json` under the captured
client directory (default `$HOME/.octarium/client`). It contains endpoints,
labels, revisions and optional verified BackendIds, not tokens, private keys,
leases or live status. Writes use a stable lock, revision checks, private temporary
files, rename and directory sync; read-only commands neither create directories
nor repair permissions. Unsafe ancestors/files, corrupt/future versions and stale
edits are refused rather than overwritten. A verified endpoint cannot be edited
to another endpoint: remove and explicitly register again. Duplicate endpoints
and already-bound BackendIds are rejected, not implicitly merged.

The headless `daemon_profiles` API exposes the same explicit connect/disconnect/
remove flow for a worker owner, with at most 64 saved entries and 8 live owners.
Disconnect/remove releases only that owner; original operation holders retain
their original lane custody. It never stops a daemon or deletes backend data.
Remote registrations can be saved/edited/removed but connection returns Unsupported
without a network attempt. No pairing, credentials, QUIC connection, remote
process management or concurrent multi-daemon UI is claimed.

Current delivery is a multi-daemon-ready registration/connection-owner framework
with normal local connectivity; actual multi-daemon integration is deferred.
Default startup still uses the captured local managed profile, without loading a
registration catalog or requiring `daemons check`. Explicit `--socket PATH`
remains attach-only. Only the optional `--daemon ID` path reads a verified
registration. The real managed-worker regression in
`src/runtime/workspace/backend/tests/managed.rs` covers startup without a client
registration directory, authenticated registry access, explicit attach and reuse
of the same worker on reconnect. It owns a fixture supervisor; detached
supervisor bootstrap is not exercised by that test.

Other workspaces may consume the registration flow for display. Read `ProfileStore::load` for persisted
`ProfileCatalog`/`ProfileRecord` data: `id` identifies the registration,
`configuration.label`/`endpoint` describe it, and optional `expected_backend`
means verified identity, not liveness. Do not treat a saved entry, successful
prior check, endpoint or label as an online backend. Live `ProfileStatus` belongs
to the owner that actually holds the connection; offline lists cannot attest
to another process's connection. No native display work needs to start a daemon
or implement remote transport merely to render registrations.

## Find code by workspace UI area

| Change | Start here |
| --- | --- |
| Workspace landing, split layout or mounting retained editors | [Workspace page](src/nsh/ui/pages/workspace.rs); [native hosts](src/nsh/ui/hosts/) keep editor and terminal identity independent of tab position |
| Pane card or tab strip | [Dock card](src/nsh/ui/dock/card.rs) and [tabs](src/nsh/ui/dock/tabs.rs); pane selection and placement belong to [window/pane](src/nsh/window/pane.rs) |
| Inspector frame or its panel lineup | [Shell inspector](src/nsh/ui/shell/inspector.rs) supplies the frame; [workspace inspector](src/nsh/ui/pages/workspace/inspector.rs) mounts Files, Subagents and Git and connects their actions |
| Rename or New File dialog | [Shared naming form](../../ui/ui-surface/src/naming.rs); [client binding](src/nsh/ui/shell/naming.rs) supplies operation identity, validation and actions |
| Local draft editing surface | [Draft composer panel](../../ui/ui-sessions/src/composer/view/draft_panel.rs); the [draft page](src/nsh/ui/pages/workspace_draft/page.rs) owns persistence, settings discovery and first-send wiring |
| Content inside an inspector panel | [ui-files](../../ui/ui-files/README.md) owns the file tree and Git panel; [ui-subagents](../../ui/ui-subagents/README.md) owns the Subagents panel |

## Source map

| Entry | Responsibility |
| --- | --- |
| [src/main.rs](src/main.rs), [src/nsh.rs](src/nsh.rs), [src/nsh/README.md](src/nsh/README.md) | Official NSH executable, CLI/native launch and session UI; no agent hooks or product registrations |
| [src/gpui_main.rs](src/gpui_main.rs), [src/nsh/gpui.rs](src/nsh/gpui.rs), [src/nsh/gpui/native.rs](src/nsh/gpui/native.rs) | GPUI Fast desktop host for `octarium-ui` (and `octarium-ui-gpui` alias) on macOS; GPUI Fast native surfaces retain the AppKit composer/terminal |
| [src/nsh/app.rs](src/nsh/app.rs), [src/nsh/app/](src/nsh/app/) | Composition root for feature registration, preferences, feedback and key bindings |
| [src/nsh/ui.rs](src/nsh/ui.rs), [src/nsh/ui/](src/nsh/ui/) | Client-specific shell, Dock tabs, conversation adapters and retained-host mounting; shared presentation lives in the UI crates |
| [src/runtime.rs](src/runtime.rs), [src/runtime/](src/runtime/), [src/runtime/snapshot.rs](src/runtime/snapshot.rs) | App runtime (worker lifecycle, workspace acquisition, feature composition, intent admission and session close) and the App's published model; no native controls or daemon execution |
| [src/nsh/window.rs](src/nsh/window.rs), [src/nsh/window/session/agent.rs](src/nsh/window/session/agent.rs) | Window-owned Pane/selection, BSP topology, resource placement, close custody and composition pins; dock values are window-owned and UI only renders them, created-session navigation for an agent change (`AgentActions` injected into the `ui-sessions` selector) and the frame poll |
| [src/runtime/rename.rs](src/runtime/rename.rs), [src/nsh/window/rename.rs](src/nsh/window/rename.rs), [src/nsh/ui/shell/naming.rs](src/nsh/ui/shell/naming.rs) | Captured workspace name-only CAS, retained original outcome, window-owned naming state and shared Modern dialog; sidebar context and header actions share the owner |
| [src/nsh/window/files/create.rs](src/nsh/window/files/create.rs), [receipts](src/nsh/window/files/create/receipts.rs) | Retained New File form and explicit inspection of its in-memory original; the runtime owns grants and queries. |
| [src/ipc.rs](src/ipc.rs), [src/ipc/](src/ipc/) | Carrier-independent headless IPC client, correlation, remote Backend, workspace observation, Git and PTY adapters |
| [src/ipc/connect.rs](src/ipc/connect.rs), [tests](src/ipc/connect/tests.rs) | Injected `BusinessConnector` supplies authenticated business connections to control/workspace adapters; the same path is tested with non-cloneable in-memory handles |
| [src/ipc/files/](src/ipc/files/), [src/ipc/git/service.rs](src/ipc/git/service.rs) | Files seams over the acquired lane: tree `WorkspaceService` + daemon watch, editor `SourceFiles`, Git `GitService`; all Wire encoding stays here |
| [src/ipc/dial/connector.rs](src/ipc/dial/connector.rs), [local composition](src/ipc/dial/local.rs), [daemon lifecycle](src/ipc/dial/daemon.rs) | Native Unix dialing, token lookup, output connector and captured local management/startup authority; local convenience constructors delegate to the injected factory |
| [src/ipc/control.rs](src/ipc/control.rs), [src/ipc/control/import.rs](src/ipc/control/import.rs), [src/ipc/remote.rs](src/ipc/remote.rs), [framed connection](src/ipc/framed_connection.rs) | Typed control/custody and migration envelope validation, request correlation and handshake; concurrent driver consumes explicit `FrameLane` reader/writer/cancel handles, never clones a native socket; no App document codec or local preference store |
| [src/ipc/remote/control_lane.rs](src/ipc/remote/control_lane.rs) | Lifetime of one control connection: the reader and writer share its first failure, pending calls, subscriptions and PTY output scopes. On disconnect, calls and subscriptions settle before PTY callbacks run. |
| [src/ipc/control/provisioning/execution.rs](src/ipc/control/provisioning/execution.rs) | Headless consuming Execute on one captured control lane and full-reservation-correlated Inspect; exact prepared identity projects into append-only local custody, not a restorable send permit; no local draft settlement or mounted Send |
| [src/ipc/control/provisioning.rs](src/ipc/control/provisioning.rs), [registry](src/ipc/control/registry.rs), [provisioning/execution](src/ipc/control/provisioning/execution.rs) | Prepared original registry mutation, captured-lane receipts and consuming Execute custody; missing, reserved, busy and unknown never replay. |
| [src/runtime/files/create/coordinator.rs](src/runtime/files/create/coordinator.rs) | Bounded off-UI file-create custody: admission and leaseless preparation, original-only receipts, and no Execute path on recovery. |
| [src/nsh/window/provisioning.rs](src/nsh/window/provisioning.rs) | Window-facing handles for the in-memory first-send attempt and project-settings discovery; nothing is persisted. |
| [Daemon CLI](src/nsh/launch/daemons.rs) | AppKit and GPUI launch commands for daemon registrations; the reusable catalog and connection API live in [daemon](src/daemon.rs). |
| [Conversation view](src/nsh/ui/conversation_view.rs) | Presents the selected session’s transcript and composer; the workspace page owns their placement. |
| [Workspace page](src/nsh/ui/pages/workspace.rs) | Workspace landing, the retained pane frame and native host placement. |
| [src/nsh/ui/pages/workspace_draft.rs](src/nsh/ui/pages/workspace_draft.rs), [page](src/nsh/ui/pages/workspace_draft/page.rs), [document](src/nsh/ui/pages/workspace_draft/document.rs), [target](src/nsh/ui/pages/workspace_draft/target.rs), [choices](src/nsh/ui/pages/workspace_draft/choices.rs) | Standalone pre-workspace draft page: composition, restored editor document and saved payload, project target, and agent/model/thinking choices; Send stays in [first_send](src/nsh/ui/pages/workspace_draft/first_send.rs). |
| [src/runtime/provisioning.rs](src/runtime/provisioning.rs) | One in-memory first send: Reserve then Execute on a worker thread, reporting the native acceptance used to open the destination. No client-side draft store, lease or recovery. |
| [src/nsh/ui/pages/workspace_draft/first_send.rs](src/nsh/ui/pages/workspace_draft/first_send.rs) | Mounted Pi text Send and Check original send. Correlates settlement with the draft editor and the current workspace presentation. |
| [src/logging.rs](src/logging.rs) | Executable-scoped client logging: process role, default log root, lifecycle/connect/worker events and the 500 ms shutdown budget |
| [src/daemon_profiles.rs](src/daemon_profiles.rs), [src/daemon_profiles/](src/daemon_profiles/) | Saved registration validation, bounded versioned catalog, explicit attach-only connection flow and shared CLI; no remote deployment or native panel |
| [src/preferences.rs](src/preferences.rs) | App-owned worker-only preference bootstrap: missing-only import, document decoding, local store assembly and the Settings store opener; remote operations use typed IPC contracts |

`scroll-memory` is a default feature and `octarium-ui` is the default binary; NSH
is built unconditionally into `octarium-client` (there is no `nsh` feature gate).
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
`default-features = false` disables `scroll-memory` without removing NSH or the
re-exported IPC/registration library API.
The retired independent client/daemon integration suite used the headless IPC
exports; focused Unix output, heartbeat, runtime-withdrawal and independent
backend-owner tests now run isolated real daemon children. Run them through
`python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib`
so the daemon artifact is supplied without attaching to a user daemon. They do not
replace the whole retired suite. Neither application imports the
other for tests. Public connection/backend types remain re-exported from the crate root.

## GPUI Fast host (macOS)

On macOS, `octarium-ui` (as well as the `octarium-ui-gpui` alias binary) runs
the NSH App on `nsh-platform-gpui` unconditionally—no `nsh-gpui` feature flag is
needed. This is the same NSH App, theme, session projection and daemon client;
it is not a restoration of the retired GPUI application. Build the companion
binaries for managed startup, then build/run the release host:

```sh
cargo build --release --locked -p octarium-daemon -p octarium-supervisor \
  --bin octarium-daemon --bin octarium-supervisor
cargo build --release --locked -p octarium-client --bin octarium-ui
./target/release/octarium-ui
# Attach-only alternative; never starts a daemon:
./target/release/octarium-ui --socket /path/to/daemon.sock
```

The `runtime-shaders` backend feature compiles Metal shaders at runtime, avoiding
a build-time Metal Toolchain requirement; first-launch shader compilation is
part of the startup cost. The isolated `--scroll-memory` fixture, driver and
transcript run on this GPUI host via `octarium-ui`:

```sh
./target/debug/octarium-ui --scroll-memory --messages 1000 --cycles 1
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
cargo test -p octarium-client --test gpui_native_navigation --locked --offline
```

The app-owned GPUI adapter uses an ordinary NSH layout slot and a zero-area
native endpoint. GPUI's cached native input bounds stay empty; the pinned macOS
attachment's app-owned NSView subclass expands the visual frame without replacing
the editor/grid or its responder and pointer-capture identity. This avoids both
NSH's native hitbox and GPUI's separate rectangular composition input barrier.
Measured menu, drawer, tooltip and toast regions drive the same native paint mask
and hit-test holes. Explicit ancestor viewport scopes retain rectangular/rounded
clipping, including deferred retained Dock rows, without creating new body owners.
Parked attachments release their Core Animation coverage masks and apply the
latest coverage before becoming visible. Full-slot rectangular clips use the
attachment layer's own bounds clipping.
Full-window modals block background native input without erasing the whole
native slot; measured dialog cards mask only their own paint regions. Other
backends keep their original native presentation; no upstream NSH/GPUI patch is
required.

The `gpui_composition_input` regression is opt-in only: it shows a real GPUI
window and briefly makes it key, which can trigger macOS crash reports or steal
focus from the developer's terminal. Ordinary test runs skip it unless
`OCTARIUM_TEST_REAL_GPUI_WINDOWS=1` is explicitly set. With that consent it uses
the production native adapter, a real NSH engine and AppKit events injected
through `NSApplication.sendEvent`, so AppKit's own hit testing, first-responder
changes and pointer capture run as they do for a user. It checks popup hitbox
routing, an actual menu action, a default animated modal confirmation and menu
reopening after dismissal, the keyboard handoff between the native composer and
an overlay's text field (including text composed by an input method, which
arrives through the window's first responder), and a toast dismissing by swipe
over the native slot.
The separate native navigation regression checks mask release across park/reveal
cycles, rounded clips, size-only resizing and retained input views. The real GPUI
test's `basic` mode checks parking and layout updates on the same attachment.
Neither replaces interactive acceptance of AppKit first-responder transitions,
IME candidate windows or drag capture across overlays. GPUI Tab order and modal
focus trapping are not integrated with these AppKit responders. The attachment
bridge is pinned to GPUI Fast 0.1.15
and rejects an unexpected attachment class rather than silently losing input.

```sh
# Manual opt-in only; do not run without consent on the active desktop.
OCTARIUM_TEST_REAL_GPUI_WINDOWS=1 cargo test -p octarium-client \
  --test gpui_composition_input --locked --offline
```

The `terminal` mode is the `NativeView` migration preflight. It opens a
single pane with the real AppKit grid attached directly to GPUI, without the
legacy bridge. It checks rounded-corner hit testing, popup click routing and
recovery, and the first responder's marked-text lifecycle. Visual clipping,
physical IME input and candidate windows still require manual acceptance.
To run only this mode, add `-- terminal` to the opt-in command above.

`-- nsh-native-view` is a separate, currently failing migration diagnostic,
not part of the default suite. It runs the same kind of attachment through
NSH's `AppView`, with an NSH button overlapping the attachment and a control
button outside it. With the locked NSH backend, the uncovered attachment does
not receive the pointer and the overlapping button does not activate; the
control button does. Native hit testing and NSH overlay routing must both pass
before switching the production Terminal and composer registrations.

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
  Its injected connector returns the same explicit `FrameLane` reader/writer/cancel
  type as RPC (`OutputLane` is a re-export), without native handle cloning in the
  driver. Failed Bind/Ready setup cancels that lane and never retries a grant.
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
[`ipc/files/create.rs`](src/ipc/files/create.rs) is the background-only exclusive
file-create adapter. Capture checks the acquired lane's advertised feature and
full daemon identity. Non-cloneable preparation freezes the operation ID, name,
parent evidence and reserved request ID before sending; consuming Execute uses
only that exact acquired socket and never selects a replacement. The feature
owner must durably retain `FileCreateOriginal` before sending. Inspection may use
a replacement control lane for the same backend, but compares the entire frozen
intent, not just the operation ID. It preserves receipt phases and Missing/Busy/
Unknown without converting them into success or permission to retry. This adapter
does not itself persist client operation custody or mount the New file dialog.
[`ipc/control/provisioning.rs`](src/ipc/control/provisioning.rs) provides bounded
Reserve/Inspect adaptation. Preparation validates the served feature and full
expected service, freezes the original intent/workspace/session and request ID,
and sends nothing. Non-cloneable Execute consumes the exact admitted control
lane once, with no reconnect or automatic retry. Original-only Inspect may use a
same-backend replacement lane/new epoch; it validates the complete original and
receipt, preserving Missing/Busy/Unknown without execution permission. This
adapter alone does not durably retain client custody, mount Send or deliver a prompt.
The headless [`runtime/provisioning.rs`](src/runtime/provisioning.rs) runs one
first send from memory: a fresh operation ID, one Reserve, then one consuming
Execute on the same prepared lane. Nothing is persisted on the client; a failed or
unknown attempt leaves the page form intact and the user sends again.

Captured registry removal flushes client references, validates the original
registry authority and daemon-observed release proof, retires captured execution
resources, then performs a fenced store update. It is not an unguarded delete.
After disconnection, selecting the same workspace reacquires a new observation
incarnation and snapshot; old handles remain invalid and commands are not replayed.
New registry/settings operations also replace a closed control lane before sending,
with a backend-identity check. Original request outcomes, subscriptions and permission
grants stay bound to their original lane. A failed operation is never resubmitted.
There is no invisible automatic UI rebind or infinite background reconnect loop.
`ipc/control/registry.rs` prepares a registry mutation with its selected lane and
reserved original request ID before executing once off the UI/coordination
worker. Its observer checks only that lane's retained command outcome. Unknown
workspace rename results keep custody across dialog dismissal/navigation; the
header status action reopens the observer, never retries the mutation. Runtime
custody is independent of `BackendOwner`: an unresolved rename blocks another
rename for that BackendId, including a replacement epoch, but not another backend.
At most eight unresolved backend originals are retained; capacity refuses new
work without evicting old observers. Unsent queued work is definitively refused
on shutdown, including stop during blocking preparation. Already-started original
executors deliver their validated outcome to the ticket even after worker teardown;
only current exact-service observations may publish a label.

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
[`runtime/session/closing/tests.rs`](src/runtime/session/closing/tests.rs) and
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
