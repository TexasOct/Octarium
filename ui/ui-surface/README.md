# UI surface contributions

`octarium-ui-surface` defines the in-process NSH page interfaces. Feature crates implement `Page` on their own types and implement `WindowPage`, `DockPage`, or `DrawerPage` to declare supported placements. The client supplies feature state and capabilities when registering a factory, then mounts by surface and stable namespaced page ID.

`Registry` rejects duplicate IDs and retains factories. The client registers Workspace, Local Draft and Settings in the window, and Files, Subagents and Git in the right drawer. The surface crate owns retained window-page visibility, Dock body geometry and clipping, drawer chrome and segment selection, and popup menu interaction. Each retained Dock instance uses the shared tile body with its existing resource identity. The client supplies navigation state, focus and resize adapters, and resource-specific callbacks.

- [Page contracts](src/lib.rs)
- [Registry](src/registry.rs)
- [Window frame](src/window.rs), [Dock frame](src/dock.rs), [Dock splitter](src/dock/splitter.rs), [Drawer](src/drawer.rs), and [menu controls](src/menu.rs)

[Dock tiling](src/dock/tiling.rs) owns split-tree operations and geometry. The
client holds the live tree, associates panes with resources and adapts its stored
layout format. The compact projection does not modify the tree.

The Dock splitter owns pointer, keyboard and accessibility input. The client
provides the displayed layout and navigation guard, and applies ratio proposals
to the active topology. [Dock tab drag](src/dock/drag.rs) owns the native move
responder, asynchronous measurements and header slot hit-testing. The host
wraps only the primary tab target (not its close sibling) and supplies capture,
freshness, drop decisions and commit. [Dock activity marks](src/dock/marks.rs) render status dots, halos and glyphs with reduced-motion support; the host owns unread results and flash lifetime. [Drawer resize](src/drawer/resize.rs) owns drag preview,
width commit, and accessibility steps. The host supplies the displayed width,
limits, navigation guard and a retained state scope shared across mounts.
- [Files drawer contribution](../ui-files/src/view/files/drawer.rs)

[Toast presentation](src/notifications.rs) owns the stack, transitions, locale-at-render and occlusion. The window owns admission, expiry policy and exact recovery actions.

[Naming dialog](src/naming.rs) renders the controlled input used by Rename and New File. The caller owns validation, operation identity and focus return.

Run `cargo nextest run -p octarium-ui-surface --lib` for the scoped checks.
