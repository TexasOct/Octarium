# Client UI and daemon composition

[Code index](../README.md) · [Documentation](../../README.md)

This route follows the client UI into the retained application and its daemon
connection. `octarium-desktop` and the shared `builtin-agents` crate have been
removed; the directory name of this index is retained for existing links.

## Choose an owner

| Task | Owner | Boundary |
| --- | --- | --- |
| UI launch, native window adapters, rendering, client preferences and drafts | [octarium-client](../../../apps/octarium-client/README.md) | No local execution fallback in the default graph |
| Store ownership, product registration, sessions, filesystem, Git and PTY | [octarium-daemon](../../../apps/octarium-daemon/README.md) | Authenticated operations and daemon-owned execution resources |
| Startup publication, selected/resident workspaces and close policy | [ui-app](../../../crates/ui-app/README.md) | Retained application policy |
| Pane chrome, drawers, notices and native titlebar options | [ui-shell](../../../crates/ui-shell/README.md) | Host-supplied views and actions |
| Navigation, Dock insertion/restoration and mounted close targets | [ui-workspace](../../../crates/ui-workspace/README.md) | Retained layout and navigation presentation |

## Follow the production path

1. [Client main](../../../apps/octarium-client/src/main.rs) initializes
   [composition](../../../apps/octarium-client/src/composition.rs) and the UI kit.
2. [Native composition](../../../apps/octarium-client/src/windows/native.rs) supplies
   [RemoteStartup](../../../apps/octarium-client/src/app/startup/remote.rs) to the
   [application launch seam](../../../crates/ui-app/src/launch.rs).
3. The [headless IPC module](../../../apps/octarium-client/src/ipc.rs) connects to
   the daemon, acquires the exact workspace key and publishes a fresh snapshot.
4. [Daemon main](../../../apps/octarium-daemon/src/main.rs) composes
   [product profiles](../../../apps/octarium-daemon/src/agents.rs),
   [backend resources](../../../apps/octarium-daemon/src/backend.rs) and
   [IPC dispatch](../../../apps/octarium-daemon/src/ipc.rs).
5. [AppView](../../../crates/ui-app/src/app.rs) retains Shell and Settings and
   coordinates selected/resident workspaces. [ShellView](../../../crates/ui-shell/src/view.rs)
   mounts supplied slots; [navigation](../../../crates/ui-workspace/src/navigation.rs)
   emits intents and [Dock hosting](../../../crates/ui-workspace/src/dock.rs) retains views.

Closing an observation does not stop daemon execution. Explicit session stop,
terminal close, captured registry removal and daemon shutdown are separate
operations. Client-only preference/draft writes never mutate backend storage.
Cross-boundary fixtures live in the independent
[client/daemon test package](../../../crates/client-daemon-tests/README.md) and
use real daemon processes; neither app depends on the other for tests.

## Verification

Use the package commands and source maps in the two app READMEs and the
[root README](../../../README.md) for the final workspace gate. Real daemon tests
own disposable stores, roots and child cleanup. Offline and virtual UI evidence
is not native OS or real-provider acceptance.

Before GPUI implementation read the [Kit skill](../../../.agents/skills/gpui-kit/SKILL.md).
For layout, styling, interaction states or UI review also read the
[design guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md).
