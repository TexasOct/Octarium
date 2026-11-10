# 04 — Paired management QUIC

Status: wave A; depends on 01 and 02. First-init acceptance needs 03;
activate/handoff acceptance needs 07.

## Goal

Provide a management-only QUIC endpoint on the resident supervisor. After first SSH
initialization, the client auto-pairs with a management-role certificate and the
pinned host SPKI, with no code and no SSH. The endpoint accepts only deployment
operations and stays available while the business daemon is absent.

## Owns

Exclusive: `crates/management/` (new),
`apps/octarium-supervisor/src/admin.rs`, `crates/bootstrap/src/remote.rs`,
`apps/octarium-client/src/ipc/admin.rs`, this task.

Read-only: `crates/quic` (02), `crates/protocol` (01),
`apps/octarium-supervisor` lifecycle (07),
`apps/octarium-client/src/ipc/link.rs` (06).

## Frozen boundary

[../contracts.md](../contracts.md) §3, §7, §8. Inputs: 01/02 types, bootstrap
profiles and the supervisor lifecycle. Outputs: `RemoteAdminProfile` in
`octarium-bootstrap`; management DTOs in `crates/management`; the admin endpoint and
client `ipc/admin.rs`. Agent-owned: endpoint internals, artifact staging, audit/rate
limits, tests. Time/sequencing: §9. Change: §8.

- ALPN `octarium-admin/1`, UDP 7879, pinned SPKI + management mTLS, no 0-RTT.
- Own envelope: reuses the frame codec/header but not the business `Hello`/`Ready`;
  the first frame is a management `Request`. It does not enter the business registry.
- Management role/allowlist; artifact stage carries id, target, digest, signature,
  chunk size, total size and expiry. Exact size/rate limits are injected inputs.

## Operations

| Operation | Purpose |
| --- | --- |
| `status` | deployment, generation, artifact and process state; no session data |
| `ensure` | start/recover the supervised deployment |
| `stage` | upload and verify an immutable artifact |
| `activate` | start a successor generation (07 owns handoff) |
| `rollback` | select the previous compatible artifact |
| `stop` | explicit managed stop under policy |
| `pair` | issue a single-use management pairing code (admin only) |
| `renew` | renew the authenticated management certificate |
| `clients` | list management clients and certificate state |
| `revoke` | revoke a management client |

No `session.*`, `file.*`, `workspace.*`, `permission.*`, `subscription.*` or agent
operation is valid here.

## Deliverables

1. Management protocol and typed errors in `crates/management`.
2. Supervisor endpoint: QUIC/TLS 1.3 + mTLS, pinned SPKI, management role, chain/
   allowlist/revocation, rate limits, bounded artifact upload and owner-only audit
   log; no business dispatch and no store open.
3. First-init admin enrollment: `octarium-supervisor admin enroll --csr - --name ...`;
   role-scoped certificate, expiry and fingerprint record.
4. Client: `RemoteAdminProfile`, credential references, auto-pair reconnect,
   status/stage/activate/rollback/pair/renew/revoke and break-glass errors.
5. Additional admins: existing admin issues a single-use management code; new client
   redeems it; business codes/certificates are refused.
6. Supervisor self-update: separate two-slot transaction over the same channel; never
   replace the serving executable; report blocked when unsafe.
7. Tests: SSH-disabled auto-pair, business cert/role/operation refusal, wrong/expired/
   reused code, artifact digest/signature/size limit and audit without secrets.

## Acceptance

- With SSH disabled, `status`, `stage`, `activate`, `rollback` and `pair` work.
- The endpoint is reachable while the business daemon is down.
- A business certificate or pairing code cannot authenticate.
- A management credential cannot call business operations.
- Lost management credential produces a break-glass diagnostic; no silent SSH.
- `cargo ck -p octarium-management -p octarium-supervisor -p octarium-client` and
  scoped nextest pass.

## Do not

- Do not add business operations or open the store.
- Do not expose the task-host protocol.
- Do not make the client spawn/kill processes or implement the handoff (07 owns it).

## Handoff

Freeze `RemoteAdminProfile`, ALPN/port, management DTOs and role checks for 03, 06,
07 and 08.
