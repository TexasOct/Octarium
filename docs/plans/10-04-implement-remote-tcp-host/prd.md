# Implement the TCP TLS remote Pi host

## Goal

Let the desktop run Pi and access contained files on an authenticated remote host through the accepted service and TCP/TLS protocol, while local mode remains available.

## Prerequisites

Both `10-04-extract-backend-capabilities` and `10-04-define-remote-protocol` must pass acceptance. Refresh this plan against their API, identity and wire contracts before implementation review.

## Requirements

- T1: Build a headless server that owns Pi execution and contained host-file authority without GPUI.
- T2: Provide authenticated TCP + TLS connections, framed control/events and independently bound bulk transfers under protocol limits.
- T3: Implement RemoteBackend against the same desktop service interface as LocalBackend.
- T4: Preserve client drafts/layout and stable backend-scoped identities across disconnect and reconnect.
- T5: Implement baseline replay/resync, request outcome lookup and version-checked file saves before enabling remote use.
- T6: Keep explicit stop distinct from disconnect/cancel/unsubscribe and surface actionable trust/auth/backend errors.

## Acceptance Criteria

- [ ] AC-T1: A GPUI-free server build passes its tests and handles remote Pi history, prompt/output, model/thinking and explicit stop.
- [ ] AC-T2: Invalid certificate/identity/authentication and unauthorized paths produce rejection before side effects.
- [ ] AC-T3: File read/save/conflict and bulk interruption cases preserve contained authority and report accurate outcomes.
- [ ] AC-T4: Disconnect does not silently stop execution; reconnect recovers state or reports resync/unknown outcome under the accepted policy.
- [ ] AC-T5: Bounded queue/backpressure/shutdown tests pass, with responsive control under bulk transfer and slow subscribers.
- [ ] AC-T6: Local desktop regression and remote native interaction checks have evidence.

## Out of scope

- QUIC implementation, automatic SSH installation, multi-user collaboration and HTTP communication.

## Decisions required before implementation review

Select the runtime/TLS implementation from current authoritative package docs; settle server platform support, retention/shutdown policy and exact trust/credential handling using the accepted protocol. No production host contact is authorized by these planning artifacts.
