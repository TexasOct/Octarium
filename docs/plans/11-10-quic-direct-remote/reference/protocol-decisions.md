# Remote protocol v1 decisions

> Migrated from the deleted `10-04-define-remote-protocol` task. This is
> normative reference for [task 01](../tasks/01-protocol-contract.md), not an
> active task.

- Status: decided for protocol v1; implements `P1`–`P7` from the
  [plan PRD](../prd.md).
- Scope: the bytes, bounds and semantics a remote client and a Pi host agree on.
  Transport deployment (TLS plumbing, QUIC recovery, SSH bootstrap) stays in its
  own plans.
- Enforced by `crates/protocol` and `crates/transport`, whose READMEs route into
  the implementing modules.

This page resolves the open list "Decisions required before implementation review"
in the [plan PRD](../prd.md). Changing a decision here is a protocol change and
follows the compatibility rule in D2.

## D1. Encoding and code generation

**Decision.** Business payloads are JSON encoded (`serde_json`) inside a fixed
binary frame header. Protocol 4 adds Output* kinds 14–21 with explicitly bounded
binary bodies: OutputData is raw bytes; only OutputMetadata embeds bounded JSON.
Protocol 5 replaces the kind-13 Chunk JSON envelope with bounded binary fields
followed by raw fragment bytes. Reassembled request/result/event objects remain
JSON. There is no numeric-array expansion of each serialized snapshot byte.
There is no IDL or code generation. The Unix TTY implementation and limits are
recorded in [TTY design](../../11-14-tty-binary-stream/design.md).

**Rationale.** The protocol is small and changes while the remote path is being
built: a Rust-derived schema keeps message and consumer in one place, tolerates
unknown fields across builds, and adds no build step or generated code to review.
The bandwidth cost is bounded by frame limits, and the payloads are mostly small
control messages.

**Consequence.** `crates/protocol` has no `proto/` directory (the
[protocol design](protocol-design.md) sketch left that path conditional). Payload types live beside
the envelope and are mapped from `octarium-api` values; `octarium-api` types are never
serialized directly, because they carry `PathBuf`, `Instant` and `Arc` values and
would tie the wire to domain refactors. Domain snapshots that must cross the wire
get an explicit protocol DTO (`ConversationSnapshot`, session and file views).

## D2. Version, compatibility window and ALPN

**Decision.** `PROTOCOL_VERSION = 5`, `MIN_PROTOCOL_VERSION = 5`, ALPN identifier
`octarium`. The protocol-5 binary Chunk change requires upgrading both peers;
versions 1–4 are not supported. Business-schema negotiation is independent of
this framing change. `Hello` states the sender's version; the server refuses a version
outside `[MIN_PROTOCOL_VERSION, PROTOCOL_VERSION]` with
`RefusalReason::VersionMismatch`.

Additive changes are compatible: new payload fields are sent optionally and
ignored by older peers. Structural changes are not: the header layout, existing
field meanings and the `FrameKind` code table are append-only. Because unknown
frame kinds are a hard protocol error (D3), adding a kind requires raising
`MIN_PROTOCOL_VERSION` and a version window that admits both peers.

**Rationale.** One explicit window in two constants is testable, and it lets a
client in the field state its version while the server enforces the supported window. Field addition stays
cheap so early remote work does not need a coordinated release.

**Consequence.** `Hello::check` and `Ready::check` are the only version gates; no
module adds a private compatibility branch. A protocol bump updates the two
constants, the ALPN decision and this page together; the stable business ALPN
`octarium` is not a substitute for the explicit version check.

## D3. Framing, lanes and bounds

**Decision.** Every frame is a 12-byte header followed by the payload:

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 2 | protocol version, big endian |
| 2 | 1 | `FrameKind` code |
| 3 | 1 | reserved flags, zero |
| 4 | 4 | channel id, big endian |
| 8 | 4 | payload length, big endian |

