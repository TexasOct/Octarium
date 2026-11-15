# Wire schema compatibility

Status: the **schema-window mechanism** is implemented for the current schema (12):
`crates/protocol` carries the range in `Hello`/`Ready`, `crates/transport` negotiates
it, and `crates/wire` checks the window. The operation registry, schema dump and
cross-version fixtures are future work and are not claimed here.

[Plans index](../README.md) · [Remote plan](README.md) ·
[wire owner](../../../crates/wire/README.md) · [protocol owner](../../../crates/protocol/README.md)

This page defines how the client and the host will evolve payloads independently. It
is transport-independent: the same rules apply to the local Unix socket and to QUIC.

## Three versions, three jobs

| Version | Owner | Covers | Window |
| --- | --- | --- | --- |
| `PROTOCOL_VERSION` | `octarium-protocol` | header layout, frame kinds, handshake envelope, lane placement | `MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION` |
| `WIRE_SCHEMA_VERSION` | `octarium-wire` | operation names, DTO fields, enum tags | `MIN_WIRE_SCHEMA_VERSION..=WIRE_SCHEMA_VERSION` |
| operation availability | `octarium-wire` registry | which named operation a peer serves | per-operation `since` / `removed` (future) |

A new business field must not bump the protocol version. A new frame kind must.
`FrameKind` stays a small, append-only transport table: new business operations use
`FrameKind::Request` / `Result` / `Event` and a new `OperationName`, not a new kind.

## Negotiation

`Hello` carries the client's `wire_schema_min` / `wire_schema_max`; `Ready` carries
the host's range. Both fields are part of the current handshake; there is no legacy
peer to infer a range for.

```text
negotiated = min(client_max, server_max)
accept     = negotiated >= max(client_min, server_min)
```

If the ranges do not overlap, the host refuses before executing anything. The refusal
uses `RefusalReason::InvalidRequest` and adds a structured `wire_schema` detail with
both ranges. The message remains readable without the detail.

Rules after negotiation:

- Requests carry the schema they are encoded at, normally the negotiated value. The
  host accepts a request whose `schema` is inside its own window and not above the
  negotiated value.
- A result is interpreted under the schema of its request. An event is interpreted
  under the schema of its subscription.
- A sender may include optional fields newer than the negotiated schema. The receiver
  ignores unknown fields. A sender must not make success depend on a field the
  receiver cannot interpret at the negotiated schema.
- The negotiated schema is the semantic contract, not a byte-level fingerprint.

Current release: `MIN_WIRE_SCHEMA_VERSION = 12` and `WIRE_SCHEMA_VERSION = 12`, so both
peers must speak 12. Schema 12 preserves optional informational message metadata
(neutral notices and supervisor requests) across transcript and streaming DTOs.
The minimum is paired to prevent older peers silently losing the adapted display;
no new command authority is introduced. Missing metadata still leaves the original
content renderable; unknown notice tags fail decoding rather than inventing facts.
Schema 11 added producer-reported creation instants. The schema 10 TTY upgrade
added `pty.output.attach`, bounded metadata and transient outcomes. Older peers
are explicitly refused, not silently switched to `pty.read`. Protocol 4 separately
owns the new binary Output* kinds. `Session.wire_schema` carries the negotiated value. Request
constructors still use the build schema while the window has one version; the first
real `N..=N+1` window must thread the session schema into those constructors. The
window checks are centralized so that change is localized.

## Evolution rules

| Change | Allowed inside a window? | Required action |
| --- | --- | --- |
| Add an optional field | yes | `Option<T>` or `#[serde(default)]`; bump `WIRE_SCHEMA_VERSION` |
| Add a required field | no | new operation, or raise `MIN_WIRE_SCHEMA_VERSION` |
| Add an enum variant | conditional | add a catch-all `Unknown` that degrades safely, or raise the minimum |
| Rename a field | no | keep the old name; add the new one; migrate readers |
| Change a field type or meaning | no | add a new field; never retype in place |
| Remove a field | only after a minimum bump | keep deserializing and ignoring it until then |
| `#[serde(deny_unknown_fields)]` | banned on wire types | review and compatibility test |

Security-sensitive fields fail closed when absent. Examples: a permission or recovery
grant defaults to `None`, never to an implicit allow; a new size bound defaults to the
previous ceiling; a new destructive flag defaults to off.

Adding an enum variant is safe only when the reader can degrade:

- Error and capability enums expose `Unknown` and keep the connection usable.
- Subscription event bodies expose `Unknown`; a client that cannot interpret an event
  must treat it as a resync trigger, not as a silent skip.
- Command and query payloads do not grow variants to add operations. A new operation
  is a new `OperationName`; an old host refuses it structurally.

## Capabilities

`WireCapabilities` advertises the host's schema window and the operations it serves
at the negotiated schema. The existing `queries` / `commands` lists remain the
operation inventory. The current fields are:

- `wire_schema_min`, `wire_schema_max`
- `features`: non-operation capabilities such as `git`, `pty` or `file.watch`

The host filters the inventory through its operation registry and the negotiated
schema. The client gates UI affordances on the returned inventory instead of guessing
from its own build. Calling an absent operation still returns a structured
`Unsupported` error; the capability list only avoids offering a control that cannot
work.

## Operation registry (future)

`crates/wire` will own one registry entry per `OPERATION_*` name:

```text
OperationCapability {
    name,
    since:       wire schema that introduced it,
    removed:     optional wire schema that removed it,
    direction:   client_to_server | server_to_client,
}
```

The server dispatcher will consult the registry before decoding arguments. The client
will use the host's advertised list after bootstrap. The registry is not implemented
yet; today the capability lists and the dispatcher's closed match are the source of
truth.

## Verification

The current tests cover:

- the schema window bounds (`MIN`/`MAX` accepted, adjacent values refused);
- `WireEnvelope`, query, command, bootstrap and lifecycle request checks using the
  window rather than equality;
- `Hello`/`Ready` range validation, negotiation and structured refusal;
- capabilities round-tripping the current window and feature list.

Future work, when a second schema version is actually supported:

- canonical fixtures per supported version;
- a reader for the previous version, proving unknown fields and catch-all variants
  degrade;
- a schema dump that reviewers diff when `WIRE_SCHEMA_VERSION` changes;
- a test that `WIRE_SCHEMA_VERSION - MIN_WIRE_SCHEMA_VERSION <= 2`.

## Deployment order

Current release: both sides must speak 12. When `MAX` is raised to `N+1` while `MIN`
stays `N`, both orders must work:

- **Host first**: host serves `N..=N+1`; an `N` client negotiates `N`.
- **Client first**: client offers `N..=N+1`; an `N` host negotiates `N`.

Raising `MIN_WIRE_SCHEMA_VERSION` is a breaking release: it removes the previous
version from the window. Do it only after the deprecation window and after the
operation registry has dropped the removed operations.
