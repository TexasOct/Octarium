# 02 — QUIC transport primitive

Status: wave A; depends on 01.

## Goal

Provide the pinned QUIC/TLS endpoint and stream adapter for the business and
management endpoints. This task owns transport mechanics, not dispatch or
lifecycle.

## Owns

Exclusive: `crates/quic/`, this task.

Read-only: `crates/protocol`, `crates/wire`, `crates/transport`, `crates/bootstrap`.

## Frozen boundary

[../contracts.md](../contracts.md) §2, §6, §7, §8. Inputs: 01 types, the
`Transport` trait and the existing slice. Outputs: `QuicServer`, `QuicClient`,
`QuicConnection`, `QuicStream`, `QuicClientSession`, `QuicServerSession`, identity
types, config builders and business/admin ALPN builders. Agent-owned: endpoint
internals, runtime/threading, TLS details, tests. Time/sequencing: §9. Change: §8.

## Current baseline

The existing slice has loopback endpoint, P-256 identity, SPKI pin, optional mTLS,
CSR, TLS exporter, `QuicStream` and control/request/subscription routing. Build on
it; do not fork a second stack.

## Deliverables

1. Business ALPN `octarium` (implemented in the protocol4 transport slice; the
   old `octarium/3` placeholder is retired) and management
   ALPN `octarium-admin/1` on a separate port.
2. Identity hooks: SPKI verification, optional/required mTLS, role extraction and
   TLS exporter.
3. `QuicStream`: framed `Transport`, bounded buffering and reset/close mapping.
4. `QuicClientSession`/`QuicServerSession`: unique control stream, independent
   request/subscription streams and no server-initiated streams.
5. Config: QUIC v1 only; no 0-RTT, datagrams or migration; fixed idle, keepalive and
   stream budgets.
6. Tests: loopback, SPKI accept/reject, anonymous vs mTLS, business/admin ALPN
   separation, 256 KiB frame, multi-stream routing and no 0-RTT.

## Acceptance

- `cargo ck -p octarium-quic` and scoped nextest pass; the six existing tests stay
  green.
- A business certificate cannot open the admin ALPN; an admin certificate cannot be
  a business client.
- A changed SPKI is terminal; no weaker verifier is used.
- No protocol/wire/management DTO is defined here.

## Do not

- Do not implement dispatch, supervisor lifecycle or artifact staging.
- Do not add Tokio/QUIC to `octarium-transport` or the local daemon.
- Do not enable migration or 0-RTT.

## Handoff

Freeze the public `QuicStream`/endpoint/keying-material API for 03–07.
