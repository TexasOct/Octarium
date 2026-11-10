# 08 — Remote acceptance and operator evidence

Status: final wave; starts when 03–07 report ready. May prepare fixtures earlier.

## Goal

Prove the new remote lifecycle end to end and leave an operator runbook that matches
the implemented behavior. This task owns evidence and acceptance, not feature
implementation.

## Owns

Exclusive: `crates/client-daemon-tests/tests/remote_*` (new),
`docs/plans/11-10-quic-direct-remote/acceptance.md`,
`docs/guides/remote-*.md` (new), this task.

Read-only: all implementation crates/apps. Report a feature bug to its task owner; do
not patch another task's source.

## Frozen boundary

[../contracts.md](../contracts.md) §7, §8, §10. Inputs: the outputs of 01–07 as
listed in the task matrix. Outputs: `acceptance.md`, operator docs and remote test
fixtures; no new protocol or public type. Agent-owned: test harness, isolated
environment setup, evidence format. Time/sequencing: §9. Change: §8.

## Acceptance matrix

### First initialization

- [ ] Verified SSH host key; changed key stops.
- [ ] Probe reports OS/arch, paths, business/admin UDP ports, disk and Pi prerequisites.
- [ ] Signed artifact verified; interrupted install restores the prior binary.
- [ ] Initial admin enrolled; business enrollment works or is explicitly skipped.
- [ ] After init, SSH is disabled and normal management still works.

### Paired management

- [ ] Auto-pair over QUIC with pinned SPKI and management mTLS.
- [ ] Status, stage, activate, rollback, pair, renew and revoke work.
- [ ] Business cert/role/operation refused; supervisor reachable while daemon is down.
- [ ] Lost/expired/revoked management credential reports break-glass; no silent SSH.
- [ ] 0-RTT absent; artifact size/digest/signature limits hold.

### Business QUIC

- [ ] `Hello`/`Ready`, capabilities, one request and one subscription.
- [ ] Independent streams; slow subscriber/bulk does not block control.
- [ ] Client disconnect does not stop execution; reconnect resubscribes from cursor or
      reports resync/unknown.
- [ ] Host restart/epoch change never turns unknown into success.
- [ ] Bulk upload/download, chunk budgets and revision conflict.

### Hot generation handoff

- [ ] Live PTY and live agent task keep process identity and output across a swap.
- [ ] Client reconnects, reacquires leases and resubscribes.
- [ ] Old generation exits after commit; previous artifact retained.
- [ ] Failed successor rolls back without killing tasks or creating a second writer;
      incompatible migration reports recovery-required.

### Platforms and network

- [ ] macOS client against a Linux host over LAN and WAN.
- [ ] Wi-Fi change, sleep/wake, UDP-blocked/firewall failure.
- [ ] Two concurrent subscriptions and a large file transfer.
- [ ] No SSH tunnel, TCP fallback or unverified trust path.

## Deliverables

1. `acceptance.md`: commands, environment, results, limitations and unverified
   platform statements.
2. Operator runbook: first init, firewall/admin port, auto-pair/renewal,
   stage/activate/rollback, break-glass recovery and `doctor`.
3. Isolated fixtures that never contact a production host.
4. Plan-index/current-status updates handed to the integration owner.

## Exit

- AC1–AC10 in [../prd.md](../prd.md) have evidence or an explicit limitation.
- No task claims a platform or native interaction that was not exercised.
- Old TCP/TLS, SSH tunnel and SSH-for-every-upgrade stay deleted.
- All scoped checks recorded; no workspace-wide command substitutes for a missing test.
