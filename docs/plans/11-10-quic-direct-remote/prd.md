# QUIC-direct remote host

## Goal

Let the desktop initialize the remote host over verified SSH once, then manage and
upgrade it over paired QUIC, run Pi and access contained files over QUIC, while local
mode remains available. Remote connections must survive client disconnects, host
restarts and daemon generation handoff honestly, and client and host must be able to
ship additive wire changes without a lockstep release.

SSH is a first-initialization channel only. After initialization, management and
upgrades use paired management QUIC. SSH is never the application transport, and there
is no SSH tunnel.

## Requirements

- Q1: Serve remote Pi and file operations over QUIC v1 with TLS 1.3. The transport
  authenticates the host and the client, carries the accepted frame/schema contract and
  never becomes a second business protocol.
- Q2: Initialize the remote host over verified SSH only for the first installation.
  Verify the host key, stage pinned and verified artifacts under the user, keep
  data/config/log paths separate from binaries, start the supervisor, enroll the
  initial administrator and retain a rollback path. Subsequent management and
  upgrades use paired management QUIC, not SSH. When the task host is available, a
  live PTY/agent task survives the daemon generation swap; otherwise the upgrade uses
  an explicit idle-only drain and never kills live work. Never forward the SSH agent
  or copy a private key.
- Q3: Enroll a business client with a short-lived pairing code. The first verified SSH
  flow enrolls the initial management administrator and may also sign the business
  client keypair. Later administrators pair over the management channel. Business and
  management certificates carry distinct roles; a business pairing code never grants
  management authority. Neither code nor private key is logged or stored in project
  metadata. Revocation and host identity rotation are explicit.
- Q4: Map control, requests, subscriptions and bulk transfers to independent QUIC
  streams. No cross-stream ordering is assumed. Slow subscribers and bulk transfers
  cannot block control, execution or unrelated requests.
- Q5: Negotiate a wire-schema window and advertise operation capabilities. Additive
  fields are tolerated by readers at the negotiated schema; a missing capability is
  refused structurally before the backend executes anything.
- Q6: Preserve request outcomes, event cursors and snapshots across stream resets,
  disconnects and host restarts. A stream reset is never reported as a successful
  operation, and a command with possible side effects is never retried blindly.
- Q7: Bound streams, queues, frame sizes, chunked objects and retained outcomes.
  QUIC flow control is a backstop; the negotiated application limits remain
  authoritative.
- Q8: Provide actionable diagnostics for first-init SSH setup, paired management,
  UDP reachability, TLS identity, certificate state, schema mismatch and capability
  gaps. A failed trust check never falls back to a weaker one.
- Q9: Keep local Unix-socket mode and its existing behavior unchanged.
- Q10: Provide a management-only QUIC endpoint on the supervisor, separate from the
  business protocol and available while the daemon is absent or being replaced. It
  authenticates a pinned host and a management-role client certificate, accepts only
  deployment operations, disables 0-RTT and never carries business operations.

## Acceptance Criteria

- [ ] AC1: A client or operator initializes the remote host over verified SSH, enrolls
  the initial management administrator and pins the host SPKI. After SSH is disabled,
  the client auto-pairs over management QUIC and can inspect and manage the deployment.
  A business client enrolls with a pairing code or the first-initialization flow. A
  changed SSH host key, changed SPKI, wrong, expired or reused code, a revoked client
  or a business certificate presented to the management endpoint is refused before any
  side effect.
- [ ] AC2: A failed or interrupted first install or paired update preserves persistent
  data and restores the prior usable binary. The installed artifact and its manifest
  are verified before activation; an unverified artifact is refused.
- [ ] AC3: When the window is opened to `N-1..=N`, an `N-1` client and an `N` host
  interoperate in both deployment orders. The current release is `8..=8`; adjacent
  versions are refused with a structured range. Unknown fields, unknown enum tags,
  absent optional fields, unsupported operations and out-of-window schemas behave as
  the wire contract says.
- [ ] AC4: Requests, subscriptions and bulk transfers run on independent streams. A
  slow subscriber or a large upload does not block control, Pi execution or other
  requests; a reset or truncated stream resolves to an unknown outcome or a resync,
  never to success.
- [ ] AC5: Client disconnect does not stop execution. Reconnect recovers snapshots,
  events and outcomes, or reports resync/unknown explicitly. Host restart changes
  the epoch and discards retained outcomes without pretending they succeeded.
- [ ] AC6: Stream exhaustion, oversize frames, slow readers, duplicate requests and
  cancel/stop races stay within the negotiated budgets and produce stable errors.
- [ ] AC7: A UDP-blocked network produces a reachability diagnostic and no trust or
  protocol bypass. QUIC 0-RTT is not offered for application data.
- [ ] AC8: Local Unix mode and its regression suite retain prior behavior.
- [ ] AC9: Native checks cover the desktop client against a remote host over LAN and
  WAN, including Wi-Fi change, sleep/wake, firewall failure, large file transfer and
  at least two concurrent subscriptions.
- [ ] AC10: With SSH unavailable after initialization, management status, artifact
  stage, update, rollback and administrator pairing succeed over the paired management
  QUIC endpoint. Business certificates and business operations are refused there, and
  0-RTT is not offered.

## Out of scope

- SSH tunneling, SSH port forwarding or SSH as the application data transport.
- SSH as the normal post-initialization management/upgrade path. Only the explicit
  user-consented break-glass recovery flow may use SSH after initialization.
- TCP/TLS fallback in v1; the seam remains transport-agnostic so a later plan can add
  it without changing the wire contract.
- QUIC 0-RTT application data, QUIC datagrams, HTTP/3 or WebTransport.
- Silent or unverified remote installation, root-by-default installation, SSH agent
  forwarding, and multi-user collaboration.
- New business operations beyond what the current wire catalog already exposes.

## Decisions required before production rollout

These decisions are production inputs. Code work against the frozen interfaces in
[contracts.md](contracts.md) may proceed with mocks and fixtures; no production host
contact or installation is authorized until they are confirmed.

- Revalidate the selected `quinn` 0.11.12 / `rustls` 0.23.45 (ring) / Tokio 1.53.1
  versions and advisories at implementation review; see [quic-selection.md](quic-selection.md).
- Confirm the artifact signing/trust root, release manifest and update channel.
- Choose the server platform matrix, service manager and packaging format.
- Confirm first-contact SSH host-key UX and the non-interactive authentication path
  (existing agent or explicit key).
- Confirm the paired management endpoint defaults: separate UDP port, ALPN
  `octarium-admin/1`, firewall guidance, artifact upload limits and audit retention.
- Confirm management pairing, renewal, revocation and break-glass recovery UX,
  including how a lost management credential is re-enrolled without silent SSH use.
- Confirm client credential storage (macOS Keychain first) and the Linux fallback.
- Confirm the proposed 90-day client certificate lifetime, renewal and revocation UX.
- Revalidate the v1 migration-off policy; enabling connection migration later is a
  design change and must re-run the identity/authorization tests.
- Confirm the active-session and data-preservation policy for host upgrades:
  hot generation handoff with a task host (D15), with an explicit idle-only drain
  as the fallback when live work cannot be preserved.

No production host contact or installation is authorized by this plan.
