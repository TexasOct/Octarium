# Remote-host design decisions and constraints

## Confirmed scope

The host runs Pi and owns contained workspace files. Desktop continues to support local mode. Application traffic uses TCP + TLS and QUIC; no HTTP/SSE/WebSocket/HTTP3 service is proposed.

## Recommended service and transport boundaries

- Backend owns Pi execution, command queues, history and host-file authority; UI owns rendering, focus, layout and unsubmitted edits.
- A local service API and independently versioned wire DTOs separate domain types from network evolution.
- TCP/TLS and QUIC share command/event/file semantics; only their channel mapping differs.
- QUIC integrates TLS 1.3; TCP carries TLS 1.3 records. Disable application early data initially.
- ALPN `octarium/1`, Hello/auth/Ready, capability negotiation and bounded frames are proposed for the protocol child.
- Requests need operation IDs, explicit results, retained outcome lookup and deduplication limits. Do not promise exactly-once arbitrary tool side effects after crashes.
- Event cursors include server epoch and sequence. Snapshot/subscription handoff must have a replay barrier; lost cursors require explicit resync.
- A subscriber's congestion does not stop Pi draining. Bound queues and report lag instead of silently dropping required deltas.
- File save commits carry an expected revision, validate contained paths, stage data, recheck revision, and report conflicts/unknown outcomes accurately.
- Panel close/disconnect/stream cancellation are separate from StopSession. Local and remote lifetime policies must be explicit.

## SSH recommendation

Use the system OpenSSH client, local agent and existing host profiles/ProxyJump. Verify host keys; no agent forwarding, copied private keys, default root install, or remote contact is authorized by planning.

SSH can probe and install a pinned server artifact under the user account, verify readiness, and enroll TLS identity/application credentials. A loopback `SshTunnel` profile carries TCP + TLS via ordinary TCP forwarding. Native QUIC requires UDP reachability in a `Direct` profile. SSH login does not replace direct application authorization.

## Decisions to settle in later child reviews

Wire encoding/code generation, frame/channel limits, protocol compatibility window, trust/credential enrollment, event retention, deduplication crash boundaries, upload/revision semantics, remote idle retention, server OS matrix, artifact verification/signing, service manager fallback, and upgrade behavior for active sessions.

Recommended initial policies are Protobuf messages, no 0-RTT application data, Linux user-scoped deployment, and explicit QUIC/TCP profiles. These are proposals, not resolved implementation choices for later children.

## Authoritative references

- QUIC streams and ordering: https://www.rfc-editor.org/rfc/rfc9000.html#section-2
- QUIC/TLS integration: https://www.rfc-editor.org/rfc/rfc9001.html#section-3
- Early-data replay: https://www.rfc-editor.org/rfc/rfc9001.html#section-9.2
- TLS 1.3: https://www.rfc-editor.org/rfc/rfc8446.html
- OpenSSH login, host keys, forwarding and remote commands: https://man.openbsd.org/ssh
- Protobuf compatibility, if adopted: https://protobuf.dev/programming-guides/proto3/
