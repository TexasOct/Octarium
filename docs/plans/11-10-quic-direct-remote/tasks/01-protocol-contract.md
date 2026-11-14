# 01 — Protocol and wire contract

Status: foundation; freeze this contract before consumers rely on it.

## Goal

Keep one versioned envelope for Unix and QUIC: one schema window, one
operation/outcome model and one set of bounded limits. This task adds no business
operation.

## Owns

Exclusive: `crates/protocol/`, `crates/wire/`, `wire-schema.md`,
`reference/protocol-decisions.md`, this task.

Read-only consumers: `crates/transport/`, `crates/quic/`, `apps/octarium-daemon/`,
`apps/octarium-server/`, `apps/octarium-client/`.

## Frozen boundary

[../contracts.md](../contracts.md) §2, §7, §8. Inputs: existing protocol/wire/
transport and accepted decisions. Outputs: frame/handshake/schema/limit types,
`OperationRequest`, `OperationResult`, `Outcome`, `RequestId`, `OperationName`,
`WireCapabilities` and the operation registry. Agent-owned: codec internals, module
layout, tests, registry storage. Time/sequencing: §9. Change: §8.

## Current baseline

`crates/protocol` owns v4 framing/handshake/limits/outcomes; `crates/wire` owns
schema `10..=10` and capabilities. The Unix TTY binary kinds 14–21 and
transient attach grants are implemented; remote output integration is not. See [contracts.md](../contracts.md) §10.

## Deliverables

1. Freeze the frame envelope: header, kinds, control placement and `Hello`/`Ready`
   range fields.
2. Freeze operation identity: `RequestId`, name, epoch/sequence, retained outcomes,
   duplicate and unknown rules.
3. Freeze event/cursor rules: `(epoch, sequence)`, snapshot/replay barrier,
   lag/`Resync` and file revisions.
4. Freeze limits and field-wise negotiation.
5. Freeze the schema window and structured refusal.
6. Add the operation registry and the one-entry-per-operation test.
7. Document the management boundary: separate protocol, not the business registry.
8. Add regression tests for window bounds, malformed frames, outcomes, cursors and
   limits.

## Acceptance

- Existing Unix daemon/client tests pass.
- Schema 7/9 is refused with a structured range; an in-window request dispatches.
- A duplicate pending request attaches without re-execution; unknown stays unknown.
- A snapshot/replay test proves no event is skipped.
- `cargo ck -p octarium-protocol -p octarium-wire` and scoped nextest pass.
- No QUIC/SSH/supervisor/server dependency is added.

## Do not

- Do not add transport fields to business DTOs or a management operation to the
  business registry.
- Do not add legacy/default schema fields.
- Do not edit `crates/quic`, `crates/transport` or application code.

## Handoff

Report the frozen shapes and consumer-facing changes to the integration owner.
