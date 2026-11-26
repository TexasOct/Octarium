# octarium-ui-terminal

The Terminal feature: VT parsing and rendering, input protocol, scroll memory and the
NSH terminal view. The desktop supplies the concrete PTY adapter.

**Layer**: UI feature.

## Entry points

| Module | Owns |
| --- | --- |
| `runtime/` | the injected PTY adapter seam (`NoTerminalRuntime` for tests) |
| `pty.rs` | PTY session handle and byte cursor bookkeeping |
| `controller/` | terminal lifecycle and intents |
| `frame/` | rendered frame and damage tracking |
| `memory/` | scrollback memory and limits |
| `capture.rs` | capture and replay of terminal output |
| `input_protocol/` | keys, paste and mouse encoding |
| `focus/` | focus and selection state |
| `settlement.rs` | resize/settlement ordering |
| `palette.rs` | 256-color palette values |
| `perf.rs` | latency and throughput probes |
| `view/` | the NSH terminal surface and its component registration |

## Boundaries

- PTY streams are daemon-owned; cursors are byte offsets. A reader behind `first` must
  reset its parser explicitly.
- Cleanup must observe actual runtime completion, not request submission.
- This crate never spawns processes; it consumes the injected adapter.
- Terminal-agent observation is not modelled here; see `octarium-terminal-agents`.

Business view: [代码与终端](../../docs/business/code-and-terminal.md#终端).

## In-tree grid (both hosts)

The terminal renders with NSH's own `Terminal` component (nsh-base), fed from the
daemon's byte journal. The component owns keyboard bindings, IME composition,
selection and copy, cursor drawing, resize settling and the virtualized
scrollback; `view/emulator.rs` adapts `alacritty_terminal` to it, and the
controller keeps its own parse for status, title, links, images and OSC 52.

```sh
cargo run --locked --bin octarium                                  # in-tree grid
cargo run --locked --bin octarium --no-default-features --features gpui
OCTARIUM_TERMINAL_GRID=native cargo run --locked --bin octarium     # native AppKit grid
```

The in-tree grid is the default. Known limits of this path: no mouse reporting
to programs, and the image/OSC-link overlay is not drawn (the native grid's
`Frame` still carries both, and OSC 52 clipboard writes are applied).

## Try the Termini renderer (macOS 14+)

From the repository root:

```sh
bash ui/terminal/termini/build.sh
OCTARIUM_TERMINI_BRIDGE="$PWD/target/termini/libOctariumTermini.dylib" \
  cargo run --locked --bin octarium-ui
```

Open a terminal panel. This switches the live renderer to Termini while the
existing AppKit grid retains keyboard, IME, selection, scrollback and clipboard
custody. The PTY remains daemon-owned. Launch without `OCTARIUM_TERMINI_BRIDGE`
to use the existing renderer. The experiment does not change shipped builds.
The replay journal is capped at 4 MiB per terminal; if it overflows, the panel
falls back to the existing renderer rather than replaying incomplete VT data.

Adjust the Swift surface in `termini/OctariumBridge.swift` (rerun `build.sh` after
changes), or its AppKit mounting in `src/view/appkit/termini.rs`.

## Verify

```sh
cargo nextest run -p octarium-ui-terminal --lib
```
