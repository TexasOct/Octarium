# 03 — First-initialization SSH

Status: wave A; depends on 01, 02 and the 04 admin-profile/DTO planning surface.

## Goal

Initialize a remote host once over verified OpenSSH: install the pinned
supervisor/task-host/daemon artifacts, establish host identity, start the
supervisor and enroll the initial administrator. Afterward, management and upgrades
use paired management QUIC; SSH is not part of the running lifecycle.

## Owns

Exclusive: `crates/ssh/` (new `octarium-ssh`),
`apps/octarium-client/src/setup.rs`,
`apps/octarium-client/src/ipc/enroll.rs`, this task.

Read-only: `crates/protocol`, `crates/quic`, `crates/bootstrap`, `crates/management`
(04), `apps/octarium-supervisor` (04/07), `apps/octarium-client/src/ipc/admin.rs`
(04).

## Frozen boundary

[../contracts.md](../contracts.md) §4, §7, §8. Inputs: 01/02 types, 04
`RemoteAdminProfile` and the fixed helper commands. Outputs: `octarium-ssh` types
(`SshProfile`, `ProbeReport`, `InstallPlan`, `InstallResult`, `EnrollmentRequest`,
`EnrollmentResult`, `SetupError`) and the `setup.rs`/`enroll.rs` orchestration.
Agent-owned: probe/install implementation, diagnostics, command execution, tests.
Time/sequencing: §9. Change: §8.

## First-init requirements

- **S1 Host identity:** system OpenSSH and the user's profile/agent/jump config;
  verify the host key; require explicit first-contact trust; stop on a changed key.
  Never use `StrictHostKeyChecking=no`, forward the agent or copy a private key.
- **S2 Probe:** OS/arch, version, writable paths, business/admin UDP ports, disk and
  Pi prerequisites. Report missing prerequisites; do not mutate the environment.
- **S3 Artifact:** pinned manifest/signature, stage under the remote user, activate
  atomically, keep binaries/config/data/logs separate and retain rollback.
- **S4 Enrollment:** submit CSRs through structured stdin to
  `octarium-supervisor admin enroll --csr - --name "..."` and optionally
  `octarium-server client enroll --csr - --role business ...`. Host private keys
  never leave the host.
- **S6 Readiness:** start the supervisor as a user service; verify admin and business
  readiness; preserve persistent data on failure; return stage-specific errors.
- **Not retained:** S5 tunnel, TCP/TLS transport, SSH data path, SSH for every
  upgrade and SSH as normal post-init management.

## Deliverables

1. `octarium-ssh`: profile, probe, install, identity enrollment and diagnostics.
2. Fixed helper commands with structured stdin/stdout; no shell interpolation of
   paths, names or tokens.
3. First-init orchestration: install/start supervisor, enroll initial admin and
   optional business client, return profile references and host pin, verify
   readiness.
4. Failure policy: interrupted install restores the prior artifact; failed admin
   enrollment does not claim success; unavailable management port is a probe/readiness
   failure, not an SSH fallback.
5. Tests: known-host/changed-key stop, probe, signed-artifact verification,
   interrupted-install rollback, CSR enrollment, readiness parse and no secret in
   command text/logs.

## Acceptance

- An isolated host is initialized once; the admin profile works over QUIC.
- With SSH disabled after initialization, task 04 can auto-pair.
- Wrong host key, unverified artifact, wrong CSR role, duplicate admin enrollment
  and readiness timeout fail closed.
- No tunnel, port forward, TCP data path or SSH upgrade flow is added.
- `cargo ck -p octarium-ssh -p octarium-client` and scoped nextest pass.

## Do not

- Do not implement the management QUIC server (04), business daemon (05) or
  supervisor handoff (07).
- Do not create a second lifecycle owner or a client-side daemon spawn path.
- Do not store SSH keys for normal post-init management.

## Handoff

Report the command contract, returned profile data, artifact layout and rollback
behavior to 04, 06 and 08.
