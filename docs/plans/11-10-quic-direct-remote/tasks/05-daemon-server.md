# 05 — Remote daemon server

Status: wave A; depends on 01 and 02.

## Goal

Provide the headless QUIC host that serves business operations over the existing
protocol/wire contract. It owns the store lock, workspace authority and client
leases; it does not own supervision or long-lived PTY/agent custody.

## Owns

Exclusive: `apps/octarium-server/`, this task.

Read-only: `crates/protocol`, `crates/wire`, `crates/quic`, `crates/host`,
`crates/store`, `apps/octarium-daemon` (reuse backend composition; do not edit until
07 defines the task-host seam). If `crates/host` needs a new public seam, request it
from the integration owner.

## Frozen boundary

[../contracts.md](../contracts.md) §2, §6, §7, §8. Inputs: 01/02 types and the
existing `host`/`service`/`store` backend. Outputs: `Dispatcher`,
`OperationRegistry`, `RequestHandler`, `SubscriptionHandler`, `BulkHandler`,
`Server`/`Shutdown` and the `OperationRequest -> OperationResult` seam. Agent-owned:
handler internals, queue/scheduling, subscription fan-out, tests. Time/sequencing:
§9. Change: §8.

## Retained from the old TCP host

Server composition, dispatcher, connection/control/request/subscription separation,
bounded queues, workspace/file authority, staged uploads with revision/conflict
rules, readiness/capability output and drain/unknown-outcome shutdown. TCP/TLS and
the tunnel are deleted.

## Deliverables

1. `octarium-server` skeleton: `init`, config, host identity, `run`, readiness/status;
   business ALPN and client allowlist.
2. Admission: accept QUIC, extract fingerprint, allow only enrollment without a
   certificate, verify role/allowlist, run `Hello`/`Ready`, close revoked clients
   before dispatch.
3. Control handler: keepalive, cancel, outcome lookup and renewal; admitted ahead of
   data streams.
4. Request handler: one request per stream, schema/capability gate, in-flight permit,
   dispatch, result/chunks, terminal finish and unknown/cancel semantics.
5. Subscription handler: snapshot + cursor, bounded queue, `Resync`, unsubscribe/
   reset; slow subscribers never block execution or other subscribers.
6. Bulk/file path: chunked request streams, bounded assembly, revision/conflict rules,
   no cross-stream ordering assumption.
7. Admin commands: `client list/revoke`, `identity rotate`, `client renew`; no
   management/update operation in this dispatcher.
8. Shutdown: stop admission, `GOING_AWAY`, drain or retain unknown outcomes, flush.

## Acceptance

- A real QUIC server completes bootstrap, one request and one subscription.
- A capability-gated absent operation is `Unsupported` before backend execution.
- A slow subscriber and a bulk transfer do not block control or unrelated requests.
- Invalid/expired/revoked business certificates are refused before side effects.
- Server restart changes the epoch and never rewrites unknown as success.
- `cargo ck -p octarium-server` and scoped nextest pass.
- No management endpoint, task host or supervisor lifecycle here.

## Do not

- Do not implement paired admin (04) or task host/handoff (07).
- Do not add a second store owner or a second business protocol.
- Do not edit client link code (06).

## Handoff

Freeze the server dispatch/operation seam for 06 and 08.
