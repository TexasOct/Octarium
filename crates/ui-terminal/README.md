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
| [input](src/panel/input.rs), [mouse](src/panel/mouse.rs), [paint](src/panel/paint.rs) | Terminal key/pointer byte encoding and visible grid/glyph viewport | [UI boundaries](../../docs/spec/ui/ui-module-guidelines.md) |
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
Pointer routing follows the terminal's requested mouse modes, not the agent
product. With tracking enabled, wheel, press, drag and release use native mouse
reports at the pointer's viewport-relative cell; SGR, UTF-8 and legacy encodings
are supported. Tracking takes priority over alternate-screen arrow-key emulation,
so scrolling the transcript does not navigate the focused composer. Without
tracking, ordinary scrollback and the alternate-scroll fallback remain available;
the latter respects application cursor mode. Fractional trackpad deltas accumulate
rather than becoming a whole keypress on every event. Hold **Shift** to select or
scroll locally instead of reporting mouse input. Padding and status chrome are
outside the terminal hit area. Native reports neither clear local selection nor
jump the emulator's scrollback to the bottom. Native drag release is delivered
even when the pointer has left the panel.

Wheel reports from one nonempty event share a transport submission without
removing or reordering reports. Fractional no-ops and native input do not redraw
an unchanged viewport; parsed PTY output owns the subsequent refresh. Local
scrollback only invalidates when its display offset changes. Painting copies the
visible grid under the terminal mutex, then resolves styles and glyphs outside
it. A per-panel cache retains at most 2,048 shaped layouts, keyed by text, font,
size and color, with a 1 KiB per-entry text limit. Isolated cells paint their
already-shaped glyphs directly, preserving grid positions, fallback, combining
marks and emoji. Each glyph retains its own ordering barrier and inherited clip;
sharing one order across overlapping sprites would let texture sorting change
the result. IME composition retains the full text-line path.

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
- [Pointer tests](src/panel/tests/mouse.rs) drive real GPUI events through the
  panel and Alacritty modes, covering native wheel/drag/release, Shift bypass,
  trackpad accumulation, hit boundaries and ordinary scrollback;
  [encoding tests](src/panel/mouse/tests.rs) cover wire formats and limits.
  [Backend PTY tests](../backend/src/terminal/tests.rs) separately verify that
  these reports reach an actual child process unchanged.
- [Paint tests](src/panel/tests/paint.rs) exercise dense viewport redraws and
  shaping reuse; [cache tests](src/panel/paint/tests.rs) cover style keys,
  eviction and retained-text bounds. Timing output is diagnostic, not a flaky
  machine-speed assertion or a native frame-rate claim.
- [Native cell paint](tests/native_cell_paint.rs) compares direct glyph rendering
  with `ShapedLine::paint` pixel-for-pixel in the same real offscreen window,
  covering fallback, emoji, combining marks and edge clipping. This target needs
  the platform headless renderer; it does not silently use a virtual window.
- [Host tests](src/host/tests.rs) preserve the original
  entity, wire identity and exact close request.
- [Local test support](src/test_support.rs) supplies
  controlled runtimes; backend/application tests own concrete PTY integration.

Use the [root README](../../README.md) as command authority:

```sh
cargo check -p minipi-ui-terminal --all-targets --locked --offline
cargo test -p minipi-ui-terminal --lib --locked --offline -- --test-threads=1
cargo test -p minipi-ui-terminal --test native_cell_paint --locked --offline
```

These active seams have separate UI, physical-launch and real-PTY evidence
requirements. Virtual test runtimes alone do not establish actual login-shell,
process-group, native keyboard or desktop lifecycle acceptance. Preserve each
contract receipt's scope rather than inferring a whole-task pass from local tests.

## Scroll latency diagnostics

The opt-in [full-panel example](examples/scroll_latency.rs) measures actual
viewport-sized scene construction with native text shaping and offscreen
raster/readback separately. Run `cargo run -p minipi-ui-terminal --example
scroll_latency`; it requires the platform headless renderer. It is not a visible
window presentation benchmark. The default debug profile is not representative
of packaged release performance.

The [Codex/OpenCode latency investigation](../../docs/plans/11-02-terminal-agent-adaptation/scroll-latency.md)
records the dense-grid scaling control, temporary spatial-ordering experiment,
real PTY round-trip control and subsequent fixes. Unix PTY I/O is now readiness-
and wake-driven, and missing synchronized-update endings flush at their native
deadline. The safe per-glyph ordering path improves scene construction, but
large debug viewports still have substantial drawing cost. The unsafe shared-
layer experiment remains reverted; PTY round-trip gains are not a claim about
visible-window frame rate or complete elimination of scroll latency.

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
