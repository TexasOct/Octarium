# TCP remote execution plan

## Start gate

Require accepted API/protocol children, completed platform/runtime/TLS/identity/lifetime decisions and this child's review. Use ephemeral certificates, data directories and isolated Pi fixtures for tests.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). Resolve runtime, TLS, platform, retention/shutdown and identity choices during planning before this child's implementation approval. T0-C codifies those choices against the accepted API/protocol before parallel consumers begin.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| T0-C | P3-G | I: common transport connection/channel/limits contracts, server/client public seams, TLS identity/setup and server artifact/readiness contract; manifest/facade registration | Compiling frozen seams and bounded contract-faithful doubles; concrete platform/retention/trust policy; downstream artifact/version/readiness interfaces agreed |
| T1-T | T0-C | TCP worker: octarium-transport tcp.rs/tcp subtree and transport-only tests | Real TLS/setup/framing/mux and authenticated bulk tickets; bounded queues, control scheduling, trust/auth rejection and parser/slow-peer cases |
| T1-S | T0-C | Server worker: octarium-server config/identity/connection/dispatcher/subscriptions/shutdown modules and server-only tests | Headless backend dispatch/drain, retained execution and containment/revisions, ready/version/capability replies, bounded shutdown verified using accepted transport doubles |
| T1-C | T0-C | Client worker: octarium-client backend/requests/events/reconnect modules and client-only tests | RemoteBackend implements API; scoped pending/outcome/replay/resync/cancel/error state and preserved edits verified using accepted transport/peer doubles |
| T2-I | T1-T, T1-S, T1-C | I: real transport assembly, server/client roots, desktop bootstrap/connection profiles and composed integration harness | Real TCP/TLS Pi and file operations, trust/auth-before-side-effect, reconnect/unknown outcomes, slow subscribers/bulk and shutdown; local desktop still works |
| T3-G | T2-I | I: full TCP/headless/native acceptance, server release artifact/readiness evidence and downstream contexts | All AC-T1-AC-T6; tested artifact layout/version/identity/readiness prerequisite accepted for Q0-C and S0-C |

T1-T, T1-S and T1-C run concurrently against T0-C's frozen interfaces. Server/client tests may use contract-faithful doubles so they do not wait for socket implementation. Doubles remain test infrastructure and cannot satisfy real transport or remote product acceptance. Production roots, manifests and shared connection/channel/identity definitions belong to I.

I integrates each ready result and runs its scoped gate before T2-I connects the actual server and client. T2-I waits for all branches and preserves the protocol's common recovery/containment assertions; T3-G collects the real isolated end-to-end and native evidence. Recovery, save revisions and outcome lookup are required in TCP before either later child starts.

A transport/public-seam change pauses all affected consumers. Roll back exact branch edits while preserving accepted local behavior and data. Publish a distributable server with the accepted platform/runtime expectations and stable readiness interface; a compile-only binary is insufficient. The later SSH review still owns deployment/signing/trust UX and active-upgrade decisions.

## Planned checks

```bash
cargo check -p octarium-server -p octarium-client -p octarium-transport --all-targets --locked
cargo test -p octarium-server -p octarium-client -p octarium-transport --all-targets --locked
cargo test --workspace --all-targets --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo tree -p octarium-server -e normal,build,dev
```

Use a bounded isolated end-to-end harness and assert application outcomes, not merely connected sockets. Roll back connection/profile/schema edits only within this child's captured baseline. Deployment to a real host remains a separate explicit action with a concrete installation preview.
