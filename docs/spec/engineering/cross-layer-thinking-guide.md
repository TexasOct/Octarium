# Cross-layer data flow

[Engineering contracts and guides](README.md) · [Spec index](../README.md)

When a change crosses package or runtime boundaries, trace the producer,
transport, stored state, projection, and UI consumer. Record the input/output
types and error handling at each affected boundary.

Decode external payloads at their entry point into shared typed values. Consumers
should use those values rather than independently casting raw fields. Keep event
identity, ordering, and version assignment with the canonical writer; derived
state should retain that identity instead of inventing a separate cursor.

Verify empty, invalid, and missing values, failure propagation, and round trips
through persistence when they are relevant to the change. For event projections,
check that restored history and live updates produce consistent state. Async
changes also need checks for stale results, cancellation, and ownership changes.

Document a flow when its boundaries or invariants are difficult to recover from
the code. Keep the document close to the contract it explains.
