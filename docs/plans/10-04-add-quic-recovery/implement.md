# QUIC and recovery execution plan

## Start gate

Require accepted TCP/server/client child and finalized QUIC/flow/fallback decisions. Preserve accepted protocol semantics and common test fixtures.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). Q0-C and S0-C both require full TCP acceptance. Each child also requires its own decision review/implementation approval; a runnable TCP server does not settle QUIC library/fallback or SSH deployment choices.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| Q0-C | T3-G | I: accepted QUIC stream adapter/selection/fallback seam, library/platform/budget choices and common harness provider interface | Reviewed stream/flow limits and reachability fallback; shared TLS/application identity, protocol and no-early-data rules fixed |
| Q1-T | Q0-C | QUIC worker: octarium-transport quic.rs/quic subtree and adapter-specific tests | Endpoint/stream mapping, limits, integrated TLS/ALPN/auth and disabled application early data; reset/ordering/control-vs-bulk cases |
| Q1-H | Q0-C | Conformance worker: transport conformance/recovery tests and dedicated fault fixtures | Accepted TCP scenarios retained; parameterized QUIC provider cases for epochs/cursors/outcomes/revisions/cancel/stop, UDP blockage and stream exhaustion; TCP branch executes |
| Q2-I | Q1-T, Q1-H | I: transport facade registration, server acceptor, client reconnect/selection and desktop transport profile wiring | Real QUIC provider runs harness; configured TCP fallback works only for reachability; identity/auth/protocol rejection stays visible |
| Q3-G | Q2-I | I: both-transport/native/platform acceptance and child evidence | All AC-Q1-AC-Q5, same operations/recovery semantics and local regressions; accepted QUIC prerequisite for F0-G |

Q1-T and Q1-H run together after the provider seam freezes. Q1-H develops the harness using accepted interface fixtures and executes its TCP baseline while Q1-T builds the adapter; real QUIC acceptance waits for Q2-I. Test scenarios implement agreed behavior and never weaken protocol limits/recovery to fit one adapter.

This branch can overlap SSH S1/S2 work because those workers write octarium-ssh only. I serializes Cargo/lock/common facade changes and Q2-I/S3-I profile registrations. QUIC workers do not edit SSH credential/profile/bootstrap internals; SSH workers do not edit server acceptor/client reconnect or QUIC modules. After either integration changes common inputs, rerun affected checks on the composed snapshot.

QUIC failure blocks Q3-G/F0-G, while independently verified SSH TCP tunnel work can continue. Restoring task-owned QUIC/fallback edits preserves accepted TCP behavior and never rolls back SSH data/install activation. Combined SSH setup followed by direct QUIC belongs to F0-G after S4-G.

## Planned checks

```bash
cargo test -p octarium-protocol -p octarium-transport -p octarium-client -p octarium-server --all-targets --locked
cargo check --workspace --all-targets --locked
cargo test --workspace --all-targets --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

Fault-injection tests use isolated hosts/data and bounded deadlines. Keep failed/unknown outcomes as evidence rather than removing assertions. Restore only this child's transport/fallback edits if conformance fails; do not weaken the accepted protocol to make one transport pass.
