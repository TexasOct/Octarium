# octarium-protocol

[Core index](../../docs/code-index/core/README.md)

Wire envelope between the desktop client and a remote Backend host. This crate
owns bytes: protocol version and ALPN, the fixed frame header, channel identities,
bounded payload encoding, numeric limits and the opening handshake. It carries no
service operations yet — request, result and event payloads are added here as
their own DTOs, mapped from `octarium-api` rather than serialized straight off it,
so the wire stays free of host paths, `Instant` and `Arc` values.

Accepted decisions that this crate implements are recorded in the
[remote protocol decisions](../../docs/plans/11-10-quic-direct-remote/reference/protocol-decisions.md).

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-protocol`; `serde` and `serde_json` only, no host services |
| [src/lib.rs](src/lib.rs) | Module declarations, re-exports and the boundary rules |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [version](src/version.rs) | `PROTOCOL_VERSION`, `MIN_PROTOCOL_VERSION`, ALPN `octarium` (protocol/min 6/6), compatibility predicate | [Remote protocol design](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [frame](src/frame.rs) | 12-byte header (`version`, `kind`, reserved flags, `channel`, `length`), `FrameKind` codes, `ChannelId` and control-lane placement | [Remote protocol design](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [codec](src/codec.rs) | Length-bounded encode/decode, exact frame boundaries, typed `CodecError` | [Remote protocol design](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [limits](src/limits.rs) | Frame sizes, in-flight, backlog, replay, subscription and history ceilings; field-wise negotiation | [Remote contracts](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [wire_schema](src/wire_schema.rs) | Payload-schema range, negotiation and structured refusal detail | [Wire schema compatibility](../../docs/plans/11-10-quic-direct-remote/wire-schema.md) |
| [handshake](src/handshake.rs) | `Hello`, `Ready`, `Refusal`/`RefusalReason`, `Epoch` and `ServerIdentity` | [Remote contracts](../../docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md) |
| [chunk codec](src/chunk/codec.rs) | Protocol-5 big-endian target/length fields and raw fragment bytes, bounded before codec allocation | [Encoding decision](../../docs/plans/11-10-quic-direct-remote/reference/protocol-decisions.md#d1-encoding-and-code-generation) |
| [operation](src/operation.rs) | `RequestId`, validated `OperationName`, `Outcome`/`ErrorBody`, `OperationResult` and `CancelRequest` | [Operation identity (D5)](../../docs/plans/11-10-quic-direct-remote/reference/protocol-decisions.md#d5-operation-identity-retention-and-crash-outcomes) |

## Rules

- Business payloads are JSON encoded inside the fixed binary header. TTY output
  kinds 14–21 use the bounded binary codec in [pty_output](src/pty_output.rs):
  Data carries raw bytes, not a JSON array. Metadata alone is bounded JSON.
  Protocol 5/min 5 requires a paired client/daemon upgrade; older peers are refused.
  Chunk kind 13 now uses [a bounded binary envelope](src/chunk/codec.rs) with
  raw fragment bytes, not JSON numeric arrays. The reassembled business object
  remains JSON; object/aggregate reservation and ordering rules are unchanged.
  Request/result chunk targets admit at most 1024 UTF-8 backend-identity bytes.
- `ServerIdentity.hostname` is optional display metadata, never backend, epoch or
  routing authority. Missing means unavailable. Present values must be complete
  UTF-8, nonempty, at most 255 bytes, without controls or outer whitespace; invalid
  present metadata refuses the handshake. Daemon discovery omits unavailable,
  truncated or invalid names instead of publishing a prefix. The client displays
  the admitted active control lane's value, without replacing original-lane
  subscription or operation custody; a missing replacement value clears the old
  display. This additive field does not change protocol/schema versions.
- Clients and servers may add payload fields; they may not reuse or retype them.
  `compatible` accepts the documented version window instead of a version bump for
  additive changes.
- Numeric limits are data, not constants at the call site: `negotiate` takes the
  field-wise minimum of both offers, and `Limits::validate` refuses zero and
  above-ceiling values before the handshake replies.
- The payload-schema range travels in `Hello`/`Ready`; `WireSchemaRange` rejects
  inverted ranges and negotiates the highest common schema. A disjoint range is a
  structured `Refusal` before any operation frame.
- Chunked objects have their own negotiated `max_chunked_bytes` limit (80 MiB),
  independent of the unchanged 1 MiB control / 16 MiB bulk frame limits. This
  accommodates workspace snapshots above the former 64 MiB object ceiling
  without truncating session content. If a peer omits this additive field, its
  object ceiling defaults to the legacy 16 MiB. Reassembly reservations remain
  bounded to 96 MiB total per connection, not 80 MiB per in-flight object.
  Rebuild and upgrade client and daemon together: older builds
  validate offers against their own ceiling before negotiating the minimum,
  so an older daemon can refuse the new 80 MiB offer. Rebuilding does not replace
  a running daemon; stop it only after its current work is safe to stop.
- Frames that belong to the connection itself (`Hello`, `Ready`, `Refuse`, `Ping`,
  `Pong`) travel on `ChannelId::CONTROL`; a stream lane refuses them. Output*
  frames also use channel 0, on a separate authenticated output connection.
  Their body limit is 65,552 bytes, with independent prelude/credential/metadata caps.
- The operation envelope carries lineage and outcome, not arguments: the schema
  that owns an operation names it (`OperationName`) and maps its own payload, so
  an unknown operation is a structured refusal instead of a parse failure. An
  `Unknown` outcome is honest state, not an error to retry blindly.
- Unknown frame kinds and non-zero reserved flags are protocol errors: a peer must
  not silently skip kinds it does not understand.

## Tests and check entrypoints

| Entry | What to inspect |
| --- | --- |
| [frame tests](src/frame/tests.rs) | Kind round-trips, control-lane placement, short input, unknown version, reserved flags and per-lane payload bounds |
| [codec tests](src/codec/tests.rs) | Typed and pre-encoded payloads, unknown-field tolerance, truncation versus trailing bytes, encode-side and decode-side size refusal |
| [limits tests](src/limits/tests.rs) | Defaults as the ceiling, zero and above-ceiling refusal, field-wise negotiation, per-lane frame limits |
| [handshake tests](src/handshake/tests.rs) | Version window, invalid offers, negotiated `Ready`, epoch precision, refusal wire shape |
| [operation tests](src/operation/tests.rs) | Status tags, epoch as a decimal string at the `u128` ceiling, name validation, unknown-field tolerance, cancel payload |

Run from the workspace root:

```sh
cargo check -p octarium-protocol --all-targets --locked --offline
cargo clippy -p octarium-protocol --all-targets --all-features --locked --offline -- -D warnings
cargo nextest run -p octarium-protocol --lib
```

Formatting and combined workspace checks remain in the root README.
