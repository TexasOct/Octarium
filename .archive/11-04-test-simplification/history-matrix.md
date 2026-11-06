# History contract ownership matrix (preliminary)

[Test simplification plan](README.md) · [Baseline](baseline.md)

Scope: tests whose names contain `history` or `projection`, grouped by layer.
Counts are static keyword matches, not unique behaviors. Use this page to assign
one semantic owner per invariant before removing or rewriting assertions.

## Layers

| Layer | Owner | Representative files | Keyword hits | Owns |
| --- | --- | --- | ---: | --- |
| Wire decode and saved history | `pi` | `src/history/**`, `tests/domain_projection/*`, `src/protocol/coverage` | ~25 | JSONL/RPC wire shape, saved entry decoding, replay, compaction stream, adapter-to-domain projection |
| Pure projection | `domain` | `session/projection/tests/*` | ~7 | Normalization, order, usage, tool facts, hooks, history update reconciliation |
| Custody and lifecycle | `backend` | `src/backend/tests.rs`, `tests/projection_history/*`, `sessions/resource/tests/*`, `child_history` | ~47 | Retained runtime custody, prompt ownership, projection history replacement, child history, idle/retirement |
| Presentation | `ui-message` | `presentation/tests/{order,thinking,live}`, tool timers | ~6 | Row pairing, ordering, thinking/tool presentation, history handoff |
| Transcript and stream UI | `ui-sessions` | `panel/tests/stream_projection.rs`, `panel/tests/transcript/*`, `controller/tests/{opening,projection}` | ~25 | Visible projection, transcript rows, cold/hot history paint, scroll identity |
| Child history UI | `ui-subagents` | `subagents/control/tests`, `stream/canonical/tests` | ~12 | Child history fallback, canonical stream projection, inspection |
| Native adapters | `codex`, `acp` | `protocol/tests/{hooks,usage}`, `backend_registration/history` | ~22 | Native notification/history mapping, resume, adapter registration |
| Restore partition | `octarium-desktop` | `tests/capture*`, `loader/capture/tests` | ~3 | Saved/pathless capture, workspace restore seeding |
| API snapshot | `api` | `tests/service_semantics.rs` | ~1 | Authoritative projection snapshot without client drafts |
| Incidental | `ui-text`, `ui-terminal` | markdown scroll, terminal mouse | ~2 | Layout/history scroll behavior; not a history owner |

## Ownership rules

1. **Wire shape and saved decoding** are `pi` responsibilities. Downstream
   layers consume typed events; they should not re-assert JSON field names.
2. **Normalized projection invariants** (order, identity, usage rollback,
   replacement reconciliation) are `domain` responsibilities. Test them once
   with pure values.
3. **Custody and lifetime** (which generation is retained, when a producer is
   retired, what a stale completion may do) are `backend` responsibilities.
4. **Presentation** (row pairing, thinking disclosure, tool headers) belongs to
   `ui-message`; **visible transcript/layout** belongs to `ui-sessions`.
5. **Native history mapping** belongs to `codex`/`acp`; backend only consumes
   the neutral result.
6. **Saved/pathless capture and restore partition** belong to desktop.
7. A cross-layer test is justified only when it proves the seam between two
   owners (for example, a real Pi fixture projected into a backend session).

## Review checklist for each candidate

Before deleting or table-driving a test:

- [ ] Name the invariant and its single owner from the table above.
- [ ] Identify the test that still proves the invariant at that owner.
- [ ] Confirm the candidate only re-asserts an upstream result after a local
      transformation, or differs only by input permutations.
- [ ] Preserve the failure mode: the remaining test must fail if the invariant
      regresses.
- [ ] Keep native/installed tests gated by `#[ignore]` as they are.
- [ ] Run the owning crate's nextest target before and after.

## First table-driven candidates

These families share a scenario shape and are good consolidation targets. The
goal is fewer test functions and less boilerplate with every case preserved.

| Family | Count | Layer | Suggested shape |
| --- | ---: | --- | --- |
| `first_prompt_*` | 23 | backend | case struct: initial state, action, expected delivery/ownership |
| `queue_control_*` | 21 | backend | case struct: operation, generation, expected receipt/refusal |
| `entry_appended_*` | 15 | pi / backend / ui-sessions | case struct: event sequence, expected cursor/rows |
| `host_retirement_*` | 10 | backend | case struct: held producer, wake, expected fence |
| `tool_timing_*` | 10 | domain / ui-message | already partly table-driven; extend existing loops |
| `tool_outputs_*` | 10 | ui-message | case struct: source state, expected visible output |

Do not start by deleting a family. Convert one family to a table, run the same
cases under nextest, and compare names/outcomes before proceeding.

## Known blockers

`cargo nextest list --workspace` is blocked by pre-existing `ui-files` test
compile errors (`git/changes.rs` missing `tests`, `GitPane::list` removed). This
does not affect the history matrix, but it prevents a whole-workspace dynamic
baseline. Fixing the Git surface is outside this plan.
