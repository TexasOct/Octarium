# octarium-ui-workspace

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns retained workspace navigation and resource-neutral dock presentation. Read
this package for navigator row hydration/intents, live panel insertion and
restoration, Material tab rendering, unavailable saved leaves or exact mounted
close-target identity. Application selection and resource lifecycle policy live
in [ui-app](../ui-app/README.md).

## Entrypoints and boundaries

- [Cargo manifest](Cargo.toml): UI framework/theme/components, domain, i18n and Kit; Backend is a test-only dependency.
- [Library facade](src/lib.rs): public `dock`, `navigation`, `registration` and `snapshot` modules.
- [dock.rs](src/dock.rs): `WorkspaceDockHandle` around an exact retained Kit area and local registry.
- [navigation.rs](src/navigation.rs): ordered rows, retained project disclosure and search/selection intents; [row presentation](src/navigation/rows.rs) composes keyboard-accessible quiet actions.

The local dock/registry layer operates on supplied views and neutral tab keys.
The [framework facade](../ui-framework/src/lib.rs) also exposes the
generic panel registry, `DockHost`, window hosting and lossless snapshot adapters.
Check the actual caller imports before changing either boundary.

## Module groups

| Responsibility | Current source | Contract routing |
| --- | --- | --- |
| Retained area mounting, insert/select/capture/restore and accepted removals | [dock.rs](src/dock.rs) | [Dock snapshot boundary](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [session tab controls](../../docs/spec/sessions/session-stream-controls-contract.md) |
| Material dock renderer, tab groups, create actions, menus and close target lookup | [dock/material.rs](src/dock/material.rs) | [UI module guidelines](../../docs/spec/ui/ui-module-guidelines.md), [shared foundations](../../docs/spec/ui/ui-component-foundations-contract.md) |
| Neutral tab wrappers, localized labels, placeholder configuration and exact close identity | [dock/presentation.rs](src/dock/presentation.rs) | [Dock restoration](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [session close presentation](../../docs/spec/sessions/session-stream-controls-contract.md) |
| Local retained registry, late saved-leaf replacement and live-layout rebuild | [registration.rs](src/registration.rs) | [Dock snapshot/unknown payload handling](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Compatibility name for framework-owned unavailable panel | [registration/placeholder.rs](src/registration/placeholder.rs) | [Dock placeholders](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Ordered row hydration, locale labels, busy/rename state and navigation intent emission | [navigation.rs](src/navigation.rs) | [UI callbacks](../../docs/spec/ui/ui-module-guidelines.md), [workspace selection](../../docs/spec/workspace/workspace-switch-contract.md), [typed i18n](../../docs/spec/ui/i18n-key-contract.md) |
| Compatibility exports of framework-owned GPUI snapshot conversion | [snapshot.rs](src/snapshot.rs) | [Snapshot wire boundary](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [current framework adapter](../ui-framework/src/snapshot.rs) |

`snapshot.rs` re-exports the conversion functions; it does not duplicate the
adapter implementation. Persisted data validation remains with domain/Backend.
The navigator emits requests rather than acquiring workspaces or writing stores.
Its inset search trigger emits `OpenSearch`; the application owns the search
palette and resource-aware destination. `navigation::init` is a compatibility
forwarder to the shared `octarium_component::shortcuts` registry; search keys and
platform hints are defined there, not in the navigator.
Project headings have no selected fill/count. Workspace rows share the search
edges, use smaller navigation typography/branch glyphs and retain accent
selection. Secondary menus reveal on row hover, their keyboard focus or while
open; adding a project reveals on heading hover or keyboard focus, and the
workspace add action only opens the host's guided page. Rows sit flush (no
inter-row or inter-group margins), so each item's own padding separates it from
its neighbours. Disclosure survives hydration.

## Tests and checks

| Concern | Test entrypoints |
| --- | --- |
| Retained capture/rebuild, invalid restore and insertion identity | [dock/tests/capture_restore.rs](src/dock/tests/capture_restore.rs), [dock/tests/insertion.rs](src/dock/tests/insertion.rs) |
| Mounted close scope, unavailable leaves and same-key wrapper replacement | [dock/tests/close_acceptance.rs](src/dock/tests/close_acceptance.rs), [dock/tests/unavailable_leaves.rs](src/dock/tests/unavailable_leaves.rs) |
| Material creation target, moved slots and terminal restore flags | [dock/tests/material_area.rs](src/dock/tests/material_area.rs), [dock/tests/slot_query.rs](src/dock/tests/slot_query.rs), [dock/tests/terminal_slots.rs](src/dock/tests/terminal_slots.rs) |
| Late registration after reorder and repeated live restore | [registration/tests/live_registration.rs](src/registration/tests/live_registration.rs), [registration/tests/live_restore.rs](src/registration/tests/live_restore.rs) |
| Retained navigator rows, menu IDs, disclosure, keyboard access and localized geometry | [navigation/tests/hydration.rs](src/navigation/tests/hydration.rs), [navigation/tests/labels.rs](src/navigation/tests/labels.rs), [navigation/tests/interaction.rs](src/navigation/tests/interaction.rs) |

The [root README](../../README.md) is command authority. Scoped examples:

```sh
cargo check -p octarium-ui-workspace --all-targets --locked --offline
cargo test -p octarium-ui-workspace --all-targets --locked --offline -- --test-threads=1
```

For actual lifecycle effects use the [application control tests](../ui-app/src/app/tests/selected_controls.rs)
and [Desktop capture tests](../../apps/octarium-desktop/tests/capture.rs). Generic
snapshot wire behavior and architecture checks continue in
[Framework](../ui-framework/README.md). Virtual mounted identity/geometry tests
do not prove native dragging, compositor output or process cleanup.

## Related routes and status

[ui-app](../ui-app/README.md) supplies resource owners, responds to intents and resolves
close decisions. [ui-shell](../ui-shell/README.md) mounts navigator/drawer/center slots.
[Domain](../domain/README.md) owns neutral panel payloads and workspace keys;
[Backend](../backend/README.md) owns canonical workspace data and persistence.

Some snapshot/switch contracts retain older `WorkspaceDock` and `ui::workspace`
signatures. Use the current facades above for navigation. The
[current status](../../docs/plans/current-status.md) records accepted local B1–B5 work;
historical stop-before-mount and bounded host checks are not blanket acceptance
of later selection, native or remote changes. Read the current selection owner
and its tests before applying an older switching sequence.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
for layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
