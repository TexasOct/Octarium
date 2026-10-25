# minipi-ui-app

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns the retained `AppView` and application policy across Shell, Settings,
workspace navigation, Sessions, Files, Subagents and Terminals. Read this package
when a feature interaction crosses owners, startup resources arrive asynchronously,
a workspace becomes selected/resident, or a window/tab close must retain exact
requests through decisions and cleanup.

## Entrypoints and boundaries

- [Cargo manifest](Cargo.toml): typed API/domain plus UI dependencies; concrete Backend is composed by Desktop.
- [Library facade](src/lib.rs): `AppView`, `RootStartupResources`, public port/client modules, locale and shell-label helpers.
- [AppView](src/app.rs): retained window root and startup adoption.
- [launch.rs](src/launch.rs): `open_app` delegates normal Root/window hosting to the framework.
- [ports.rs](src/ports.rs) and [client.rs](src/client.rs): resource/writer/selected-binding contracts implemented by native composition.

The crate coordinates existing feature owners through typed interfaces. Concrete
filesystem, metadata generation and Backend owner adaptation belong in
[minipi-desktop](../../apps/minipi-desktop/README.md), not in a new application service facade.

## Module groups

| Responsibility | Current source | Contract routing |
| --- | --- | --- |
| Retained root, startup adoption, locale/settings propagation | [app.rs](src/app.rs), [startup.rs](src/startup.rs) | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md), [dependency composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Window launch with platform options and the original close sink | [launch.rs](src/launch.rs) | [Directory/launch contract](../../docs/spec/architecture/directory-structure.md), [window chrome](../../docs/spec/ui/gpui-window-chrome.md) |
| Typed resource ports, readable startup values, captures and client writer events | [ports.rs](src/ports.rs), [client.rs](src/client.rs) | [Activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md), [dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Acquisition tokens and resident feature bookkeeping | [lifecycle.rs](src/lifecycle.rs) | [Workspace lifecycle and historical selection policy](../../docs/spec/workspace/workspace-switch-contract.md) |
| Navigator hydration, foreground selection, retained residents and drawer/focus restoration | [app/navigation.rs](src/app/navigation.rs) | [Workspace switching](../../docs/spec/workspace/workspace-switch-contract.md), [UI callbacks](../../docs/spec/ui/ui-module-guidelines.md) |
| Confirmed project/workspace removal and original bundle settlement | [app/removal.rs](src/app/removal.rs) | [Activated registration/removal](../../docs/spec/workspace/client-preference-persistence-contract.md), [close sequencing](../../docs/spec/workspace/workspace-switch-contract.md) |
| Native-window close, final capture, decisions and paired writer retirement | [app/native.rs](src/app/native.rs), [persistence.rs](src/persistence.rs) | [Persistence close deadline](../../docs/spec/workspace/client-preference-persistence-contract.md), [dock/native close](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Selected feature registration and original session close requests | [hosting.rs](src/hosting.rs), [hosting/close.rs](src/hosting/close.rs) | [Session stream controls](../../docs/spec/sessions/session-stream-controls-contract.md), [retained runtime identity](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| Owning-window file links, preview events, editor reuse and file close routing | [hosting/files.rs](src/hosting/files.rs) | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md), [workspace/dock close](../../docs/spec/workspace/workspace-switch-contract.md) |
| Selected-owner Subagents browser, child panel placement and restoration | [hosting/subagents.rs](src/hosting/subagents.rs) | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md), [dock restoration](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Terminal launch/restore and exact start/close settlement | [app/terminals.rs](src/app/terminals.rs) | [Retained PTYs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| One syntax resource service for Settings and retained Files | [app/syntax.rs](src/app/syntax.rs) | [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| Coalesced worker-to-foreground frame wake channel | [background.rs](src/background.rs) | [Async/testing conventions](../../docs/spec/engineering/quality-guidelines.md) |

`hosting/close.rs` and `hosting/files.rs` are mounted below `app.rs` by `#[path]`;
`hosting/subagents.rs` is a child of `hosting.rs`. Follow declarations rather than
assuming directory nesting is the Rust module boundary.

## Tests and checks

| Concern | Test entrypoints |
| --- | --- |
| Real root launch, stale startup, retained locale/settings and original resource retirement | [launch/tests.rs](src/launch/tests.rs), [startup/tests.rs](src/startup/tests.rs), [app/tests.rs](src/app/tests.rs), [startup_controls.rs](src/app/tests/startup_controls.rs) |
| Material create/close controls, exact session/terminal registrations and Subagents restoration | [selected_controls.rs](src/app/tests/selected_controls.rs) |
| Retained navigation, menus, rename/removal, stale selection and drawer round trips | [navigation_controls.rs](src/app/tests/selected_controls/navigation_controls.rs) |
| Owning-window file links, previews, syntax binding and clear/new-session interactions | [file_controls.rs](src/app/tests/selected_controls/file_controls.rs) |
| Subagents source labels and stale same-key owner callbacks | [hosting/subagents/tests.rs](src/hosting/subagents/tests.rs) |
| Shared writer deadline, physical thread retirement and wake coalescing | [persistence/tests.rs](src/persistence/tests.rs), [background/tests.rs](src/background/tests.rs) |

The [root README](../../README.md) is command authority. Scoped examples:

```sh
cargo check -p minipi-ui-app --all-targets --locked --offline -j1
cargo test -p minipi-ui-app --all-targets --locked --offline -j1 -- --test-threads=1
```

Concrete writer/store/PTY adaptation also needs the relevant
[Desktop tests](../../apps/minipi-desktop/README.md). For dependency/facade changes consult the
[architecture tests](../ui-framework/tests/ui_architecture.rs).
Virtual controls establish their exercised GPUI paths; native compositor,
system input and installed-provider behavior need separate evidence.

## Related routes and status

[Shell](../ui-shell/README.md) presents supplied slots/actions. [Workspace](../ui-workspace/README.md)
owns neutral navigation and dock presentation. Feature semantics continue in
[Sessions](../ui-sessions/README.md), [Subagents](../ui-subagents/README.md),
[Files](../ui-files/README.md), [Settings](../ui-settings/README.md) and
[Terminal](../ui-terminal/README.md); generic hosting is [Framework](../ui-framework/README.md).

[Current status](../../docs/plans/current-status.md) records accepted local B1–B5 work.
Older contracts retain legacy module names, intermediate typed-integration gates
and bounded verification. Use the live sources above for ownership and those
documents for their stated behavior/evidence scope; this index neither reopens
accepted local work nor accepts planned remote or unverified native work.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
for layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