`ChannelId::CONTROL` is channel 0 and carries `Hello`, `Ready`, `Refuse`, `Ping`
and `Pong`; Output* also uses channel 0 on a separate output connection/stream.
Its body ceiling is 65,552 bytes, independent of normal control limits.
A connection frame on any other lane, or a stream frame on the control
lane, is `MisplacedControlFrame`. The control lane is bounded by
`max_control_frame` (1 MiB) and every other lane by `max_bulk_frame` (16 MiB).
Length is validated against the lane limit before the payload is buffered, and a
decoded frame must consume exactly its declared bytes (`TrailingBytes` is an
error).

**Rationale.** A fixed header keeps allocation proportional to a declared and
checked length, so no peer can make the other allocate by claiming a large frame.
Rejecting unknown kinds and reserved flags keeps a future multi-version peer from
silently misreading a frame it does not implement.

**Consequence.** Transports deliver one complete frame per call and never re-frame
(see `crates/transport`). Bulk file transfer uses its own authenticated
connection and its own lane rather than raising the control bound.

### Protocol-5 Chunk payload (kind 13)

All integers are big-endian. The payload starts with target tag `u8` (1=request,
2=result, 3=event), transfer `u64`, index `u32`, total `u32`, total bytes `u64`,
fragment length `u32`. Request/result targets then carry backend length `u16`,
UTF-8 backend (at most 1024 bytes), epoch `u128`, and sequence `u64`; event
targets carry subscription `u64`. Exactly the declared fragment bytes follow,
with no trailing bytes. Fragment data is at most 64 KiB. Structural lengths
and UTF-8 are validated before copying target/data; the assembler checks the
negotiated object ceiling before reserving the object, retaining target-scoped
Oversized failures. Aggregate reservations, ordering, interleaving and deadlines
are unchanged. Both adapters send these chunks on channel zero.

## D4. Limits and negotiation

**Decision.** Limits are values on `Hello`, not constants at a call site:

| Limit | Ceiling |
| --- | --- |
| `max_control_frame` | 1 MiB |
| `max_bulk_frame` | 16 MiB |
| `max_in_flight` | 64 |
| `max_event_backlog` | 1024 |
| `max_replay_events` | 4096 |
| `max_subscriptions` | 256 |
| `max_request_history` | 4096 |

A peer refuses zero or above-ceiling values with `RefusalReason::InvalidRequest`
before sending `Ready`. The effective limits are the field-wise minimum of both
offers (`negotiate`), and both sides use that set for their own allocations.

**Rationale.** The same code runs loopback, LAN and SSH-forwarded, so the bound has
to come from the deployment rather than from a compile-time constant. Taking the
minimum needs no agreement step: either side can tighten, neither can loosen.

## D5. Operation identity, retention and crash outcomes

**Decision.** The client sends a request sequence; the server answers with
`RequestId { service: ServiceId, sequence }`, where `ServiceId` is `(backend,
epoch)`. Per backend epoch the server retains the last `max_request_history`
terminal outcomes keyed by id, and a duplicate id returns the retained outcome
instead of re-executing. An admission that the server durably accepted but did not
finish (host crash, forced stop) is reported as an unknown outcome, never as
success and never auto-retried when the command may have side effects. `Cancel`
is idempotent by id and racing a completion is not an error.

**Rationale.** A remote client cannot see the host's process boundaries, so the
protocol has to say "unknown" explicitly rather than infer it from a closed
connection. Promising exactly-once tool effects would be a promise the host cannot
keep once a tool ran and the process died.

**Consequence.** Requests that mutate harness state must be safe to report as
unknown; UI copy and retry policy follow the outcome, not the transport state.
Retention is per epoch, so an epoch change discards terminal history and unknown
outcomes become the only honest answer for in-flight work.

## D6. Event cursors, snapshot handoff and replay

**Decision.** The server has an `epoch` (its incarnation) and a monotonic
`sequence` per backend. Every event carries `EventCursor { service, revision }`.
`snapshot_subscribe` returns the snapshot together with the cursor of the last
event it already contains; events after that cursor follow on the subscription.
Replay from a cursor replays at most `max_replay_events` events; beyond that, or
when the cursor belongs to another epoch, the server sends an explicit resync
signal and the client reloads a snapshot instead of receiving a silent gap. A
subscriber that falls more than `max_event_backlog` behind is reported as lagging
and resynchronized; it never blocks Pi execution or other subscribers.

