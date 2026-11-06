# Protocol execution plan

## Start gate

Require accepted backend API, complete all PRD decisions and obtain this child's implementation review. Refresh upstream API paths and contexts.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). Resolve the named choices during planning before this child's implementation approval. P0-C codifies the reviewed decisions; parallel consumers use that concrete contract.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| P0-C | B5-G | I: protocol envelope/version/setup/common identities, encoding/codegen and public schema registration; contract decisions | Frozen API-to-wire map, auth/enrollment, numeric limits/timeouts, compatibility, retention/crash and file revision rules; TCP/QUIC channel map agreed |
| P1-S | P0-C | Session schema worker: session command/event/snapshot/outcome DTOs and session-only golden/scenario fixtures | Stable operation IDs, accepted/completed/unknown outcomes, bounded dedup/replay, epoch/resync, handoff barrier and cancel/stop cases |
| P1-F | P0-C | File schema worker: file/workspace DTOs and file-only golden/scenario fixtures | Contained references, expected revisions, scoped staging/data tickets, conflict/expiry/cancel/unknown-commit semantics |
| P1-C | P0-C | Codec worker: frame.rs/codec.rs and codec-only parser/property tests | Fragmented/coalesced, malformed/oversize/truncated frames, bounded allocation and accepted unknown-field/version behavior |
| P2-I | P1-S, P1-F, P1-C | I: mapping.rs/public facades, codegen assembly if selected, control fixtures and aggregate compatibility/conformance harness | Joined messages map deterministically to API; setup order/auth-before-side-effect and both transport mappings pass all common scenarios |
| P3-G | P2-I | I: complete protocol acceptance, independent review and downstream context updates | All AC-P1-AC-P5 and concrete protocol design; accepted fixture set before T0-C |

P1-S, P1-F and P1-C run concurrently after the envelope and policies freeze. If Protobuf is adopted, workers own separate sessions.proto and files.proto/workspace.proto; I owns control.proto and all common imports/build/codegen registration. With another encoding, preserve the same DTO file ownership. Feature fixtures use separate directories; the shared golden index and common harness belong to P2-I.

P1 workers propose bounded test vectors within accepted limits and cannot choose new retention, trust or schema policy. Each checks its scoped messages/code against an immutable P0-C seam. I integrates ready branch registrations individually. P2-I waits for all three because mapping and compatibility consume all results. A changed envelope/policy pauses every affected branch and requires fixture/review refresh; schema rollback restores exact package-owned changes.

## Planned checks

```bash
cargo test -p octarium-protocol --all-targets --locked
cargo check -p octarium-protocol --all-targets --locked
cargo fmt --all -- --check
cargo clippy -p octarium-protocol --all-targets --all-features --locked -- -D warnings
```

Add bounded decoder/property/fuzz cases where they exercise actual parser invariants; do not replace golden compatibility fixtures. This child does not run a remote server. Roll back the schema/mapping batch if compatibility fails and repeat review after material contract changes.

## Progress

| Work package | State |
| --- | --- |
| P0-C | Decisions recorded in [decisions.md](decisions.md). Envelope implemented in [crates/protocol](../../../crates/protocol/README.md): version/ALPN, 12-byte header, bounded codec, limit negotiation, the `Hello`/`Ready`/`Refuse` handshake and the operation envelope (`RequestId`, `OperationName`, `Outcome`, `OperationResult`, `CancelRequest`), with 27 unit tests |
| P1-C | Frame and codec invariants covered by the envelope tests; fragmented/coalesced streams stay a transport concern in [crates/transport](../../../crates/transport/README.md), whose bounded memory duplex exercises `connect`/`accept` |
| P2-C (client half) | Connection layer in [apps/octarium-client](../../../apps/octarium-client/README.md): `Connection::open` over the `connect_with` handshake, typed send/receive bounded by the negotiated limits, 4 duplex tests (round trip, local oversize refusal with the lane open, server refusal, typed payload) |
| P1-S, P1-F, P2-I, P3-G | Not started: session and file DTOs, golden fixtures, the API-to-wire mapping and the TCP/QUIC channel maps |

AC-P1 through AC-P5 stay open. The envelope alone is not an accepted protocol:
acceptance needs operation DTOs, mapping fixtures and the transport channel maps
this child's gate names.
