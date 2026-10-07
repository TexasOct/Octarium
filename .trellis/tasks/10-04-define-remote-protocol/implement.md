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
cargo test -p minipi-protocol --all-targets --locked
cargo check -p minipi-protocol --all-targets --locked
cargo fmt --all -- --check
cargo clippy -p minipi-protocol --all-targets --all-features --locked -- -D warnings
```

Add bounded decoder/property/fuzz cases where they exercise actual parser invariants; do not replace golden compatibility fixtures. This child does not run a remote server. Roll back the schema/mapping batch if compatibility fails and repeat review after material contract changes.
