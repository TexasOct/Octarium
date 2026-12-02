# octarium-ui-surface

In-process page contributions from feature crates to the NSH shell.

**Layer**: UI shared, below the feature crates.

## Entry points

| Module | Owns |
| --- | --- |
| `registry/` | page contribution registry and lookup |
| `dock/` | dock model shared by the shell and features |
| `drawer/` | drawer pages and segments |
| `menu/` | menu contributions |
| `notifications.rs` | shared notification surface |
| `window/` | window chrome, tab presentation (`TabKind`) and close contracts |
| `naming.rs` | display naming helpers |
| `dialog.rs` | in-window dialog chrome, fields, and actions; callers own focus and dismissal |

## Boundaries

- A feature registers a page; it never reaches into the shell's window tree.
- No business state lives here. Panel payload values come from `octarium-domain`.
- Resources are referenced by key. An unavailable resource keeps its panel and reports a
  reason instead of being removed.

## Verify

```sh
cargo nextest run -p octarium-ui-surface --lib
```
