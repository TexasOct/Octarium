# Frozen interfaces and agent autonomy

Status: frozen planning contract for the 11-10 plan. It fixes the shared protocol
surface, public types, process boundaries and cross-task coupling. It is not a
production authorization: the safety gates in [implement.md](implement.md) still
apply to real-host contact, artifact activation and installation.

"Frozen" means a task may implement against this surface with mocks and fixtures
before another task's code exists. It does not mean the code is already present.
Implementation status is tracked separately in [implement.md](implement.md#progress)
and the task documents.

Owner: the integration owner. Consumers may read this file; only the integration
owner edits it through the change process in §8. Changing a frozen item requires an
integration-owner-approved contract change. Do not fork a parallel type, a second
protocol or a private copy of a DTO.

## 0. Worker reading map

Read only the sections a task names; the rest is reference for integration or
contract changes.

| Task | Read | Reference only |
| --- | --- | --- |
| 01 protocol | §2, §7, §8 | §3–§6, §9–§10 |
| 02 QUIC | §2, §6, §7, §8 | §3–§5, §9–§10 |
| 03 first-init SSH | §4, §7, §8 | §2–§3, §5–§6, §9–§10 |
| 04 paired admin | §3, §7, §8 | §2, §4–§6, §9–§10 |
| 05 daemon server | §2, §6, §7, §8 | §3–§5, §9–§10 |
| 06 client link | §2, §6, §7, §8 | §3–§5, §9–§10 |
| 07 task host | §5, §7, §8 | §2–§4, §6, §9–§10 |
| 08 acceptance | §7, §8, §10 | §2–§6, §9 |

## 1. Frozen vs agent-owned

| Frozen: requires a contract change | Agent-owned: no approval needed |
| --- | --- |
| Frame header, frame kinds, handshake fields, operation names, schema window, limits | Internal module layout inside the task's write scope |
| ALPNs, UDP ports, TLS identity/roles, certificate lifetimes, pairing proof | Internal helper types and functions that are not exported |
| Public types and signatures listed in §4–§7 | Algorithms, data structures, caching and scheduling choices |
| Crate dependency direction and process boundaries | Test organization, fixtures, local benchmarks |
| Cross-process call sequences and state names (handoff, attach/replay) | Logging text, diagnostics formatting, internal performance tuning |
| Task write scopes and integration-owner shared files | Implementation order inside the task, internal milestones |
| Operation registry entries and capability names | Internal time estimates and how the task uses its slack |

An agent that needs a frozen item changed must stop and send a contract-change
request to the integration owner. It must not add a parallel type or edit another
task's write scope.

## 2. Frozen business protocol

### Versions and identity

| Item | Frozen value | Owner |
| --- | --- | --- |
| `PROTOCOL_VERSION` / `MIN_PROTOCOL_VERSION` | `4` / `4` for the current release | 01 |
| Business ALPN | `octarium`; the earlier `octarium/3` placeholder is retired | 01/02 |
| Wire schema window | `10..=10` (`MIN_WIRE_SCHEMA_VERSION`..=`WIRE_SCHEMA_VERSION`) | 01 |
| Frame header | 12 bytes: version, kind, reserved flags, channel, length | 01 |
| Control channel | `ChannelId::CONTROL = 0`; handshake/keepalive, plus Output* on independent output lanes | 01 |

### Connection defaults

| Setting | Frozen value |
| --- | --- |
| QUIC version | v1 (RFC 9000) |
| TLS | 1.3 |
| 0-RTT | disabled |
| Datagrams | disabled |
| Connection migration | disabled in v1 |
| Idle timeout | 60 s |
| Keepalive | 20 s |

### Frames and streams

`FrameKind` codes are frozen: `Hello=1`, `Ready=2`, `Refuse=3`, `Request=4`,
`Result=5`, `Cancel=6`, `Subscribe=7`, `Snapshot=8`, `Event=9`, `Resync=10`,
`Ping=11`, `Pong=12`, `Chunk=13`, `OutputBind=14`, `OutputReady=15`,
`OutputData=16`, `OutputConsumed=17`, `OutputGap=18`, `OutputMetadata=19`,
`OutputEnd=20`, `OutputError=21`.

2026-11-14 Unix TTY replacement is a paired protocol-4/schema-10 upgrade,
not an additive downgrade path. The output kinds have a bounded binary body,
not JSON byte arrays. See [TTY contract](../11-14-tty-binary-stream/design.md).
Only the Unix output adapter is implemented: the remote business classifier,
principal binding and QUIC stream integration remain task05/06 work.
Attach grants bypass retained JSON results; non-secret transient tombstones and
monotonic attach/request admission refuse reissuance. Old peers fail negotiation.

| Stream | First frame | Then | Closed by |
| --- | --- | --- | --- |
| Control | `Hello` (or the enrollment `Request`) | `Ping`/`Pong`, `request.cancel`, `request.outcome`, `client.renew` | connection close |
| Request | `Request` | optional `Chunk`; server `Result` (+ chunks) | client half-close, server finish |
| Subscription | `Subscribe` | server `Snapshot`, `Event`, `Resync`; client `Unsubscribe` | both halves |
| Bulk | `Request` (`file.read`/`file.write`) | `Chunk` frames and `Result` | client half-close, server finish |

Frozen rules:

- The control stream is the first client-initiated bidirectional stream and the
  only control stream. A second one is `PROTOCOL_ERROR`.
- A stream whose first frame is not the class it was opened for is reset with
  `PROTOCOL_ERROR`.
- The client opens every stream; the server never initiates one in v1.
- There is no cross-stream order. Results correlate by `RequestId`; events carry
  `(backend epoch, sequence)` cursors.
- Bulk reuses the request path and `Chunk` frames. No new `FrameKind` is added for
  bulk, subscriptions or cancellation.
- A reset or truncated stream before `Result` is `Unknown`, resolved through
  `request.outcome`; it is never success and side-effecting commands are never
  blindly retried.
- Close and reset codes are diagnostics; they never replace an operation result or
  an outcome lookup.

### Close and reset codes

| Code | Scope | Meaning |
| --- | --- | --- |
| `0x100 NORMAL` | connection | orderly close |
| `0x101 GOING_AWAY` | connection | server stopping; reconnect with backoff |
| `0x102 PROTOCOL_ERROR` | connection | framing or stream-usage violation |
| `0x103 AUTH_REVOKED` | connection | client identity no longer allowed |
| `0x104 IDLE_TIMEOUT` | connection | no traffic within the idle window |
| `0x105 SERVER_RESTART` | connection | restart; epoch will change |
| `0x01 CANCEL` | stream | cancellation prompt |
| `0x02 PROTOCOL_ERROR` | stream | malformed or misplaced frames |
| `0x03 OVERLOADED` | stream | concurrency or queue budget exhausted |
| `0x04 UNSUPPORTED` | stream | operation, schema or capability not served |
| `0x05 SHUTDOWN` | stream | server stopping |
| `0x06 RESYNC_REQUIRED` | stream | reopen with a cursor/snapshot |

### Handshake and operation envelope

The frozen types live in `octarium-protocol`:

- `Hello`, `Ready`, `Refuse`, `RefusalReason`, `Epoch`, `ServerIdentity`
- `Limits`, `WireSchemaRange`, `WireSchemaRefusal`
- `OperationRequest`, `OperationResult`, `Outcome`, `ErrorBody`
- `RequestId`, `OperationName`, `CancelRequest`

`Hello` carries `wire_schema_min` / `wire_schema_max`; `Ready` carries the host
range. The negotiated schema is the highest common value. A request outside the
window is `Unsupported` before dispatch.

### Capabilities and registry

`WireCapabilities` advertises the schema window, the operation inventory at the
negotiated schema, and non-operation `features`. Every public `OPERATION_*` name
has exactly one registry entry with `since`/`removed` metadata. The registry is the
source of truth for operation availability; the client gates UI on it. Task 05
consumes this registry and must not hardcode a second operation list; an unknown
name is `Unsupported` before backend execution.

### Limits

| Application limit | Frozen value | QUIC backstop |
| --- | --- | --- |
| `max_in_flight` | 64 | `max_concurrent_bidi_streams` 384 |
| `max_subscriptions` | 256 | same stream budget |
| `max_control_frame` | 1 MiB | stream receive window 20 MiB |
| `max_bulk_frame` | 16 MiB | stream receive window 20 MiB |
| `max_chunked_bytes` | 64 MiB | connection receive window 128 MiB |
| `max_event_backlog` | 1024 | per-subscription bounded queue |
| `max_replay_events` | 4096 | server retention |
| `max_request_history` | 4096 | server retention |

Application limits remain authoritative; QUIC transport parameters are fixed
deployment backstops set before the application handshake.

## 3. Frozen management protocol

| Item | Frozen value |
| --- | --- |
| ALPN | `octarium-admin/1` |
| UDP port | default 7879 (separate from business 7878) |
| Identity | pinned host SPKI + management-role mTLS |
| 0-RTT / datagrams / migration | disabled |
| Authority | deployment operations only |

Frozen operations: `status`, `ensure`, `stage`, `activate`, `rollback`, `stop`,
`pair`, `renew`, `clients`, `revoke`.

Frozen types (`RemoteAdminProfile` in `octarium-bootstrap`; management DTOs in
`crates/management`):

| Type | Required fields / variants |
| --- | --- |
| `RemoteAdminProfile` | management `RemoteEndpoint`, `ServerPin`, management credential reference, deployment id, certificate expiry |
| `ManagementRequest` | tagged enum for the ten operations; `Stage` carries `ArtifactStage` |
| `ManagementResult` | tagged enum matching the request; errors are `ManagementError { code, message }` |
| `ArtifactStage` | artifact id, target, digest, signature, chunk size, total size, expiry |
| `ManagementRole` | `Administrator`; a business role is refused |
| `ManagementError` | stable code + message; no secret or private key |

A business certificate, business pairing code or business operation is refused
before any side effect. Management reuses the frame codec and 12-byte header but
has its own ALPN, DTOs, operation namespace and registry; it does not enter the
business operation registry. It does not run the business `Hello`/`Ready`
handshake: after TLS/mTLS and ALPN, the first frame is a management `Request`
(normally `status`), and the result carries deployment/capability state.

Exact artifact size, chunk, concurrent-upload and request-rate limits are injected
production inputs. The DTO carries `chunk_size`, `total_size` and expiry; the
endpoint enforces the configured bound. Do not hardcode a guessed limit.

## 4. Frozen first-initialization SSH contract

Frozen helper commands (structured stdin/stdout, no shell interpolation):

- `octarium-server init`
- `octarium-server identity show --json`
- `octarium-server status --json`
- `octarium-server client enroll --csr - --role business --name "..."`
- `octarium-supervisor admin enroll --csr - --name "..."`
- `octarium-server pair --name "..."`

Business host admin commands: `octarium-server client list`,
`octarium-server client revoke <id>`, `octarium-server identity rotate`,
`octarium-server client renew`. Management admin commands:
`octarium-supervisor admin list`, `octarium-supervisor admin revoke <id>`.
These are local CLI commands, not business operations.

Frozen types (planned `octarium-ssh`):

| Type | Required fields / semantics |
| --- | --- |
| `SshProfile` | host, user, port; system OpenSSH behavior; no agent forwarding |
| `ProbeReport` | OS/arch, version, writable paths, business/admin UDP ports, disk, Pi prerequisites |
| `InstallPlan` | artifact id, target, manifest, signature, activation/rollback paths |
| `InstallResult` | activated artifact, previous artifact, readiness result |
| `EnrollmentRequest` | role, CSR DER, display name |
| `EnrollmentResult` | certificate chain, client/admin id, expiry, host pin |
| `SetupError` | stage-specific error: host key, auth, probe, artifact, activation, readiness, enrollment |

First initialization installs supervisor, task host and daemon artifacts, starts
the supervisor and enrolls the initial administrator. SSH never carries
application traffic, never forwards the agent and never becomes a fallback
transport.

## 5. Frozen task-host and lifecycle contract

Frozen task-host messages (private owner-only protocol; planned `crates/task-host`):

| Message | Semantics |
| --- | --- |
| `AttachRequest` | generation id + last acknowledged cursor |
| `AttachReply` | attachment id, replayed-from cursor, bounded buffer state |
| `Detach` | release the current attachment without stopping tasks |
| `Input` / `Resize` / `Signal` | task-scoped input, dimensions and signal |
| `Wait` / `Exit` | terminal status and process identity |
| `Output` | task id, cursor, bytes; backpressure when the buffer is full |

Frozen generation states, in order: `stage`, `successor`, `fence`,
`store/listener handoff`, `attach`, `publish`, `commit`, `rollback`.

The task-host wire format and local transport are agent-owned inside task 07. The
message semantics, cursor replay, bounded buffers and owner-only boundary are
frozen; the protocol must not be exposed to the client or the supervisor.

Frozen lifecycle rules:

- The supervisor owns process lifetime, generation/artifact pointer, journal and
  crash budget. It never opens the store or reads session/PTY data.
- The task host owns PTY/agent children, pipes and bounded event buffers. It never
  opens the store, serves the client protocol or decides permissions.
- The daemon generation owns the store lock, business protocol, client leases and
  subscriptions; it attaches to the task host after handoff.
- A new epoch invalidates old outcomes and leases. The client reconnects, refreshes
  capabilities, reacquires leases and resubscribes from cursors.
- A handoff deadline is not a kill deadline. If live work cannot be preserved, the
  update is blocked or explicitly degrades to idle-only drain.

## 6. Frozen crate and process coupling

Dependency direction is frozen:

```text
octarium-client
  └── BackendLink
        ├── octarium-protocol (frames, handshake, limits, outcomes)
        ├── octarium-wire (DTOs, schema window, capabilities)
        └── transport adapters

octarium-server / octarium-daemon
  └── dispatcher
        ├── octarium-protocol
        ├── octarium-wire
        └── transport adapters

octarium-supervisor
  └── management protocol
        ├── frame codec (octarium-protocol)
        └── octarium-quic (admin ALPN)

transport adapters
  ├── octarium-transport (Transport trait, Unix, memory)
  └── octarium-quic (quinn, rustls, Tokio)
```

Rules:

- `octarium-protocol` and `octarium-wire` stay transport-independent.
- `octarium-transport` stays synchronous and dependency-light.
- `octarium-quic` owns the async runtime and the QUIC/TLS stack; the local daemon
  never links it.
- `octarium-bootstrap` resolves endpoint and trust inputs; it does not start
  processes, perform TLS or execute business operations.
- Local mode keeps `octarium-daemon-manager` + `LocalPaths` + `UnixLink`; the local
  daemon never links `octarium-quic` or Tokio.
- `octarium-management` (planned) owns management DTOs and role checks; it does
  not enter the business registry.
- `octarium-ssh` (planned) is first-initialization only; it has no tunnel or data
  path.
- The supervisor is business-blind; the solid business path never enters it.
- `apps/octarium-supervisor/src/main.rs` is integration-owner-only. It wires
  `lifecycle.rs` and the feature-gated `admin.rs`; neither module edits `main.rs`.
- `apps/octarium-client/src/ipc.rs` is integration-owner-only. It wires `link.rs`,
  `quic.rs`, `admin.rs` and `enroll.rs`; task owners do not edit it.
- `crates/bootstrap/src/lib.rs` is integration-owner-only. Task 04 edits
  `remote.rs` and requests the export from the integration owner.
- New crates (`octarium-management`, `octarium-ssh`, `octarium-task-host`) and new
  apps (`octarium-server`, `octarium-task-host`) are added to the workspace by the
  integration owner; task owners do not edit root `Cargo.toml`/`Cargo.lock`.

## 7. Task input/output matrix

Each task may use mocks or fixtures for a frozen input whose producer is not
implemented yet. It may not claim acceptance until the real producer/consumer is
integrated.

Type names and semantic fields are frozen. Exact Rust visibility, derives, helper
methods and private representation are agent-owned. Method names and input/output
semantics are frozen; the owner may refine parameter types as long as they use the
frozen wire types and do not introduce a parallel protocol.

| Task | Frozen inputs | Frozen outputs | Agent-owned interior |
| --- | --- | --- | --- |
| 01 protocol | existing `protocol`/`wire`/`transport`; `reference/protocol-decisions.md` | frame/handshake/schema/limit types; operation/outcome types; `WireCapabilities`; operation registry | module layout, codec internals, fixtures |
| 02 QUIC | 01 types; `Transport` trait; existing `crates/quic` slice | `QuicServer`, `QuicClient`, `QuicConnection`, `QuicStream`, `QuicClientSession`, `QuicServerSession`; identity types; `server_config`/`client_config`; business/admin ALPN builders | endpoint internals, runtime/threading, TLS configuration details |
| 03 first-init SSH | 01/02; 04 `RemoteAdminProfile`; fixed helper commands | `octarium-ssh` types in §4; `setup.rs`/`enroll.rs` orchestration | probe/install implementation, diagnostics, command execution |
| 04 paired admin | 01/02; `octarium-bootstrap`; supervisor lifecycle | `crates/management` types in §3; admin endpoint; client `ipc/admin.rs` | endpoint internals, artifact staging, audit/rate limits |
| 05 daemon server | 01/02; `host`/`service`/`store` backend | `Dispatcher`, `OperationRegistry`, `RequestHandler`, `SubscriptionHandler`, `BulkHandler`; `OperationRequest -> OperationResult` seam | handler internals, queue/scheduling, subscription fan-out |
| 06 client link | 01/02; frozen `BackendLink` semantics | `BackendLink`, `UnixLink`, `QuicLink`, `LinkError`, `CallDeadline`, `SubscriptionHandle`; reconnect/epoch semantics | reconnect algorithm, task scheduling, queue implementation |
| 07 task host | 01; 04 activate contract; 05 daemon seam; 11-07 §9.1 | task-host protocol in §5; generation states; supervisor lifecycle API; daemon reattach seam | buffer implementation, PTY extraction, attach mechanics |
| 08 acceptance | all task outputs | `acceptance.md`, operator docs, remote test fixtures; no new protocol/types | test harness, environment setup, evidence format |

`BackendLink` frozen semantics: `call` (one operation, result/outcome),
`subscribe` (snapshot + events, cursor/resync), `release_workspace`,
`retire_workspace`, `capabilities`, `invalidation`. The UI never sees frames,
streams, sockets or QUIC ids. `RemoteBackend` consumes `BackendLink`; its public
API and the UI-facing backend contract stay the same for Unix and QUIC.

## 8. Change control

A frozen item may change only through an integration-owner-approved contract
change. The request must state:

1. the exact frozen item and why it is insufficient;
2. every affected task and public type;
3. the compatibility plan (additive field, new operation name, protocol version
   bump, or migration);
4. the tests that prove old and new peers behave correctly.

Rules:

- Additive optional fields inside the negotiated schema window do not require a
  protocol version bump, but still need a contract note and tests.
- A new business operation is a new `OperationName` plus one registry entry; it
  is not a new `FrameKind`.
- A new frame kind or a reinterpreted handshake field requires a protocol version
  bump and a compatibility window.
- A consumer must use the frozen type. A local copy, a parallel trait or a second
  management protocol is a review failure.

## 9. Time and agent autonomy

External gates are freeze and handoff reviews, not wall-clock deadlines. Internal
time estimates are agent-owned.

- Each task has at least **30% internal slack** for edge cases, tests and
  integration surprises. The slack is not a reason to expand scope.
- Each wave has an **integration buffer** before the next wave starts. The buffer
  is for replacing mocks with real producers, running scoped checks and resolving
  contract questions.
- An agent may choose its internal milestones, module layout, algorithms and test
  organization inside its write scope.
- Task deliverable lists describe the required public outcome and acceptance, not a
  prescribed internal implementation script. Agents may reorganize internal
  modules, tests and sequencing as long as the frozen surface and acceptance hold.
- An agent may not use slack to edit another task's scope or to change a frozen
  interface. Report a blocker early instead of silently diverging.
- A wave starts when its inputs are frozen, not when every upstream task is
  code-complete. Mocks and fixtures are expected.

Suggested wave schedule:

| Wave | Tasks | Entry gate | Exit gate |
| --- | --- | --- | --- |
| 0 | 01 | immediately | protocol/wire contract frozen |
| 1 | 02 | 01 frozen | QUIC public API frozen; management ALPN builder present |
| 2 | 04, 05, 06 | 02 API frozen | admin profile/DTO, server seam and `BackendLink` frozen |
| 3 | 03, 07 | 04 profile/DTO; 04 activate + 05 daemon seam | first-init flow and task-host handoff contract frozen |
| 4 | 08 | 03–07 report ready | acceptance evidence and operator docs |

07 may start task-host extraction after wave 0; wave 3 is the handoff integration
gate, not the first day of task-host work.

## 10. Freeze checklist

A frozen item is not "done" merely because this document names it. The owning
task must also provide the public shape and tests, and the integration owner must
accept the handoff.

| Contract | Frozen in this document | Code status | Owner |
| --- | --- | --- | --- |
| Business frame/handshake/schema/limits | yes | core implemented; registry/cross-version fixtures pending | 01 |
| Business operation/outcome/cursor | yes | core implemented; open follow-ups for delta DTOs, permission frames, bulk/git/watch | 01 |
| QUIC endpoint/stream/identity API | yes | initial slice implemented; management ALPN/public freeze pending | 02 |
| Management profile/DTO/artifact staging | yes | not implemented | 04 |
| Server dispatcher/operation seam | yes | not implemented | 05 |
| `BackendLink`/reconnect/epoch | yes | not implemented | 06 |
| Task-host attach/replay/generation states | yes | not implemented | 07 |
| First-init SSH helpers/probe/install/enroll | yes | not implemented | 03 |
| Acceptance/operator evidence | yes | not started | 08 |

Product and operations choices that are not part of the wire contract — artifact
trust root, service manager, packaging, SSH host-key UX, keychain fallback,
certificate lifetime and upgrade policy — are **injected inputs**. Tasks must
accept them through a parameter, adapter or configuration value; they must not
hardcode a guess or turn them into a protocol change.
