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

## Verify

```sh
cargo nextest run -p octarium-ui-terminal --lib
```
