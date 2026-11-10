# 06 — Client business link and recovery

Status: wave A; depends on 01 and 02. Server integration needs 05; recovery
acceptance needs 05 and 08.

## Goal

Give the client one transport-neutral business link with Unix and QUIC
implementations, reconnect/resubscribe/outcome recovery, epoch handling and bounded
per-call queues. The UI must not see streams, sockets or QUIC ids.

## Owns

Exclusive: `apps/octarium-client/src/ipc/link.rs` (new),
`apps/octarium-client/src/ipc/quic.rs` (new),
`apps/octarium-client/src/ipc/connection.rs`, this task.

Read-only: `crates/protocol`, `crates/wire`, `crates/quic`, other
`apps/octarium-client` remote/backend files.

## Frozen boundary

[../contracts.md](../contracts.md) §2, §6, §7, §8. Inputs: 01/02 types and the
`BackendLink` semantics. Outputs: `BackendLink`, `UnixLink`, `QuicLink`, `LinkError`,
`CallDeadline`, `SubscriptionHandle`, reconnect/epoch behavior. Agent-owned: reconnect
algorithm, task scheduling, queue implementation, tests. Time/sequencing: §9.
Change: §8.

## Retained from the old QUIC recovery task

Stream mapping with no cross-stream order, request IDs/outcomes independent of
native stream IDs, epoch/sequence cursors and snapshot barriers, reconnect through
cursors/outcomes, slow-subscriber resync, reset/truncated = `Unknown`, and explicit
resync on shutdown/epoch change. TCP fallback and tunnel assumptions are deleted.

## Deliverables

1. `BackendLink`: call, subscribe, release/retire workspace, capabilities and
   invalidation; no frames/streams/sockets/QUIC ids in the interface.
2. `UnixLink`: adapt the existing `RemoteClient` without rewriting local behavior.
3. `QuicLink`: Tokio runtime on a dedicated thread, one task per call/subscription,
   bounded result queues, control-owned cancel/outcome/renew.
4. Reconnect supervisor: mark reconnecting, reconnect with pinned identity (trust
   failure terminal), re-handshake, compare epoch, refresh capabilities, resubscribe
   from cursor, resolve in-flight via `request.outcome`, report `Unknown` when
   retention/epoch no longer answers.
5. Epoch change: old service ids, grants, leases and subscriptions are invalid; the
   link never auto-adopts old leases.
6. Tests: request/subscription over QUIC and Unix, disconnect/reconnect/resubscribe,
   epoch change/stale-scope rejection, unknown not retried, control responsive while a
   request/subscription is open, bounded queue overflow produces resync/overload.

## Acceptance

- The same business scenario runs through Unix and QUIC links.
- A dropped connection recovers snapshots/events/outcomes or reports resync/unknown.
- A side-effecting command is never replayed automatically.
- A stale epoch cannot authorize a new operation.
- `cargo ck -p octarium-client` and scoped nextest pass.
- No UI feature code knows whether the link is Unix or QUIC.

## Do not

- Do not add lifecycle/process management.
- Do not implement the server dispatcher (05) or change business DTO semantics (01).
- Do not edit `ipc/admin.rs` (04) or `ipc/enroll.rs`/`setup.rs` (03).

## Handoff

Freeze `BackendLink` and the reconnect/epoch behavior for 07 and 08.
