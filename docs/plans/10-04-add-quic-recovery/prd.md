# Add QUIC and remote recovery

## Goal

Deliver QUIC with the same remote Pi/file semantics as accepted TCP/TLS and prove cross-transport recovery and resource behavior.

## Prerequisites

`10-04-implement-remote-tcp-host` must pass acceptance, including baseline recovery. Refresh protocol/TLS identity and channel contracts before reviewing this child.

## Requirements

- Q1: Map the accepted protocol to QUIC native streams with integrated TLS 1.3 and unchanged application authorization.
- Q2: Preserve command/event/file outcomes and application ordering without assuming order across streams.
- Q3: Bound stream counts, queues and transfers; isolate responsive control from bulk/slow subscribers.
- Q4: Validate replay/resync, server epochs, duplicate/outcome tracking, interrupted transfers and shutdown on both transports.
- Q5: Make transport selection/fallback explicit; certificate/auth/protocol failures cannot trigger validation bypass.

## Acceptance Criteria

- [ ] AC-Q1: The common conformance suite passes for TCP/TLS and QUIC.
- [ ] AC-Q2: Stream cancellation is distinct from stop, and disconnect/reconnect/server-restart tests recover or accurately report unknown/resync states.
- [ ] AC-Q3: Limits/backpressure and bulk contention preserve responsiveness under the agreed budgets.
- [ ] AC-Q4: UDP unavailability permits configured TCP fallback; identity/auth/protocol failures remain visible.
- [ ] AC-Q5: Local mode and remote desktop regression checks retain prior behavior.

## Out of scope

- Native UDP-over-SSH tunneling, application 0-RTT side effects, new business operations and collaborative editing.

## Decisions required before implementation review

Choose the current QUIC implementation, stream/flow-control budgets, platform matrix and explicit fallback policy. Reuse the accepted protocol's retention/file/identity rules rather than redefine them here.
