# QUIC-direct remote decisions

- Status: proposed for review; changing a decision here is a design change.
- Planning freeze: the protocol and cross-task coupling derived from these
  decisions are fixed in [contracts.md](contracts.md). This file remains the
  rationale; a change to a frozen interface follows
  [contracts.md](contracts.md#8-change-control). Product and operations choices in
  [prd.md](prd.md#decisions-required-before-production-rollout) remain production
  inputs.
- Scope: the remote data plane, first-time initialization, paired management,
  enrollment, stream mapping, wire-schema evolution and recovery. Local Unix mode is
  unchanged.

## D1. QUIC is the only remote transport; SSH is first-initialization only

**Decision.** Remote business and management connections use QUIC v1 (RFC 9000) with
TLS 1.3. SSH performs first initialization only: install artifacts, establish host
identity, start the supervisor and enroll the initial administrator. After that,
management and upgrades use a paired management QUIC channel. SSH never carries
application traffic, is not the normal update path and has no tunnel or TCP/TLS
fallback in v1. Local mode keeps the Unix-domain socket.

**Rationale.** One remote transport keeps identity, stream mapping, recovery and
conformance in one place. SSH is retained where it is uniquely strong (verified first
contact and installation) and removed from the normal lifecycle where it would make
every update depend on SSH availability. Ordinary SSH forwarding cannot carry UDP, so
an "SSH + QUIC" combination would still need a direct QUIC path; maintaining both a
tunnel and a direct path multiplies the deployment and test surface without improving
the application contract.

**Consequence.** Business and management UDP reachability become product
requirements. Blocked UDP is an explicit diagnostic, not a silent fallback. The first
SSH flow enrolls the initial administrator; later management auto-pairs over QUIC.
`BackendLink` and the `Transport` trait stay transport-agnostic so a later plan can
add TCP/TLS without changing the wire contract.

## D2. Stable ALPN, application-level version negotiation

**Decision.** The business ALPN is the stable identifier `octarium`. The management
endpoint uses a separate stable ALPN, `octarium-admin/1`, on its own UDP port. Protocol
and wire versions are negotiated in `Hello`/`Ready` on the business connection. A
version mismatch is a structured `Refuse` frame where possible, not an opaque TLS
alert.

**Rationale.** ALPN is a connection gate, not a compatibility mechanism. A versioned
ALPN makes every incompatible change fail at TLS, where the client cannot receive
the supported range or a useful message. A stable ALPN lets an old client connect
far enough to be refused with a reason.

**Consequence.** A peer that cannot speak the application handshake still fails at
TLS; that is expected. The protocol window remains `MIN_PROTOCOL_VERSION..=
PROTOCOL_VERSION`; a new frame kind raises the minimum only when old peers cannot
safely ignore it. Management versioning is independent of the business wire schema
and uses explicit management capability discovery.

## D3. Business pairing code, first-init admin enrollment, pinned SPKI and mTLS

**Decision.** The host identity is pinned by SPKI. The baseline **business** enrollment
path is a short-lived, single-use pairing code with a TLS exporter proof. The first
verified SSH initialization enrolls the initial **management** administrator, and may
optionally enroll the business client credentials through structured stdin. After
initialization, administrators pair over the management channel; a business pairing
code never grants management authority. Normal business and management connections use
mutual TLS with distinct roles. The client stores keys in the macOS Keychain (or the
documented fallback).

**Rationale.** The business pairing code works for any client and keeps business
enrollment independent of SSH availability. First SSH is the right place to establish
management trust because it is the only verified remote execution channel. Keeping
management and business certificates distinct prevents a shared or leaked business
credential from becoming host administration authority. mTLS makes authority belong to
a revocable client identity instead of a bearer token copied into every `Hello`.

**Consequence.** Business and management paths share certificate machinery but not
roles or revocation lists. The business pairing path does not need SSH; first SSH
enrolls the initial admin; later admins use a one-time management pairing code. Lost
or expired business credentials require a new pairing code; lost or expired management
credentials require the explicit break-glass first-initialization/recovery flow. A
changed host key requires explicit re-trust; there is no silent TOFU update. Pairing
codes are sensitive until used and must never be logged.

## D4. One stream per request, subscription and bulk transfer

**Decision.** The control stream carries handshake, keepalive, cancellation, outcome
lookup and renewal. Each request opens a bidirectional stream; each subscription
opens a bidirectional stream; bulk transfers reuse the request stream with the
existing chunk frames. The server does not initiate streams in v1.

**Rationale.** This maps the existing logical lanes and operation envelope directly
to QUIC's ordering and flow-control unit. It removes cross-lane head-of-line
blocking without inventing a second multiplexer. Reusing the request path for bulk
avoids a new frame kind and keeps one request/result contract.

**Consequence.** There is no cross-stream order; results correlate by request ID and
events carry cursors. A slow subscription or bulk transfer can be reset without
affecting control or execution. `ChannelId` becomes a frame-size class on QUIC, not
a stream identity.

## D5. Wire schema window, not exact match

**Decision.** `Hello`/`Ready` negotiate a `WIRE_SCHEMA_VERSION` window. Requests
carry a schema inside the negotiated window; results use the request's schema;
events use the subscription's schema. Additive fields are optional and ignored by
readers at the negotiated schema. The current release is `8..=8`; no schema 7
compatibility is claimed.

**Rationale.** An exact-match check makes every additive field a lockstep release,
which is the opposite of decoupling. A window with explicit rules lets either side
ship first while keeping "unknown" distinguishable from "supported".

**Consequence.** `MIN_WIRE_SCHEMA_VERSION` and `WIRE_SCHEMA_VERSION` move
independently. Raising the maximum opens a compatibility window; raising the minimum
is a breaking release and requires a deprecation window. `deny_unknown_fields` is
banned on wire types. Security-sensitive new fields fail closed when absent.

## D6. Capabilities are the operation inventory

**Decision.** `WireCapabilities` advertises the schema window, the operations served
at the negotiated schema and non-operation `features`. The host filters the
inventory through one operation registry. The client gates UI on the returned
inventory; an absent operation is still refused structurally if called.

**Rationale.** A client build cannot know which optional host features exist. An
inventory makes the difference visible before the user triggers a command and keeps
the refusal path honest when a control is invoked anyway.

**Consequence.** Every public `OPERATION_*` name needs a registry entry. The registry
is the source of truth for `since`/`removed`; tests enforce one entry per operation.
Capability lists are additive and must remain small enough for bootstrap.

## D7. Application limits stay authoritative over QUIC flow control

**Decision.** The negotiated `Limits` remain the policy for frame sizes, in-flight
requests, subscriptions, backlog and retention. QUIC transport parameters are fixed
deployment backstops set before the application handshake. Excess streams are
refused with `OVERLOADED`.

**Rationale.** QUIC flow control protects the connection; it knows nothing about
workspace authority, request history or subscription semantics. Deriving policy from
a transport window would make the contract depend on the QUIC implementation.

**Consequence.** The QUIC stream budget must be at least the application budget plus
headroom. Changing application limits does not require reconnecting; changing QUIC
transport parameters does.

## D8. Resets mean unknown; reconnection uses cursors and outcomes

**Decision.** A stream reset or truncation before a result is an unknown outcome,
resolved through `request.outcome`. A lost connection is recovered by re-handshaking
and resubscribing from the last applied cursor. A host epoch change invalidates
retained outcomes and forces a resync. Close codes are diagnostics only.

**Rationale.** QUIC can tell the client that a stream ended, not whether a side
effect happened. The existing D5/D6 contract already models that distinction
honestly; QUIC must not flatten it into a transport error.

**Consequence.** Side-effecting commands are never auto-retried after an unknown
result. The UI must surface unknown separately from failed. Graceful shutdown keeps
the retained outcome path available until the shutdown deadline.

## D9. Crypto and credential choices

**Decision.** Use ECDSA P-256 with SHA-256 for host, business-client and
management-client certificates, HMAC-SHA256 for the pairing proof and SHA-256 for the
SPKI pin. The host stores its private keys as `0600` files; the client stores its
private keys in the macOS Keychain. Business and management certificates carry
distinct roles and allowlists, are valid for 90 days and renew at two thirds of their
lifetime.

**Rationale.** P-256 is broadly supported by TLS stacks and certificate tooling and
avoids Ed25519 edge cases in client-certificate verification. The keychain removes
private keys from project data and logs. A bounded client lifetime limits the damage
of a stolen key and gives revocation a natural upper bound. Separate roles prevent a
business credential from being replayed against the management endpoint.

**Consequence.** The host needs a client CA, role validation and renewal operations
for both planes. An expired business client re-enrolls with a pairing code; an expired
management client requires the break-glass recovery flow. A future platform without a
suitable key store needs an explicit fallback decision, not an implicit plaintext
file.

## D10. SSH is the first-initialization channel; no tunnel

**Decision.** Install and bootstrap the host over the system OpenSSH client only for
first initialization. Verify the host key, probe before transfer, verify a signed
artifact, stage under the remote user, activate atomically, start the supervisor,
enroll the initial administrator, keep data/config/log paths separate from binaries
and retain a rollback path. Use fixed helper commands with structured stdin. After
initialization, upgrades use the paired management QUIC channel. Do not port forward,
tunnel application traffic or treat SSH as a fallback transport.

**Rationale.** First contact needs a verified remote execution channel; SSH is the
right tool for that job and is already trusted by the user. Normal management and
updates should not depend on SSH availability, portability or host configuration.
Tunneling, by contrast, duplicates the QUIC data path and cannot carry UDP; keeping it
would multiply the identity, transport and test surface.

**Consequence.** First-run setup requires SSH access. After initialization, a client
without SSH can still manage and upgrade if it holds a paired management credential;
a client with only a business pairing code can use the daemon but cannot initialize or
administer the host. A failed first install is repaired by rerunning the verified
flow; a failed paired update is recovered from the supervisor journal and store
preconditions. Packaging, artifact signing and a service-manager story are prerequisites
for a useful release.

## D11. SSH invocation safety

**Decision.** Use the installed OpenSSH client and the user's existing profile and
jump configuration. The local agent may authenticate; it is never forwarded. First
contact requires an explicit trust decision; a changed host key stops the flow. Never
use `StrictHostKeyChecking=no`, never forward the agent, never read or copy a private
key, and never interpolate user paths, names or tokens into remote shell text. Use
fixed helpers and structured stdin only for the first-initialization flow.

**Rationale.** Remote shell text is an injection surface, and the user's SSH host-key
policy is the root of first-initialization authority. Reimplementing SSH would add a
second trust store and a second set of platform behaviors.

**Consequence.** First-run setup may require an interactive trust confirmation. Tests
use isolated hosts and never contact a production host. A first-initialization failure
is reported with the failed stage (host key, auth, probe, artifact, activation,
readiness, admin enrollment) rather than collapsed into a generic connection error.
After initialization, no SSH process is part of normal management.

## D12. QUIC v1 baseline; QUIC v2 is not required

**Decision.** The baseline is QUIC v1 (RFC 9000) with TLS 1.3. The client may offer
QUIC v2 (RFC 9369) only when the pinned implementation supports it and the server
accepts it. Application framing, ALPN, identity and recovery do not depend on the QUIC
version.

**Rationale.** QUIC v2 is not a feature upgrade over v1. It changes the version number
and a few invariant-derived values to resist ossification; it adds no streams,
migration, security or flow-control capability. v1 is the broadest baseline, and the
current `quinn-proto` default version list contains v1 and draft versions, not v2.
Requiring v2 would exclude peers for no application benefit.

**Consequence.** "QUIC 1.3" is not a version: 1.3 is the TLS handshake carried inside
QUIC. The conformance suite runs v1. A v2 run is added only if the pinned stack exposes
it; the design must not infer v2 support from a version number or from TLS 1.3.

## D13. QUIC implementation: quinn 0.11 + rustls 0.23 (ring) + Tokio 1.x

**Decision.** Use `quinn` 0.11.12 (`quinn-proto` 0.11.19), `rustls` 0.23.45 with the
`ring` provider, and Tokio 1.53.1. Disable quinn's default features and enable only
`runtime-tokio`, `rustls-ring` and `log`; `qlog` is an optional diagnostic feature.
Certificate generation/parsing uses `rcgen` 0.14, `x509-parser` 0.18 and
`rustls-pemfile` 2.2; the macOS client stores keys with `security-framework` 3.7.
The full comparison and checklist are in [quic-selection.md](quic-selection.md).

**Rationale.** quinn is the only candidate that is pure Rust, Tokio-native and
first-class with rustls while exposing every identity hook this design needs: a
custom server verifier, optional client authentication, peer certificate extraction,
TLS exporter material, per-stream control and application close codes. quiche needs
BoringSSL (C/C++); s2n-quic defaults to s2n-tls (C) and exposes the rustls provider as
an internal 0.91 crate; neqo is not a stable standalone dependency; tquic has less
production evidence for this identity model.

**Consequence.** quinn 0.11 does not implement QUIC v2, which matches D12. If v2
becomes a hard requirement, none of the reviewed Rust stacks is confirmed to expose
it; re-evaluate the ecosystem then. quinn is a 0.x dependency; pin exact versions and
keep the QUIC-specific code inside `octarium-quic` so a breaking upgrade stays behind
the application contract. If FIPS or post-quantum TLS becomes required, keep quinn
and switch the rustls provider to `aws-lc-rs`.

## D14. Connection migration is disabled in v1

**Decision.** Set quinn's `ServerConfig::migration` to `false`. A path change is a
reconnect followed by handshake, outcome lookup and cursor/snapshot resync, not an
in-place QUIC migration.

**Rationale.** The application already needs explicit reconnect and replay for host
restarts, idle timeouts and process loss. Keeping migration off removes one more
authenticated-path state from the security review and makes Wi-Fi/sleep/wake tests
deterministic. QUIC migration is an optimization, not a requirement for this product.

**Consequence.** In-flight streams during a path change resolve as unknown or resync,
which is the same honest behavior as any other connection loss. Enabling migration
later is a design change: it must prove that authorization stays bound to the client
certificate and that every recovery test still passes.

## D15. Remote upgrade is a supervisor and task-host transaction, not a daemon restart

**Decision.** After first SSH initialization, remote install/upgrade authority is
exercised over the paired management QUIC channel and belongs to a resident,
business-blind host supervisor. A separate task host keeps live PTY and agent child
processes alive while the daemon generation is replaced. The old daemon hands off the
store/listener boundary; the successor revalidates the store, attaches to the task host
and publishes a new epoch. The client then reconnects over business QUIC, refreshes
capabilities, reacquires permission/workspace/control leases and resubscribes; the
server never auto-adopts old connections or leases.

**Rationale.** A daemon process cannot replace itself while owning in-process PTYs and
agent children without interrupting them. The supervisor cannot preserve those tasks
by itself, and moving business lifecycle into the supervisor would violate its
business-blind role. The task host is the minimum boundary that makes the daemon
replaceable. Explicit client reacquisition prevents stale authority from surviving an
epoch change.

**Consequence.** Remote upgrade is blocked or degraded to an explicit idle-only drain
when the task host is absent or a store migration cannot preserve live work. A socket
opening is not readiness; store-lock revalidation and task-host attachment are.
In-flight requests whose outcome crosses the handoff may be `Unknown` and are not
silently retried. The full authority and handoff contract is
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).

## D16. Paired remote management runs on a separate QUIC endpoint

**Decision.** After first SSH initialization, remote management uses a dedicated
management QUIC endpoint hosted by the supervisor, separate from the business daemon
and business ALPN. It uses TLS 1.3, mTLS with a management-role client certificate,
the pinned host SPKI, a separate UDP port (default 7879), ALPN `octarium-admin/1` and
no 0-RTT. It accepts only deployment operations (`status`, `ensure`, `stage`,
`activate`, `rollback`, `stop`, `pair`, `renew`, `clients`, `revoke`); it never accepts
session, file, workspace, permission, subscription or agent operations. First SSH
enrolls the initial management client. Later clients pair with a single-use management
code; normal reconnects auto-pair using the stored certificate and pin without SSH or
a code.

**Rationale.** The supervisor must remain reachable while the business daemon is down
or being replaced, so the daemon cannot proxy management. Sharing the business
dispatcher would mix deployment authority with business authority and make the
management surface depend on daemon readiness. A separate endpoint keeps the
supervisor business-blind while allowing updates without SSH.

**Consequence.** The host must expose a second UDP port and allow it from the client's
trusted network/VPN; the first-initialization probe checks it. Business pairing codes
and business certificates are rejected on the management endpoint. A lost or revoked
management credential requires the explicit break-glass recovery flow; normal
operation never falls back to SSH. Supervisor self-update is a separate two-slot
transaction staged over the same paired channel, not a daemon handoff. The
remote-admin endpoint is feature-gated so a local-only supervisor build need not link
QUIC/Tokio.


