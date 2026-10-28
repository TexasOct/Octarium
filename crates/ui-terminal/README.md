# ui-terminal — retained terminal views and lifecycle

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`minipi-ui-terminal` owns the generic terminal panel, input/paint behavior,
host registration and retained launch/cleanup lifecycle. The application injects
a factory/runtime; the concrete PTY adapter and process cleanup live in backend.

Read here for terminal key routing, retained panel identity across Dock/workspace
changes, pending launches, close settlement or cleanup deadlines.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): panel, host helpers,
  runtime traits, lifecycle and settlement.
- [Terminal/Dock contract](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys)
- [Package/dependency ownership](../../docs/spec/architecture/directory-structure.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [runtime.rs](src/runtime.rs) | Terminal size, injected spawn/runtime traits, write/resize and observable cleanup | [Terminal lifecycle](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| [runtime/absent](src/runtime/absent.rs) | Uninhabited runtime for a shell without an admitted factory | [Package dependency boundaries](../../docs/spec/architecture/directory-structure.md) |
| [panel.rs](src/panel.rs) | Retained generic view, original launch result, focus and runtime-facing UI updates | [Terminal ownership](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| [input](src/panel/input.rs), [paint](src/panel/paint.rs) | Terminal byte encoding and visible grid/glyph viewport | [UI boundaries](../../docs/spec/ui/ui-module-guidelines.md) |
| [settlement.rs](src/settlement.rs) | Physical launch result ownership independent of a dropped view or UI task | [Retained launch/close ownership](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| [lifecycle.rs](src/lifecycle.rs) | Application-owned registry, retiring panels, reconciliation and shared-deadline shutdown | [Retained PTY close](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| [host.rs](src/host.rs) | Logical terminal codec/registration over the existing entity and exact close request | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |

Application Copy/Paste commands consume the shared
`minipi_component::shortcuts` definitions under `TERMINAL_CONTEXT`. Their handlers
retain selection, clipboard, composition and bracketed-paste behavior here;
ordinary Ctrl+C/V and terminal escape/function-key byte encoding stay on the PTY
path. The crate depends on `minipi-component` for these action identities rather
than declaring another keymap.

A focused terminal takes its PTY keys before key bindings resolve, so
`Root`-scoped Tab/Shift+Tab focus navigation and other ancestor bindings cannot
steal them; declared `TERMINAL_CONTEXT` commands still belong to the keymap.
A shell that reports exit claims one ordinary dock close request, so its tab
retires through the same owner path as the title close control once physical
cleanup completes. Only the selected workspace's exited terminals claim closes.

A shutdown request is distinct from observed physical cleanup. Registry entries
are scoped by workspace and terminal identity, while start settlement preserves
the original runtime or error even when foreground delivery cannot adopt it.

## Follow a change

For the concrete PTY, shell environment, signals and reaping, follow
[backend](../backend/README.md). [ui-app](../ui-app/README.md) binds runtime
capabilities and coordinates final close, including
[terminal cleanup](../ui-app/src/app/native.rs).
[ui-shell](../ui-shell/README.md) presents shell slots and chrome;
[ui-workspace](../ui-workspace/README.md) supplies placement.

[ui-framework](../ui-framework/README.md) supplies generic registration and host requests.
[ui-theme](../ui-theme/README.md) supplies terminal font resolution and semantic tokens;
use the [shared style contract](../../docs/spec/ui/ui-style-system.md) and
[GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md) for UI implementation.
Snapshot restore in a fresh process starts fresh shells; in-process retained PTY
identity does not imply persisted scrollback/process restoration.

## Tests and scoped checks

- [Panel tests](src/panel/tests.rs) cover withheld
  physical starts, dead entities, dropped foreground tasks and remount identity.
- [Lifecycle tests](src/lifecycle/tests.rs) cover
  registry reuse, retiring close, detached/workspace reconciliation, launch
  admission, pending starts and aggregated cleanup under one shared deadline.
- [Runtime tests](src/runtime/tests.rs) distinguish
  shutdown requests from cleanup completion.
- [Input tests](src/panel/input/tests.rs) keep terminal
  control-key bytes separate from application actions.
- [Host tests](src/host/tests.rs) preserve the original
  entity, wire identity and exact close request.
- [Local test support](src/test_support.rs) supplies
  controlled runtimes; backend/application tests own concrete PTY integration.

Use the [root README](../../README.md) as command authority:

```sh
cargo check -p minipi-ui-terminal --all-targets --locked --offline -j1
cargo test -p minipi-ui-terminal --lib --locked --offline -j1 -- --test-threads=1
```

These active seams have separate UI, physical-launch and real-PTY evidence
requirements. Virtual test runtimes alone do not establish actual login-shell,
process-group, native keyboard or desktop lifecycle acceptance. Preserve each
contract receipt's scope rather than inferring a whole-task pass from local tests.

## Launch instrumentation

`TerminalFactory::logging_context` optionally supplies the composing logger and
scoped terminal context. `StartSettlement` retains it independently of any view,
attempts its original terminal record once, and selects expected cancellation
before generic error. Concrete PTY physical spawn/exit/I/O/cleanup facts remain
Backend-owned, not inferred from UI adoption or an 8ms poll of stored errors.

Concrete Desktop factories may override `spawn_classified` to carry finite safe
stage/reason before String conversion; default adapters remain unknown. Settlement
logs that metadata once independently of view adoption/cancellation. Diagnostic
`is_running` is distinct from closing and cleanup completion.