**Rationale.** Snapshot plus cursor makes the handoff race-free without holding
execution still, and an explicit resync keeps "I lost events" distinguishable from
"I have every event".

**Consequence.** Cursors are not durable client state beyond a reconnect attempt:
a client that reconnects with an epoch it no longer holds must resync. Event
payloads carry resource identity (`SessionKey`, `FileKey`, `WorkspaceKey`), never
transport-local ids.

## D7. File revisions and staging

**Decision.** Files are addressed by workspace key plus a relative, validated path
(never an absolute host path). A read returns a `FileFingerprint`; a save carries
the fingerprint it expects. The host writes to a staging file, rechecks the
fingerprint, then commits atomically. A mismatch is a conflict, an interruption is
an unknown outcome, and neither is reported as a successful save. Paths are
resolved and contained under the workspace root after canonicalization.

**Rationale.** Revision-fenced saves are the only way to avoid clobbering an
external editor's write, and staging keeps a failed transfer from leaving a
half-written file. Relative addressing means a client cannot name host files
outside the workspace it was granted.

**Consequence.** Bulk transfer gets its own authenticated connection (the control
lane bound is not raised for it) and reports progress without changing the
revision contract. Directory listings and previews never require a client-visible
absolute path.

## D8. Authentication and transport security

**Decision.** The application protocol assumes an authenticated, encrypted byte
stream and does not carry its own credential exchange in v1. Deployment profiles:

| Profile | Identity |
| --- | --- |
| Local (unix socket / loopback) | socket permissions `0600` plus a per-user token file read by the client |
| TCP | TLS 1.3, ALPN `octarium/1`, server certificate pinned by SPKI at enrollment |
| QUIC | TLS 1.3 with the same pinned identity, no early application data |
| SSH | system OpenSSH performs host-key verification and forwards a loopback TCP connection; TLS still runs inside it |

**Rationale.** One TLS configuration shared by TCP and QUIC keeps the two
transports from diverging, and pinning by SPKI survives certificate renewal. Doing
SSH with the system client keeps key management and host verification in the tool
users already trust; it also means QUIC is never tunnelled through SSH (UDP is not
forwarded).

**Consequence.** Enrollment (how a client learns the pinned key) is a deployment
concern recorded in the TCP and SSH plans, not a protocol message. `RefusalReason::
Unauthorized` is the only application-level auth answer, and it is sent after
transport authentication succeeded.

## D9. Session lifetime across disconnects

**Decision.** A lost client connection does not stop Pi execution. Execution
continues until an explicit stop, an idle grace expiry, or host shutdown. Closing a
panel, releasing a subscription and cancelling a stream are distinct client
actions and none of them stops the session. Reconnecting with a valid cursor
resumes delivery; anything else resyncs from a snapshot.

**Rationale.** The remote host is the owner of execution, not a rendering helper of
one window. Users close laptops and windows; a session that dies with the socket
makes remote work unusable.

**Consequence.** Idle policy is a server setting (the local backend's
`LocalLifetimePolicy` is the local equivalent) and is reported to clients through
capabilities rather than assumed.

## Open follow-ups

- `BackendEvent::SessionChanged` currently ships a whole `SessionSnapshot`. The
  remote mapping needs a delta DTO before the event path is usable at interactive
  rates; the cursor/replay contract above is what makes that safe to add.
- Subagent inspection/steering is an optional producer seam that a remote adapter
  may refuse; capabilities report the refusal instead of the client guessing.
- Permission requests (`permission_consumer` guard) need an explicit request/answer
  frame pair; the local guard lifetime maps to a subscription, not a connection.
- Bulk file transfer channel, directory watching and git operations have no
  protocol messages yet; they are added as their own DTOs under D1.
