# QUIC-direct remote execution plan

The executable work split for parallel subagents is in
[tasks/00-index.md](tasks/00-index.md). This file keeps the phase history and
work-package labels; the task documents own exclusive write scope and acceptance.

| Work package | Task document |
| --- | --- |
| `W0-S`, `W0-P` | [01](tasks/01-protocol-contract.md) |
| `Q0-D`, `Q1-T` | [02](tasks/02-quic-transport.md) |
| `S0-D`, `S1-I`, `S2-E` | [03](tasks/03-first-init-ssh.md) |
| `Q2-M`, `Q4-O` | [04](tasks/04-paired-admin.md) |
| `Q1-C`, `Q2-S` | [05](tasks/05-daemon-server.md) |
| `Q2-L`, `Q3-R` | [06](tasks/06-client-link.md) |
| `Q3-B` | [05](tasks/05-daemon-server.md) + [06](tasks/06-client-link.md) |
| lifecycle handoff | [07](tasks/07-task-host-hot-update.md) |
| `Q5-N` | [08](tasks/08-acceptance.md) |

## Progress

2026-11-10: lifecycle design updated (docs only). SSH is now first-initialization
only; after that, management and upgrades use a paired management QUIC endpoint on
the resident, business-blind supervisor. The supervisor starts a task host that
keeps PTY/agent children alive across daemon generations; the client reacquires
business leases after the epoch changes. This plan consumes that contract from
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff)
and must not implement a second process supervisor or client-side spawn path. No
source code changed for this update.

2026-11-10: the schema-window foundation is implemented. `crates/protocol` carries
`wire_schema_min`/`wire_schema_max` and negotiates them; `crates/transport` stores the
negotiated value in `Session`; `crates/wire` checks the window and advertises it in
`WireCapabilities`; client and daemon request checks use the window. The current
window is `8..=8`.

The first QUIC slice is also implemented in `crates/octarium-quic`: endpoint
configuration, self-signed P-256 server identity, SPKI pinning, optional client
authentication, CSR issuance, TLS exporter access and framed lanes implementing
`Transport`. The existing protocol handshake, Ping/Pong, a 256 KiB frame and
independent request/subscription streams pass over loopback with mutual TLS; control
stays responsive while a request stream is open, and anonymous enrollment connections
are accepted.

`octarium-bootstrap` now groups the local socket/token profile with the remote
host/pin profile. Remote enrollment, client credential references and the QUIC link
composition still need to be wired there. Business dispatch, bulk policy, recovery,
the server/client applications, first SSH initialization and paired management remain
open.

## Start gate

Require an accepted design review for production rollout, a pinned QUIC/TLS
implementation, and reviewed first-initialization and paired-management decisions:
artifact signing and trust root, remote paths, service manager, management
endpoint/firewall, admin credential recovery and active-session upgrade policy.
Code work against the frozen interfaces in [contracts.md](contracts.md) may start
with mocks and fixtures. This document does not authorize installation, artifact
activation or real-host contact.

The wire-schema phase can start immediately. QUIC transport, first-initialization
and paired-management code can proceed against the frozen interfaces; production
rollout still waits for the design review and the decisions above.

## Frozen boundary and agent autonomy

The shared protocol, public types and cross-task coupling are frozen in
[contracts.md](contracts.md). This is a planning freeze: a task may implement
against the frozen surface with mocks and fixtures before upstream code exists. It
does not authorize real-host contact, artifact activation or production
installation; the start gate above still applies to those actions.

Internal module layout, algorithms, test organization, implementation order and
time estimates are agent-owned. Each task has at least 30% internal slack and each
wave has an integration buffer. A change to a frozen item requires an
integration-owner-approved contract change; no parallel types or second protocol.

