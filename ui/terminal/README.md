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
