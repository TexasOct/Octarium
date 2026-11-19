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
| Workspace selection, layout projection and navigation disclosure | [client NSH implementation](../../../apps/octarium-client/src/nsh/README.md) (`selection.rs`, `ui/shell/`) | App-owned values; Backend-local IDs scoped by client adapter. Retained Modern Pane/Settings composition is mounted; full Dock restore and final close orchestration remain unmounted; the former `ui-app`/`ui-shell`/`ui-workspace` crates are [retired](../../../.archive/nsh-client-ui-boundary/README.md) |

## Follow the production path

1. [Client main](../../../apps/octarium-client/src/main.rs) calls the official
   [NSH launch](../../../apps/octarium-client/src/nsh.rs), which mounts the native UI.
2. [The NSH App runtime startup](../../../apps/octarium-client/src/runtime/lifecycle.rs) captures the
   shared [managed profile](../../../apps/octarium-client/src/ipc/connector.rs).
   Default local startup uses the existing daemon manager; an explicit socket is attach-only.
3. The [headless IPC module](../../../apps/octarium-client/src/ipc.rs) connects to
   the daemon, acquires the exact workspace key and publishes a fresh snapshot.
4. [Daemon main](../../../apps/octarium-daemon/src/main.rs) composes
   [product profiles](../../../apps/octarium-daemon/src/agents.rs),
   [backend resources](../../../apps/octarium-daemon/src/backend.rs) and
   [IPC dispatch](../../../apps/octarium-daemon/src/ipc.rs).
5. [The NSH app](../../../apps/octarium-client/src/nsh/app.rs) injects feature and
   platform capabilities. [Surface composition](../../../apps/octarium-client/src/nsh/app/surfaces.rs)
   registers and mounts the retained pages. [View state](../../../apps/octarium-client/src/nsh/window.rs) owns reactive
   bindings; [layout](../../../apps/octarium-client/src/nsh/ui/shell/layout.rs) owns geometry;
   [native styles](../../../ui/ui-theme/src/style.rs) adapt the shared
   [Modern tokens](../../../ui/ui-theme/src/design.rs). Feature panels retain their
   controls; the worker retains observations and original command handles.
6. [Transcript projection](../../../ui/ui-message/src/transcripts.rs), called by the
   [App runtime projection](../../../apps/octarium-client/src/runtime/projection.rs), consumes
   the original [Presentation and ActivityGroups](../../../ui/ui-message/README.md).
   [Native text/image reading](../../../ui/ui-text/README.md) replaces their GPUI
   painting; it does not replace source identity or business authority. The former
   GPUI executable initializer and AppView/Shell/Dock reference sources are removed;
   their history is migration evidence, not a second runnable client or fallback.

7. [NSH workspace navigation](../../../apps/octarium-client/src/nsh/ui/shell/sidebar.rs)
   delegates hydration/disclosure to the shared neutral `NavigationModel` and keeps
   exact backend-qualified actions in the adapter. [SettingsPanel](../../../ui/ui-settings/src/view/panel.rs)
   owns retained category/search/font state and the preference worker; the client
   mounts its sidebar/page/title/effective-appearance projections once.
   [Agent picker](../../../ui/ui-sessions/src/controller/actions/picker.rs)
   retains one atomic creation request; native selection never mutates source ownership.
8. [App runtime composition](../../../apps/octarium-client/src/runtime/lifecycle.rs)
   captures draft storage policy once and injects a lazily opened persistence factory
   into the [draft owner](../../../ui/ui-sessions/src/controller/drafts/composer.rs).
   Recovery keeps claim/ACK protocol in [queue/recovery](../../../ui/ui-sessions/src/controller/queue/recovery.rs)
   and local durable import proofs in the draft owner.

9. [Workspace Editor](../../../ui/ui-files/src/view/editor/body.rs) is a
   Pane peer of Sessions and Terminal. [Its actor](../../../ui/ui-files/src/editor.rs)
   retains canonical file buffers across navigation, owns a separate acquired
   file lane and uses the original store FileResource transitions. File drafts
   use the detached client's existing scoped generation, not the session
   composer's namespace. See the [recovery scope](../../../apps/octarium-client/src/nsh/README.md#workspace-file-editor)
   for native acceptance and remaining editor features.

Closing an observation does not stop daemon execution. Explicit session stop,
terminal close, captured registry removal and daemon shutdown are separate
operations. Client-only preference/draft writes never mutate backend storage.
The independent cross-process integration package has been retired. The wrapper's
remaining explicit-command artifact mode is described in the root README; its
default mode is not a runnable suite. Current app unit tests do not establish
replacement cross-process coverage.

## Verification

Use the package commands and source maps in the two app READMEs and the
[root README](../../../README.md) for the final workspace gate. Real daemon tests
own disposable stores, roots and child cleanup. Offline and virtual UI evidence
is not native OS or real-provider acceptance.

For NSH layout, styling, interaction states or UI review, start with
[DESIGN.md](../../../DESIGN.md), the [UI contracts](../../spec/ui/README.md)
and the [NSH implementation boundary](../../../apps/octarium-client/src/nsh/README.md).
Historical GPUI instructions are not a current build prerequisite.
