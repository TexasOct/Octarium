# octarium-terminal-agents

Native agent CLI configuration confined to one adapter crate. It prepares launches,
performs exact resume and reports observations for terminals running Claude Code,
Codex, OpenCode or Pi.

**Layer**: L2. Daemon-side; depends on `octarium-api` only.

## Entry points

| Module | Owns |
| --- | --- |
| `adapter/` | per-product executable, version line, resume syntax, event vocabulary |
| `adapter/codex/name.rs` | reading Codex's own session names from its native storage |
| `hooks.rs` | hook helper entry, invoked by the daemon executable |
| `shell.rs` | invocation-scoped observation for ordinary interactive shells |
| `restore.rs` | restore/resume plans and cancellable preparation |
| `inbox/` | observation inbox and drain |
| `codec.rs` | helper wire format |
| `names/` | native session naming lookup |

## Boundaries

- No native CLI schema escapes this crate; callers see `PreparedAgent`,
  `TerminalAgentResume` and `TerminalAgentObservation`.
- Never writes user startup or configuration files. Ordinary-shell observation does not
  parse output.
- Helper entrypoints run early in `octarium-daemon` main and never start a UI.
- Observation failure leaves the terminal usable; `supported()` reports the absence.
- Startup and probe budgets are explicit; a timeout is reported as unavailable.

## Verify

```sh
cargo nextest run -p octarium-terminal-agents --lib
node --test crates/terminal-agents/tests/node/observers.test.mjs
```
