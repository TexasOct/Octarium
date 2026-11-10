# Client UI and daemon composition

[Code index](../README.md) · [Documentation](../../README.md)

This route follows the client UI into the retained application and its daemon
connection. `octarium-desktop` and the shared `builtin-agents` crate have been
removed; the directory name of this index is retained for existing links.

## Choose an owner

| Task | Owner | Boundary |
| --- | --- | --- |
| UI launch, native window adapters, rendering, client preferences and drafts | [octarium-client](../../../apps/octarium-client/README.md) | No local execution fallback in the default graph |
| Default NSH entry, session reading/composer, appearance preferences and new-agent-session controls | [client NSH implementation](../../../apps/octarium-client/src/nsh/README.md) | Existing Backend and neutral owners; scoped native adapters, no rollback executable |
| Store ownership, product registration, sessions, filesystem, Git and PTY | [octarium-daemon](../../../apps/octarium-daemon/README.md) | Authenticated operations and daemon-owned execution resources |
| Startup publication, selected/resident workspaces and close policy | [ui-app](../../../crates/ui-app/README.md) | Retained application policy |
| Pane chrome, drawers, notices and native titlebar options | [ui-shell](../../../crates/ui-shell/README.md) | Host-supplied views and actions |
| Shared navigation hydration/disclosure model consumed by NSH | [ui-workspace](../../../crates/ui-workspace/README.md) | Backend-local IDs scoped by client adapter; Dock/close reference modules are not current compiled exports |

## Follow the production path

1. [Client main](../../../apps/octarium-client/src/main.rs) calls the official
   [NSH launch](../../../apps/octarium-client/src/nsh.rs), which mounts the native UI.
2. [The NSH worker](../../../apps/octarium-client/src/nsh/controller/connection.rs) captures the
   shared [managed profile](../../../apps/octarium-client/src/ipc/managed.rs).
   Default local startup uses the existing daemon manager; an explicit socket is attach-only.
3. The [headless IPC module](../../../apps/octarium-client/src/ipc.rs) connects to
   the daemon, acquires the exact workspace key and publishes a fresh snapshot.
4. [Daemon main](../../../apps/octarium-daemon/src/main.rs) composes
   [product profiles](../../../apps/octarium-daemon/src/agents.rs),
   [backend resources](../../../apps/octarium-daemon/src/backend.rs) and
   [IPC dispatch](../../../apps/octarium-daemon/src/ipc.rs).
5. [The NSH app](../../../apps/octarium-client/src/nsh/ui/app.rs) assembles the native
   panes. [View state](../../../apps/octarium-client/src/nsh/ui/state.rs) owns reactive
   bindings; [layout](../../../apps/octarium-client/src/nsh/ui/shell/layout.rs) owns geometry;
   [native styles](../../../apps/octarium-client/src/nsh/ui/shell/style.rs) adapt the shared
   [Modern tokens](../../../crates/ui-theme/src/design.rs). Feature panels retain their
   controls; the worker retains observations and original command handles.
6. [Transcript transport](../../../apps/octarium-client/src/nsh/controller/session/transcript.rs) consumes
   the original [Presentation and ActivityGroups](../../../crates/ui-message/README.md).
   [Native text/image reading](../../../crates/ui-text/README.md) replaces their GPUI
   painting; it does not replace source identity or business authority. The former
   GPUI executable initializer is removed. Remaining AppView/Shell/Dock feature
   owners are migration inputs, not a second runnable client or fallback.

7. [NSH workspace navigation](../../../apps/octarium-client/src/nsh/ui/shell/navigation.rs)
   delegates hydration/disclosure to the shared neutral `NavigationModel` and keeps
   exact backend-qualified actions in the adapter. [Frontend preference selection](../../../apps/octarium-client/src/nsh/ui/settings/selection.rs)
   owns the original `SettingsState`; the [preference worker](../../../apps/octarium-client/src/nsh/controller/preferences.rs)
   retains the store/coordinator. The settings page is still being rebuilt.
   [Agent picker](../../../apps/octarium-client/src/nsh/controller/agent/picker.rs)
   retains one atomic creation request; native selection never mutates source ownership.
8. [Connection composition](../../../apps/octarium-client/src/nsh/controller/connection.rs)
   captures draft storage policy once and injects a lazily opened persistence factory
   into the [draft owner](../../../apps/octarium-client/src/nsh/controller/draft/composer.rs).
   Recovery keeps claim/ACK protocol in [queue/recovery](../../../apps/octarium-client/src/nsh/controller/queue/recovery.rs)
   and local durable import proofs in the draft owner.

9. [Workspace Editor](../../../apps/octarium-client/src/nsh/ui/editor.rs) is a
   Sessions peer. [Its controller](../../../apps/octarium-client/src/nsh/controller/editor.rs)
   retains canonical file buffers across navigation, owns a separate acquired
   file lane and uses the original store FileResource transitions. File drafts
   use the detached client's existing scoped generation, not the session
   composer's namespace. See the [recovery scope](../../../apps/octarium-client/src/nsh/README.md#workspace-file-editor)
   for native acceptance and remaining editor features.

Closing an observation does not stop daemon execution. Explicit session stop,
terminal close, captured registry removal and daemon shutdown are separate
operations. Client-only preference/draft writes never mutate backend storage.
Cross-boundary fixtures live in the independent integration suite run by
`python3 scripts/test_client_daemon.py` and use real daemon processes; neither app
depends on the other for tests.

## Verification

Use the package commands and source maps in the two app READMEs and the
[root README](../../../README.md) for the final workspace gate. Real daemon tests
own disposable stores, roots and child cleanup. Offline and virtual UI evidence
is not native OS or real-provider acceptance.

Before GPUI implementation read the [Kit skill](../../../.agents/skills/gpui-kit/SKILL.md).
For layout, styling, interaction states or UI review also read the
[design guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md).
