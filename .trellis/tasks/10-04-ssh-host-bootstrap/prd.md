# Bootstrap remote hosts through SSH

## Goal

Make remote-host setup convenient through verified SSH access, user-scoped server installation/upgrade and enrolled application identity, with an explicit TCP/TLS tunnel profile.

## Prerequisites

The server artifact, identity/readiness and TCP/TLS connection contracts from `10-04-implement-remote-tcp-host` must be accepted. QUIC child acceptance is needed only to claim tested QUIC direct integration; TCP tunnel setup does not wait for it.

## Requirements

- S1: Respect existing OpenSSH host/agent/jump configuration and verify host identity, including explicit first-contact trust and rejection of changed keys.
- S2: Probe OS/architecture, Pi prerequisites, version, writable paths and port availability without replacing the user's environment silently.
- S3: Install/upgrade pinned verified artifacts under the remote user with separate binary/config/data/log ownership and recoverable activation.
- S4: Enroll application TLS identity/credentials through verified SSH and store client credentials appropriately; do not copy/forward private SSH keys.
- S5: Provide loopback TCP/TLS tunnel and explicit direct profiles, with QUIC requiring native UDP reachability.
- S6: Preserve active session/data state under the agreed upgrade and service-manager policy, with actionable setup failures.

## Acceptance Criteria

- [ ] AC-S1: Host trust, agent/profile/jump behavior and changed-key rejection are tested through the actual SSH path.
- [ ] AC-S2: Missing Pi prerequisites and unsupported platforms produce diagnostics without unauthorized environment changes.
- [ ] AC-S3: Failed/interrupted install or upgrade preserves data and restores the prior usable binary according to policy.
- [ ] AC-S4: Credentials are scoped/stored correctly and absent from logs, command text and project metadata.
- [ ] AC-S5: SSH tunnel mode connects to loopback TCP/TLS with enrolled server identity; direct QUIC is never advertised as carried by ordinary SSH forwarding.
- [ ] AC-S6: Active-session and readiness/shutdown behavior matches the accepted upgrade policy and has isolated-host evidence.

## Out of scope

- Default root installation, system SSH policy changes, agent forwarding, UDP tunneling over SSH and real-host contact during planning.

## Decisions required before implementation review

Resolve initial server OS/architecture support, release signing/trust, user-service manager/fallback, application credential enrollment/revocation, first-contact trust UX and active-session upgrade policy. Linux user installation and system OpenSSH are recommended defaults.
