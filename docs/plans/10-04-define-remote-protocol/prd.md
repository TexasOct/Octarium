# Define the remote application protocol

## Goal

Provide one explicit, evolvable application contract for authenticated remote Pi execution and file access across TCP/TLS and QUIC.

## Prerequisites

The service API from `10-04-extract-backend-capabilities` must be accepted. Protocol implementation is independent of network listeners and maps to those service operations.

## Requirements

- P1: Separate service/domain models from independently versioned network messages and structured errors.
- P2: Bound framing, handshakes, channels, requests, subscriptions and bulk-transfer resources.
- P3: Authenticate before execution/file operations, negotiate capabilities and reject incompatible peers.
- P4: Define operation identity, deduplication retention, outcome lookup and crash uncertainty without promising exactly-once tool effects.
- P5: Define epoch/sequence cursors, snapshot-to-subscription consistency, replay limits and explicit resync.
- P6: Define file revisions, contained paths, staged transfer commit, conflicts and interrupted/unknown save outcomes.
- P7: Keep stream cancellation, unsubscribe, disconnect, panel close and explicit stop distinct across both transports.

## Acceptance Criteria

- [ ] AC-P1: Golden fixtures and compatibility tests demonstrate version/unknown-field behavior and deterministic semantic mapping.
- [ ] AC-P2: Fragmented/coalesced input, malformed/oversized frames, invalid handshake order and exhausted limits fail predictably without unbounded allocation.
- [ ] AC-P3: Authentication/trust and authorization rejection precede any side effect.
- [ ] AC-P4: Replay, stale cursors, snapshot races, duplicate requests and unknown outcomes have executable contract tests.
- [ ] AC-P5: TCP and QUIC channel mappings express the same operations and ordering rules; no HTTP transport is required.

## Out of scope

- Implementing sockets, Pi execution, filesystem authority or SSH installation in the protocol crate.

## Decisions required before implementation review

Resolved for protocol v1 in [decisions.md](decisions.md): JSON payloads without
code generation (D1), version window `1` with ALPN `octarium/1` (D2), framing and
lane bounds (D3), the limits table (D4), request identity/dedup/unknown outcomes
(D5), epoch cursors and replay (D6), file revisions and staging (D7), transport
authentication profiles (D8) and disconnect lifetime (D9). Protobuf was not
selected. Delta events, the permission request pair and bulk transfer remain open
and are listed at the end of that page.
