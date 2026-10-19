# Shared Panel and Dock Core

## Goal

Deliver C1/P0–P1 of the [parent plan](../10-18-ui-host-framework/implement.md):
one project-owned hosting interface with real Session and Terminal adoption.
The final summary received explicit approval (“直接开始”); this child is active.

## Requirements

- Follow parent R1–R5/R7/R10 and its authoritative target tree.
- Reuse locked Kit Dock behavior and retain the original feature entities.
- Supply generic kind registration, scoped keys, presentation adaptation,
  exact-instance close protocol and live-tree restoration.
- Keep legacy leaf values; support a bounded future-kind sample through the
  actual canonical validator and a registered UI factory.
- Feature resource policy, extra persisted view state and runtime authority stay
  with their original owners. Under parent D4, migrate consumers directly and
  do not build legacy host API compatibility adapters for remaining features.
  Original unmigrated implementations may remain until their adoption stage.

## Acceptance Criteria

- [ ] C1-A (parent AC1/AC6): A public-contract sample kind registers without
  edits to framework dispatch or domain/backend business-kind enums; forbidden
  production dependencies are absent.
- [ ] C1-B (AC2/AC3): Real Session/Terminal entities survive activation/reorder;
  accepted/cancelled/pending and stale close preserve original resource policy.
- [ ] C1-C (AC4/AC7): Fixed legacy/new-kind fixtures, unknown leaves, duplicate
  keys and late restore obey preflight/failure atomicity and current placement.
- [ ] C1-D (AC10): Destination source/test mapping matches the parent tree and
  no new legacy engine or compatibility facade is introduced. Track original
  unmigrated callers explicitly; final retirement is required after C3.

## Scope

Own framework core, Session/Terminal host adapters and minimum real composition
needed for those consumers. Window-host implementation belongs to C2, remaining
feature adapters to C3 and full final acceptance/docs to C4. Existing baseline
failures are classified before edits, not silently treated as passing.
