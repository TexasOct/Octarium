# octarium-ui-subagents

The Subagents feature: observed child inventory, bounded evidence, canonical child
conversation reading and their NSH views.

**Layer**: UI feature. Does not depend on `octarium-ui-sessions`; it emits inspection
intents and the request owner admits them.

## Entry points

| Module | Owns |
| --- | --- |
| `subagents/model.rs` | ordered/folded inventory rows, task cards, detail tabs, inspection mapping |
| `stream.rs` | child message projection, coherence and content-loss checks, evidence keys, ancestry replay and live tail |
| `reading/` | retained child reader over the shared `octarium_ui_message` presentation |
| `evidence.rs` | bounded producer evidence for one adopted inspection |
| `view_model.rs` | immutable records read by the pane and the intents it emits |
| `view/` | the NSH pane, details and child reading |
| `lib.rs` | module wiring and intent injection |

## Boundaries

- Partial coverage is reported as partial. Missing integration keeps native inventory
  readable; it is not an error and not a silent success.
- Independent captures use their own session/capture identity; no guessed plugin
  run/attempt links.
- Stock caps and omitted counters are preserved, never recomputed.
- The pane reads `view_model` records and sends `InspectionIntent`; it does not call the
  backend directly.

Observation contract: [Agent](../../docs/business/agents.md#子代理观察).

## Verify

```sh
cargo nextest run -p octarium-ui-subagents --lib
```
