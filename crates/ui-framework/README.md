# ui-framework — retained page and window hosting

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-framework` wraps the live Kit Dock and normal Root/window host. It
owns generic panel registration, identity, lossless layout conversion, restore
correlation, presentation and exact close admission. Feature acquisition,
dirty-state decisions, persistence and shutdown stay with callers.

Read here to add a retained page, register a persisted kind, troubleshoot late
restore or stale close controls, or host the center tab row in window chrome.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs)
- [Adding a page](docs/adding-a-page.md): public API
  example, also included in facade rustdoc.
- [Dock snapshot contract](../../docs/spec/workspace/workspace-dock-snapshot-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [identity.rs](src/identity.rs), [registry.rs](src/registry.rs) | Scoped logical keys, retained instance map, pure codecs and caller-bound factories | [Public page registration guide](docs/adding-a-page.md) |
| [panel.rs](src/panel.rs), [presentation](src/panel/presentation.rs), [handle](src/panel/handle.rs) | Retained content/presentation and private Kit panel bridge | [UI module boundary](../../docs/spec/ui/ui-module-guidelines.md) |
| [dock.rs](src/dock.rs) | Live Dock area, registry, capture and shared close protocol | [Dock ownership](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [restore](src/dock/restore.rs), [placeholder](src/dock/placeholder.rs) | Preflight, exact saved-slot correlation, late replacement and preserved unavailable leaves | [Restore contract](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [skin](src/dock/skin.rs), [empty](src/dock/empty.rs), [strip](src/dock/strip.rs) | Material Dock actions, empty-center controls and host-rendered root tab strip | [Dock/UI guidelines](../../docs/spec/ui/ui-module-guidelines.md) |
| [close.rs](src/close.rs) | Captured panel requests and Pending/Accepted/Cancelled/Refused settlement | [Page close ownership](docs/adding-a-page.md) |
| [snapshot.rs](src/snapshot.rs) | Lossless neutral Dock wire conversion and resource-leaf encoding | [Snapshot contract](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [window.rs](src/window.rs), [window/close](src/window/close.rs) | Normal Root installation and window-local request fences | [Window chrome](../../.archive/gpui-widget-kit/window-chrome.md) and [Root callbacks](../../docs/spec/ui/ui-module-guidelines.md) |

A `HostScope`/`PanelKey` identifies a host binding; it grants no resource authority.
A plain page uses its existing Render/Focusable entity through registration.
Legacy feature panel adapters and application factories retain their own owners.

## Follow a change

[ui-workspace](../ui-workspace/README.md) composes workspace-specific Dock state;
[ui-app](../ui-app/README.md) binds feature factories and coordinates application
close through its [native close flow](../ui-app/src/app/native.rs).
[ui-shell](../ui-shell/README.md) presents shell slots, chrome and notices. File
and terminal adapters are indexed in [ui-files](../ui-files/README.md) and
[ui-terminal](../ui-terminal/README.md). Platform launch remains with
[the desktop binary](../../apps/octarium-desktop/README.md).

For shared appearance, follow [ui-theme](../ui-theme/README.md) and the
the [style contract](../../docs/spec/ui/ui-style-system.md). Page implementation follows
the [GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md); styling/review also
uses the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).

## Tests and scoped checks

- [Public registration](tests/public_registration.rs),
  its [ordinary-page sample](tests/public_registration/ordinary_page.rs),
  and [restore compatibility](tests/restore_compatibility.rs)
  exercise codecs, factory/placeholder handling and validation before adoption.
- [Host lifecycle](tests/host_lifecycle.rs) and
  [presentation lifecycle](tests/presentation_lifecycle.rs)
  cover exact requests, retained content and host replacement.
- [Material actions](tests/material_actions.rs),
  [hosted tab row](tests/hosted_tab_row.rs),
  [window host](tests/window_host.rs), and
  [snapshot tests](src/snapshot/tests.rs) cover the
  corresponding mounted and wire seams.
- [architecture.rs](tests/architecture.rs) guards
  declared dependency direction; [ui_architecture.rs](tests/ui_architecture.rs)
  scans UI source conventions, including the single-owner application shortcut
  registry (`octarium_component::shortcuts`). These are narrower than Cargo
  resolution/native evidence.

Use the [root README](../../README.md) for authoritative policy:

```sh
cargo check -p octarium-ui-framework --all-targets --locked --offline
cargo test -p octarium-ui-framework --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-ui-framework --doc --locked --offline
```

The guide's compiled example and virtual controls are bounded evidence; they do
not certify every production feature's adoption, real drag gestures or native
window behavior. Historical contract paths must be resolved through current
facades above rather than treated as current module locations.