The wave gates are in [contracts.md](contracts.md#9-time-and-agent-autonomy) and
[tasks/00-index.md](tasks/00-index.md#frozen-boundary-and-agent-autonomy).

Lifecycle dependency: `S1-I`, `Q2-M` and `Q4-O` consume the host supervisor, task
host and generation handoff contract in
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).
They must not add a second restart owner, a client-side daemon spawn path or a
business operation that lets the supervisor inspect sessions. A remote upgrade is
not accepted until a live PTY/agent task survives the daemon swap, the client
reconnects and reacquires control, and the same update works with SSH disabled after
first initialization.

## Work packages

| ID | Depends on | Write scope | Gate |
| --- | --- | --- | --- |
| W0-S | [contracts.md](contracts.md) §2 | `crates/wire` schema window, capabilities, operation registry, fixtures; `crates/protocol` handshake range fields | Window-bound and negotiation tests pass; Unix path unchanged; exact-match test replaced by window tests |
| W0-P | W0-S | `crates/protocol` optional refusal detail, frame/stream class documentation; no frame-kind change | Schema mismatch carries structured detail and a readable message; no legacy default is claimed |
| Q0-D | [contracts.md](contracts.md) §6 | Dependency spike for the selected `quinn 0.11.12` + `rustls 0.23.45` (ring) + `tokio 1.53.1`; verify SPKI verifier, optional client auth, exporter, stream control and 0-RTT absence; no production source | The checklist in [quic-selection.md](quic-selection.md) passes; versions and advisories are revalidated |
| Q1-C | [contracts.md](contracts.md) §2, W0-P | `apps/octarium-server` skeleton: `init`, `identity show --json`, `status --json`, `run`; packaging artifact and systemd template | A built server initializes identity, prints SPKI, starts and answers readiness; the artifact has a manifest |
| Q1-T | Q0-D, W0-P | `crates/octarium-quic` endpoint, identity, TLS verifiers, enrollment primitives, `QuicStream` implementing `Transport`; workspace manifest | Loopback handshake, Ping/Pong and a 256 KiB frame pass; the verifier rejects a different SPKI; optional/mTLS and TLS exporter pass |
| S0-D | production inputs | First-initialization and paired-management decisions: artifact signing/trust root, remote paths, service manager, admin endpoint/firewall, recovery and active-session policy | Reviewed decisions; no guessed trust root or service manager |
| S1-I | S0-D, Q1-C | `crates/octarium-ssh` profile, probe, first install, initial admin enrollment, rollback and fixed helpers; isolated-host tests | First contact, changed-key stop, probe, artifact verification, stage/activate, interrupted-install rollback and admin enrollment pass |
| S2-E | S1-I, Q1-T, Q1-C | Business pairing-code enrollment in `ipc/enroll.rs`; first-init business/management CSR enrollment; keychain storage | A business client enrolls with a pairing code; first init enrolls the administrator; wrong, expired and revoked credentials fail; roles stay distinct |
| Q1-H | Q0-D, W0-S | Shared conformance fixtures for schema negotiation, trust failures and stream reset; provider seam | Fixtures run on Unix and QUIC; failures keep their original outcome |
| Q2-L | W0-S, W0-P | `apps/octarium-client/src/ipc/link.rs`, `quic.rs`; `RemoteBackend` consumes `BackendLink` | Request/subscription calls work over QUIC; Unix link regression passes |
| Q2-S | Q1-T, Q1-C, W0-S | `apps/octarium-server` acceptor, control handler, dispatcher, request handler, subscription handler | Real QUIC server serves bootstrap, one request and one subscription; capability gate refuses an absent operation |
| Q2-M | Q1-T, S1-I, S0-D | `apps/octarium-supervisor` paired management QUIC endpoint: separate port/ALPN, management mTLS, status/stage/activate/rollback/pair/renew/revoke, artifact upload limits | With SSH disabled after initialization, status/update/rollback and admin pairing work; business certs and business operations are refused; 0-RTT is absent |
| Q3-R | Q2-L, Q2-S | Recovery: reconnect, resubscribe, outcome lookup, epoch change, shutdown | Disconnect/restart matrix passes; unknown never becomes success |
| Q3-B | Q2-L, Q2-S | Bulk streams, chunk budgets, stream exhaustion, slow readers | Control stays responsive under bulk and many subscriptions; excess streams are `OVERLOADED` |
| Q4-O | Q2-S, Q2-M, S1-I | Admin commands (`client list/revoke`, `admin list/revoke`, `identity rotate`, `client renew`), client `doctor`, systemd/operator docs | First init, auto-pair, update, rollback, enroll, revoke, rotate and diagnose work with documented commands; diagnostics distinguish SSH-first-init, management pairing, reachability, trust and schema failures |
| Q5-N | Q3-R, Q3-B, Q4-O | Native and platform evidence; operator docs; plan-index supersession notes | AC1-AC10 recorded with limitations; no unverified platform claimed |

`Q1-C`, `Q1-T` and `S1-I` may run in parallel once their frozen inputs are
available; mocks and fixtures are allowed for upstream code that is not landed.
`Q2-L`, `Q2-S` and `Q2-M` may run in parallel once the planning surface in
[contracts.md](contracts.md) is frozen. Shared manifest, lockfile and facade edits
are serialized by the integration owner.

`S0-D` gates production rollout and real-host installation, not code work against
the frozen interfaces. `S1-I` may use an injected artifact/trust-root adapter while
the production inputs are confirmed.

## Phase detail

### Phase 0 — schema foundation

- Add `MIN_WIRE_SCHEMA_VERSION`, a schema range type, negotiation and window checks.
- Extend `Hello`/`Ready` with the required range fields; the current release is 8.
- Add the optional structured refusal detail; keep the old reason and message.
- Extend `WireCapabilities` with the schema window and `features`; keep existing
  `queries`/`commands` as the operation inventory.
- Add the operation registry and the one-entry-per-operation test.
- Add window-bound and negotiation tests. Multi-version fixtures are deferred until a
  second schema is actually supported.

Exit: the existing Unix daemon/client tests pass; the current schema 8 completes
bootstrap and a request; schema 7 and 9 requests are refused before dispatch; the
handshake negotiates a common range when a test-only `8..=9` window is offered.

### Phase 1 — transport identity, first initialization and paired management

- Create `octarium-quic`; keep `octarium-transport` free of async/QUIC dependencies.
- Bind a server endpoint; connect with the pinned SPKI and stable business ALPN.
- Set `ServerConfig::migration(false)`; a path change reconnects and resyncs.
- Implement optional client authentication and the enrollment-first gate.
- Implement the business pairing proof and the first-init business/admin CSR
  enrollment path.
- Implement `QuicStream` as a `Transport` over one bidirectional stream; reuse the
  protocol codec and the extracted handshake state machine.
- Add the server skeleton: `init`, identity/readiness output, `run`, the artifact
  manifest and the systemd template.
- Add `octarium-ssh`: host-key verification, probe, verified first-install artifact
  staging, initial admin enrollment, atomic activation and rollback. No tunnel and no
  agent forwarding.
- Add the supervisor's paired management endpoint on a separate port/ALPN with
  management mTLS, deployment-only operations and bounded artifact upload.
- Disable 0-RTT and datagrams in configuration.

Exit: an isolated host is initialized over verified SSH; the client pins the host
SPKI, the initial administrator is enrolled, and the manager can connect to the
management endpoint. With SSH disabled, the client auto-pairs over management QUIC,
stages and activates an update, and completes `Hello`/`Ready`, one request and one
event over business QUIC. A business pairing code still enrolls a business client but
is refused by the management endpoint. Wrong host key, wrong SPKI, wrong/reused code,
expired certificate, wrong role and missing client certificate are refused. An
interrupted first install restores the previous binary. A packet-capture check
confirms no 0-RTT application data.

### Phase 2 — streams and client link

- Add the control/request/subscription routing on the server.
- Add `BackendLink` and `QuicLink`; keep `RemoteClient` for Unix.
- Add per-connection in-flight and subscription permits.
- Add the dispatcher schema/capability gate and the workspace grant checks.
- Add stream first-frame validation and close/reset code mapping.

Exit: the conformance suite runs over Unix and QUIC; request/subscription ordering,
cancel, unsubscribe and capability refusal pass; the Unix local path is unchanged.

### Phase 3 — recovery, bulk and limits

- Add reconnect supervision, resubscribe-from-cursor and outcome lookup.
- Add bulk on request streams with the existing chunk frames and budgets.
- Add slow-subscriber resync and stream reset policy.
- Add stream exhaustion, oversize frame and truncated header cases.
- Add epoch-change and graceful-shutdown behavior.

Exit: AC4-AC6 pass; no reset is reported as success; control remains responsive while
a large transfer and two slow subscriptions are active.

### Phase 4 — operations and diagnostics

- Add `octarium-server client list/revoke`, `identity rotate` and `client renew`.
- Add `octarium-supervisor admin list/revoke`, management pairing/renew and the
  break-glass recovery documentation.
- Add `octarium-client doctor` with the bounded QUIC diagnostic sequence for business
  and management endpoints.
- Add first-initialization diagnostics for host key, authentication, probe, artifact,
  activation, rollback, readiness and admin enrollment.
- Add the systemd/service-manager documentation, firewall guidance and the paired
  update/rollback runbook.

Exit: an operator can initialize once over SSH, then auto-pair, update, roll back,
enroll, revoke and rotate without SSH; diagnostics distinguish first-init, management
pairing, DNS, UDP, TLS, SPKI, certificate, schema and capability failures.

### Phase 5 — native acceptance

- macOS client against a Linux host over LAN and WAN.
- Wi-Fi change, sleep/wake, firewall/UDP-blocked failure.
- Large file transfer, two concurrent subscriptions, host restart.
- Paired update/rollback with an active session, with SSH disabled after
  initialization.
- Record limitations and any platform not exercised.

Exit: AC1-AC10 have evidence; the plan index marks the TCP transport, SSH tunnel and
SSH-for-every-upgrade scope superseded without deleting historical records. The SSH
first-initialization requirements remain active.

## Checks

Inner loop, scoped to the touched packages:

```sh
cargo ck -p octarium-wire
cargo ck -p octarium-protocol
cargo ck -p octarium-quic
cargo ck -p octarium-ssh
cargo ck -p octarium-server
cargo ck -p octarium-client
cargo ckt -p octarium-wire
cargo ckt -p octarium-ssh
cargo nextest run -p octarium-wire --lib
cargo nextest run -p octarium-protocol --lib
cargo nextest run -p octarium-quic --lib
cargo nextest run -p octarium-ssh --lib
```

Before hand-off, run the workspace validation from the root `README.md`, including
strict Clippy and formatting. Native and isolated-host evidence is separate from unit
tests and must name the client platform, host platform, network path and date.

## Stop conditions

- The pinned QUIC stack cannot express optional client authentication or TLS exporter
  material. Do not weaken enrollment to a bearer token. Ship the SSH-assisted path
  first and defer the pairing path with a recorded scope change.
- A platform cannot provide a protected client key store. Do not silently store a
  private key in project data.
- The wire window cannot be implemented without breaking the existing Unix client.
  Stop and revise the schema contract before touching QUIC.
- The SSH host key changed or first-contact trust was not confirmed. Stop; do not
  retry with host verification disabled.
- The artifact signature or manifest does not verify. Stop; do not activate it.
- UDP reachability cannot be made diagnosable on the target platform. Do not add a
  hidden SSH tunnel or other fallback; record the limitation and revisit the transport
  decision.
