# QUIC-direct remote design

The target topology, planes and stream model are diagrammed in
[architecture.md](architecture.md). The frozen shared protocol, public types and
cross-task coupling are in [contracts.md](contracts.md).

```text
crates/octarium-bootstrap/            # new: local/remote daemon profile and trust inputs
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── local.rs                      # runtime directory, socket, owner-only token
    └── remote.rs                     # host/port, pinned SPKI, future credential refs

crates/octarium-quic/                 # new: async QUIC endpoint, TLS, streams
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── endpoint.rs                    # bind/accept/connect, ALPN, transport config
    ├── identity.rs                    # SPKI pin, cert verifiers, client CA
    ├── enrollment.rs                  # pairing proof, cert issuance, enrollment DTOs
    ├── stream.rs                      # frame reader/writer over one QUIC stream
    ├── session.rs                     # control handshake + stream opener
    └── error.rs

crates/octarium-ssh/                  # new: first initialization only, no tunnel
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── profile.rs                    # host/user/port and system ssh behavior
    ├── probe.rs                      # OS/arch/version/paths/ports/disk
    ├── install.rs                    # first install, stage, activate, rollback
    ├── identity.rs                   # host SPKI/readiness + admin/business CSR enrollment
    └── diagnostics.rs

apps/octarium-supervisor/src/
└── admin.rs                          # paired management QUIC endpoint (feature-gated)

crates/octarium-transport/src/
└── session.rs                         # extracted handshake state machine (shared)

crates/octarium-wire/src/
├── lib.rs                             # schema window + constants
├── schema.rs                          # range, negotiation, compatibility checks
└── catalog.rs                         # capabilities + operation registry

apps/octarium-server/                  # new: QUIC-only headless host
├── Cargo.toml
└── src/
    ├── main.rs
    ├── config.rs
    ├── identity.rs                    # server identity, client CA, rotation
    ├── enrollment.rs                  # pairing sessions, cert issuance, revocation
    ├── acceptor.rs                    # quinn endpoint and connection admission
    ├── connection.rs                  # per-connection control stream
    ├── request.rs                     # request/bulk stream handler
    ├── subscription.rs                # subscription stream + event fan-out
    ├── dispatcher.rs                  # operation registry, schema/capability gate
    ├── admin.rs                       # init/enroll/client/identity commands
    └── shutdown.rs

apps/octarium-client/src/ipc/
├── link.rs                            # BackendLink: call/subscribe/bulk/reconnect
├── quic.rs                            # QUIC link and stream routing
├── enroll.rs                          # pairing enrollment + credential storage
└── remote.rs                          # existing single-lane client, kept for local

apps/octarium-client/src/setup.rs      # first SSH initialization + enrollment orchestration
apps/octarium-client/src/ipc/admin.rs  # paired management QUIC + auto-pairing
```

The lifecycle processes (`octarium-supervisor`, `octarium-task-host`) and their
authority split are defined in
[11-07](../11-07-unified-daemon-management/design.md#target-update-business-blind-supervisor-and-hot-generation-handoff).
This tree lists only the QUIC-side files.

The existing `octarium-transport` crate stays synchronous and dependency-light.
`octarium-bootstrap` owns both endpoint families: the local socket/token profile
and the remote host/pin profile. `octarium-quic` owns the async runtime and the
QUIC/TLS stack, so the local daemon never links it. The protocol and wire crates
remain transport-independent.

## 1. Principles

1. **QUIC replaces the pipe, not the contract.** Framing, handshake, limits,
   operation identity, outcomes and replay stay in `octarium-protocol` and
   `octarium-wire`.
2. **No transport identity in business data.** QUIC stream IDs, connection IDs,
   close codes and 0-RTT state never appear in `wire`. Application identity is the
   enrolled client certificate plus the server epoch.
3. **No cross-stream order.** Ordering exists only inside one stream. Event cursors
   provide cross-stream order; request IDs correlate results.
4. **Fail closed on trust and authority.** A missing certificate, a changed SPKI, an
   expired client identity or an unknown schema is a refusal, never a downgrade.
5. **Stream resets are not business outcomes.** A reset or truncated stream means
   "unknown", not success and not failure of the side effect.
6. **The schema window is the compatibility contract.** The protocol version is for
   framing and frame kinds; the wire schema is for payloads.
7. **SSH is a first-initialization channel.** It installs and bootstraps the host,
   enrolls the initial administrator, and never carries application traffic, never
   forwards the SSH agent and never becomes a fallback transport. After
   initialization, management and upgrades use paired QUIC; the running client does
   not depend on an SSH process.
8. **Management is a separate plane.** The supervisor's admin endpoint accepts only
   deployment operations. Business session, file, workspace, permission and
   subscription operations never cross it.

## 2. Installation, identity and enrollment

SSH performs first initialization only. It installs the host supervisor, task
host and daemon artifacts, establishes the host identity, starts the supervisor
and enrolls the initial administration client. After that, business and
management connections are QUIC; SSH is not part of the normal lifecycle.
Business enrollment uses a pairing code by default; the first SSH flow may enroll
the business and management client credentials without a second secret. A
business pairing code never grants management authority.

### 2.0 Bootstrap profile ownership

`octarium-bootstrap` owns the endpoint and trust inputs both flows resolve before a
transport opens: the local socket/token profile and the remote host/port plus pinned
SPKI. It does not start processes, perform TLS or execute business operations.

| Stage | Local | Remote |
| --- | --- | --- |
| Endpoint | `LocalPaths` socket | business `RemoteEndpoint`; separate management endpoint |
| Credential | owner-only token file | business client certificate/key; management client certificate/key |
| Trust | filesystem ownership + `0600` token | pinned host SPKI + client CA and role |
| Start/attach | `octarium-daemon-manager` → local supervisor | first SSH initialization; afterwards paired management QUIC |
| Transport | Unix lane | business and management QUIC |
| Handshake | `octarium-transport::session` | business session over QUIC; management uses the admin ALPN |
| Profile persistence | client-owned local state | client-owned profile with credential references, never secrets |

The future remote bootstrap should resolve `RemoteProfile`, pass its pin and client
identity to `octarium-quic`, complete the control handshake, and only then publish a
backend link. Management resolves a separate `RemoteAdminProfile` containing the
management endpoint, host pin, deployment identity and management credential
reference. The local path keeps the same shape with `LocalPaths` and the token.

### 2.1 SSH first initialization and paired management

SSH exists only for the first initialization of a host. It installs the host
supervisor, task host and daemon artifacts, establishes the host identity, starts
the supervisor and enrolls the initial administration client. After that, normal
management and upgrades use a paired management QUIC channel; SSH is not part of
the running lifecycle.

The setup flow uses the system OpenSSH client and the user's existing profile and
jump configuration. The local SSH agent may authenticate, but it is never forwarded.
It does not reimplement SSH and does not bypass the user's host-key policy. The same
flow is available as a CLI for operators who do not use the desktop setup UI.

- **Host identity.** First contact requires an explicit trust decision. A changed
  host key stops the flow. `StrictHostKeyChecking=no` is never used. The agent is
  not forwarded and private keys are never read or copied.
- **Probe before transfer.** Collect OS/architecture, existing server version,
  writable paths, business and management UDP port availability, disk space and Pi
  prerequisites. Report missing prerequisites; do not silently change the user's
  environment.
- **Verified artifact.** Install only a pinned release whose manifest and signature
  verify against the accepted trust root. Stage under the remote user, activate
  atomically and retain the previous version for rollback. Binaries, configuration,
  data and logs use separate paths.
- **Command safety.** Use fixed helper commands with structured stdin. User paths,
  names and tokens are never concatenated into remote shell text.
- **Readiness.** After activation, start the supervisor and verify both the paired
  management endpoint and business readiness. The returned host SPKI, deployment
  id, version, epoch, capabilities and management endpoint are what the client pins
  and stores.
- **Initial administration enrollment.** Over the verified SSH channel, submit the
  client's management public key/CSR through structured stdin. The host signs a
  management client certificate (or records its fingerprint) and returns the
  deployment id, management port, SPKI pin and certificate chain. The same flow may
  enroll the business client certificate.
- **First startup.** Start the supervisor as a user service. It starts the task
  host and daemon and serves the management-only QUIC endpoint even when the daemon
  is absent.
- **Management authority.** First initialization grants management authority. After
  that, only the paired management channel or an owner-only local endpoint may
  stage, activate, roll back or stop. A business pairing code grants business
  access only.

The detailed probe/install/rollback requirements S1-S4 and S6 are retained in
[task 03](tasks/03-first-init-ssh.md) for first initialization. The old S5 tunnel
requirement is not retained: no application traffic traverses SSH.

#### 2.1.1 Paired remote management

After first initialization the client stores a `RemoteAdminProfile`: management
host/port, pinned host SPKI, management client certificate/key reference, deployment
id and certificate expiry. The client does not store or reuse an SSH key for normal
management.

Automatic pairing:

1. Open QUIC to the management endpoint with TLS 1.3 and ALPN `octarium-admin/1`.
2. Verify the pinned host SPKI. A changed value is terminal until explicit re-trust.
3. Present the management client certificate. The supervisor verifies the chain,
   management role and fingerprint allowlist.
4. Read deployment status and capabilities. No user code and no SSH invocation are
   involved.
5. Renew the management certificate at two thirds of its lifetime over the existing
   authenticated channel.

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant SSH as First-init SSH
    participant S as Supervisor
    participant D as Daemon

    C->>SSH: host-key check, artifact upload, admin CSR
    SSH->>S: install, start, enroll administrator
    S-->>C: management endpoint, host SPKI, credential
    Note over C,SSH: SSH is not used after initialization
    C->>S: QUIC admin mTLS auto-pair
    S-->>C: deployment status and capabilities
    C->>S: stage + activate artifact
    S->>D: generation handoff
    C->>D: business QUIC reconnect + reacquire leases
```

The endpoint is management-only. It accepts `status`, `ensure`, `stage`, `activate`,
`rollback`, `stop`, `pair`, `renew`, `clients` and `revoke`. `stage` uploads a signed
artifact in bounded chunks; the supervisor verifies the manifest, digest and
signature before writing the staged generation. The endpoint never accepts session,
file, workspace, permission, subscription or agent operations.

| Management setting | Value |
| --- | --- |
| Transport | QUIC v1 + TLS 1.3, separate UDP port (default 7879) |
| ALPN | `octarium-admin/1`; business ALPN unchanged |
| Identity | pinned host SPKI + management mTLS |
| 0-RTT | disabled |
| Credential | management role; a business client certificate is not admin |
| Limits | bounded artifact size, chunk size, concurrent uploads and request rate |
| Audit | owner-only log of management operations and artifact activations |

A supervisor build without remote administration may omit the QUIC/Tokio
dependencies with a `remote-admin` feature; local management keeps the owner-only
Unix socket. The supervisor remains business-blind in both builds.

Additional administrators: an existing admin issues a single-use management pairing
code over the paired channel; the new client redeems it to enroll a management key.
Business pairing codes are not accepted by the management endpoint.

Credential recovery: a lost, expired or revoked management credential cannot
auto-pair. An explicit break-glass first-initialization/recovery flow is required
with user consent; it is not a silent SSH fallback. Losing management authority does
not stop an already running daemon or existing business access.

Supervisor self-update is a separate two-slot/platform-service transaction, not a
daemon generation handoff. It must be staged over the paired admin channel after
initialization, must not require routine SSH, and must not replace the executable
that is currently serving the management transaction. If safe self-replacement is
unavailable, the update is reported blocked and uses the explicit break-glass
recovery flow.

Subsequent upgrades use this channel, not SSH: stage and verify the artifact, ask
the supervisor to start a successor generation, and let the old daemon hand off the
store and listener while the task host keeps PTYs and agent children alive. The
client reconnects over business QUIC, reacquires leases and resubscribes. If the
task host is absent or a migration cannot preserve live work, the plan degrades to
an explicit idle-only drain and never silently kills active tasks. Roll back to the
previous artifact on failure. Persistent data survives a failed or interrupted
upgrade. The lifecycle contract is
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).

### 2.2 Server identity

The first-initialization host helper (`octarium-server init`) generates:

- An ECDSA P-256 host key and a self-signed X.509 certificate with SAN `octarium`.
  The private key is stored `0600` and is shared by the business and management
  endpoints, so the client pins one host identity.
- A client CA key and certificate, used only to sign role-scoped business and
  management client identities. The supervisor and daemon run as the same user and
  read it from the owner-only deployment directory.
- A stable `backend_id` and the server configuration.

The server prints the SPKI fingerprint:

```text
sha256:4f:2c:...:9a
```

The first-initialization flow reads this value over verified SSH and the client pins
it. A changed fingerprint is an explicit identity-change error; the client refuses
until the user verifies the new value out of band and runs
`octarium-client trust <host> --spki <fingerprint>`.

### 2.3 First-initialization enrollment (optional)

When the setup flow has verified SSH access, it can enroll without a second secret:

1. The desktop generates P-256 business and management keypairs. The initial
   management keypair is the administrator credential.
2. Over the verified SSH channel, it sends certificate signing requests through
   structured stdin to fixed helpers:
   `octarium-server client enroll --csr - --role business --name "..."` and
   `octarium-supervisor admin enroll --csr - --name "..."`.
3. The host signs X.509 client-auth certificates (90 days, role-scoped extended key
   usage or explicit role extension) for the submitted public keys, records
   `client_id`/`admin_id` and fingerprints, and returns the chains together with the
   current SPKI, epoch, server version and management endpoint.
4. The desktop stores the host pin and both certificate/key pairs in the macOS
   Keychain (Linux Secret Service or a `0600` file fallback with an explicit
   warning).
5. The desktop connects over QUIC with the business certificate for the application
   handshake and with the management certificate for the admin endpoint. Each host
   verifies the chain, role and fingerprint allowlist before accepting operations.

The first SSH channel is the initialization trust bootstrap, so no pairing code is
needed on this path. The host's private keys never leave the host. After this step,
management reconnects auto-pair with the management certificate; SSH is not
required.

### 2.4 Business pairing-code enrollment (baseline)

The baseline business enrollment path works for any client, including one that has
no SSH access (a second laptop, a future non-desktop client). An operator may install
the host manually and run `octarium-server pair`; the desktop then enrolls with the
code and never needs SSH itself. This path grants business access only; management
authority still requires first SSH initialization, an explicit local/console
enrollment, or a management pairing code issued by an existing administrator.

```text
$ octarium-server pair --name "Second MacBook"
octarium://pair?host=host.example:7878&spki=sha256:...&code=7Q4M-2XKP-...
# code expires in 10 minutes; single use
```

Flow:

1. The client opens a QUIC connection with the tentative SPKI pin and completes
   TLS 1.3. No client certificate is presented yet.
2. Both sides export keying material from the TLS session
   (`EXPORTER-octarium-enroll`, 32 bytes). The client generates a P-256 keypair.
3. The client sends the enrollment request on the control stream:
   `client_name`, `client_public_key`, and
   `proof = HMAC-SHA256(code, "octarium-enroll-v1" || exporter || spki ||
   client_public_key)`.
   The code itself never crosses the wire. Enrollment uses the existing
   `Request`/`Result` frames with reserved operation names; it does not add a frame
   kind.
4. The server checks that the pairing session exists, is unused and unexpired, and
   that the proof matches. It rate-limits by source and global attempts. On success
   it signs a client certificate (90 days) for the submitted public key and returns
   the certificate chain.
5. The client stores the server SPKI pin and its client certificate/key, then
   reconnects with mutual TLS.

Enrollment and normal traffic share one UDP endpoint. The TLS layer requests a client
certificate but may accept none (`allow_unauthenticated`); the application gate allows
only the enrollment exchange on a certificate-less connection. Any other frame is
refused and the connection is closed. This keeps one port and one ALPN while making
the unauthenticated path explicit.

The URI is the preferred form because it carries the SPKI. A user who types the host
and code manually sees the server fingerprint before confirming.

This business pairing path does not grant management authority. Management
enrollment is separate: first SSH initialization enrolls the initial administrator;
subsequent administrators use a management pairing code issued over the paired admin
channel. A business client certificate is rejected by the management endpoint.

### 2.5 Revocation, rotation and renewal

- `octarium-server client list` shows `client_id`, name, fingerprint, creation and
  expiry.
- `octarium-server client revoke <id>` removes the fingerprint and closes active
  connections for that client. The next connection is refused at the application
  gate even if TLS succeeds.
- `octarium-server identity rotate` creates a new server identity and prints the new
  fingerprint. Every client must be re-trusted explicitly.
- `client.renew` is an authenticated operation that signs a new certificate for the
  same `client_id` while the current certificate is valid and not revoked. The
  client renews at two thirds of its lifetime. An expired business certificate
  requires a new pairing code or first-initialization enrollment.
- `octarium-supervisor admin list` and `admin revoke` apply the same rules to
  management clients over the paired admin channel. A management certificate renewal
  uses the existing authenticated admin channel; an expired, lost or revoked
  management credential requires the explicit break-glass first-initialization
  recovery flow.

### 2.6 No SSH tunnel

SSH never carries application traffic, port forwards the backend or acts as a
fallback transport. A network that blocks UDP is reported by the QUIC diagnostic; it
is not repaired by opening an SSH tunnel. This keeps one data path, one identity
model and one conformance suite. After first initialization, SSH is also not the
normal management fallback: a blocked management port is an explicit diagnostic, and
only the consented break-glass recovery flow may reopen SSH.

## 3. QUIC connection

| Setting | Value | Reason |
| --- | --- | --- |
| QUIC version | v1 (RFC 9000) | v2 adds no application feature; v1 is the broadest baseline |
| ALPN | `octarium` | Stable across protocol/wire versions; version lives in the handshake |
| TLS | 1.3 | QUIC requires it; no extra record layer |
| Server identity | pinned SPKI | Survives certificate renewal only when the key is unchanged |
| Client identity | mTLS certificate | Binds grants to a revocable client, not a bearer token |
| 0-RTT | disabled | Mutating commands must not replay |
| Datagrams | disabled | The frame contract is stream-oriented |
| Idle timeout | 60 s | Reconnect and resync are cheaper than silent staleness |
| Keepalive | 20 s | Keeps NAT bindings alive; app `Ping` remains diagnostic |
| Migration | disabled in v1 | Reconnect plus cursor resync already exists; fewer path/identity states |

The table describes the business endpoint. The management endpoint uses a separate
UDP port and ALPN `octarium-admin/1`, the same pinned host identity, a management-role
mTLS certificate and the same no-0-RTT/no-migration policy. It is not a second business
protocol.

TLS 1.3 is the handshake carried inside QUIC, not the QUIC version. QUIC v1 and v2
both use TLS 1.3. The current `quinn-proto` default version list contains v1 and draft
versions, not v2; the implementation review decides whether v2 is offered. The
application contract is independent of the QUIC version.

The selected stack is `quinn` 0.11.12 with `rustls` 0.23.45 (ring provider) on Tokio
1.53.1. See [quic-selection.md](quic-selection.md) for the alternatives and the
dependency-spike checklist.

The QUIC handshake completes before the application `Hello`. A TLS failure is
reported as a trust/identity failure, not as a protocol version mismatch. The
current versioned ALPN (`octarium/3`) becomes the stable `octarium` identifier before
any deployed remote peer exists; local Unix mode does not use ALPN.

## 4. Stream model

Current slice: the control stream carries the handshake, keepalive and control
operations; requests and subscriptions open independent client-initiated streams.
Bulk stream policy, cancellation/outcome lookup on control and the server application
are not implemented yet.

The client opens every stream; the server never initiates one in v1.

| Stream | First frame | Then | Closed by |
| --- | --- | --- | --- |
| Control | `Hello` (or the enrollment `Request`) | `Ping`/`Pong`, `request.cancel`, `request.outcome`, `client.renew` | connection close |
| Request | `Request` | optional `Chunk` frames; server answers `Result` (+ chunks) | client half-close, server finish |
| Subscription | `Subscribe` | server `Snapshot`, `Event`, `Resync`; client `Unsubscribe` | both halves |
| Bulk | `Request` (`file.read`/`file.write`) | `Chunk` frames and `Result` | client half-close, server finish |

Design rules:

- The control stream is the first client-initiated bidirectional stream and the only
  control stream on the connection. A second one is `PROTOCOL_ERROR`.
- A stream whose first frame is not the class it was opened for is reset with
  `PROTOCOL_ERROR`.
- Request, subscription and bulk streams use a non-control frame channel so the
  existing per-lane payload bound applies. The stream itself identifies the logical
  operation; `ChannelId` is only a frame-size class on QUIC.
- Bulk reuses the request path and the existing chunk frames. No new `FrameKind` is
  introduced for bulk, subscriptions or cancellation; those are operations or
  ordinary frames.
- No cross-stream order is promised. A result may complete before an earlier
  request; a subscription event may arrive while another request is still running.
- Stream IDs are transport-local. Logs may include a short connection identifier and
  the stream class, never a stream ID as a business identity.

### 4.1 Cancellation

`request.cancel` on the control stream is authoritative and idempotent. A
`StopSending(CANCEL)` on the request stream is only a prompt to stop reading. If the
server already started the side effect, the answer is an unknown outcome, not a
rollback. This preserves the existing D5 rule and avoids making QUIC reset semantics
part of the business contract.

### 4.2 Subscriptions and slow readers

Each subscription owns a bounded queue of events. The backend publishes into that
queue without waiting for the network. When the queue overflows, the server emits
`Resync` with the last delivered revision and drops older queued events. When the
QUIC stream itself is blocked and even `Resync` cannot be written within the budget,
the server resets the stream with `RESYNC_REQUIRED`; the client reopens the
subscription with its last applied cursor. Execution and other subscribers never
wait for a slow one.

### 4.3 Close and reset codes

| Code | Scope | Meaning |
| --- | --- | --- |
| `0x100 NORMAL` | connection | orderly close |
| `0x101 GOING_AWAY` | connection | server is stopping; reconnect with backoff |
| `0x102 PROTOCOL_ERROR` | connection | peer violated framing or stream usage |
| `0x103 AUTH_REVOKED` | connection | client identity is no longer allowed |
| `0x104 IDLE_TIMEOUT` | connection | no traffic within the idle window |
| `0x105 SERVER_RESTART` | connection | restart; epoch will change |
| `0x01 CANCEL` | stream | cancellation prompt |
| `0x02 PROTOCOL_ERROR` | stream | malformed or misplaced frames |
| `0x03 OVERLOADED` | stream | concurrency or queue budget exhausted |
| `0x04 UNSUPPORTED` | stream | operation, schema or capability not served |
| `0x05 SHUTDOWN` | stream | server stopping |
| `0x06 RESYNC_REQUIRED` | stream | reopen with a cursor/snapshot |

Close codes are diagnostics. They never replace an operation result or an outcome
lookup.

## 5. Wire schema and capabilities

The full contract is in [wire-schema.md](wire-schema.md). The
transport-relevant points:

- `Hello` carries `wire_schema_min` / `wire_schema_max`; `Ready` carries the host
  range. Both fields are required in the current handshake.
- The negotiated schema is the highest common version. A request above the
  negotiated value is refused with `Unsupported`; a request inside the window is
  accepted.
- A result uses the schema of its request; an event uses the schema of its
  subscription.
- `WireCapabilities` advertises the schema window, the operation inventory at the
  negotiated schema, and non-operation `features`. The client gates UI on that
  inventory instead of guessing from its own build.
- New business operations are new `OperationName` values, not new `FrameKind`
  variants. Adding a frame kind remains a protocol-version change.
- The current release is `MIN_WIRE_SCHEMA_VERSION = 8` and
  `WIRE_SCHEMA_VERSION = 8`. The window is the seam for a future iteration; it does
  not claim support for schema 7.

## 6. Client composition

The desktop keeps one remote abstraction, `BackendLink`, and two implementations:

```text
RemoteBackend
    └── BackendLink
            ├── UnixLink   (existing single-lane RemoteClient)
            └── QuicLink   (new stream-per-operation client)
```

`BackendLink` covers the operations the backend already needs: call a named
operation, open a subscription, release/retire a workspace, expose capabilities and
report invalidation. It is transport-neutral; it does not expose frames, streams or
sockets.

`QuicLink` runs a Tokio runtime on a dedicated thread because the desktop callers
are synchronous. The runtime owns:

- the `quinn::Connection` and the control stream;
- a supervisor that reconnects, re-handshakes and re-subscribes with cursors;
- one task per in-flight call and subscription;
- a bounded result queue per caller.

On connection loss:

1. Mark the link reconnecting; keep callers blocked up to the existing call deadline.
2. Reconnect with the pinned identity. A trust failure is terminal, not retried with
   a weaker check.
3. Re-run `Hello`/`Ready` and compare the server epoch.
4. Re-subscribe from the last applied cursor.
5. Resolve in-flight requests through `request.outcome`. If the epoch changed or the
   outcome is no longer retained, report `Unknown`.
6. Resume new calls only after the handshake and capability refresh complete.

The existing `RemoteClient` remains for the local Unix socket. It is not deleted or
rewritten as part of QUIC; both paths implement `BackendLink`.

## 7. Server composition

`octarium-server` is the remote counterpart of the local daemon: headless, owning Pi
execution, workspace authority and the event fan-out. It composes the existing
`host`/`service`/`store` backend; it does not depend on the client or UI.

The same binary exposes the local setup helpers the first SSH flow invokes: `init`,
`identity show --json`, `status --json`, `client enroll --csr -`, `pair`,
`client list`, `client revoke` and `client renew`. These are administrative commands
run with the remote user's privileges; they are not operations on the application
protocol.

The supervisor exposes the paired management endpoint for normal `status`, `stage`,
`activate`, `rollback`, `pair`, `renew` and `revoke` operations. Its local CLI
remains available for first initialization and break-glass recovery. Management
operations are not business operations and do not enter the business dispatcher or
operation registry.

Connection admission:

1. Accept QUIC; extract the client certificate fingerprint.
2. If no certificate, allow only the enrollment exchange.
3. Verify the fingerprint against the client allowlist and load the `client_id`.
4. Accept the control stream and run the application handshake.
5. Register the connection with the dispatcher.

Per connection:

- The control handler owns `request.cancel`, `request.outcome`, `client.renew` and
  keepalive. These are admitted ahead of ordinary requests.
- A request handler reads one request, checks schema/capability/workspace grant,
  acquires a `max_in_flight` permit, dispatches, writes the result and finishes.
- A subscription handler registers the subscription, sends the snapshot with its
  cursor, streams events from the bounded queue, and releases the subscription on
  `Unsubscribe`, stream reset or connection close.
- Bulk is a request handler with chunked frames. It consumes the same in-flight
  budget as other requests and cannot starve control.

Shutdown closes the listener, sends `CONNECTION_CLOSE(GOING_AWAY)`, stops admitting
new requests, waits for active requests to reach a terminal outcome or the shutdown
deadline, flushes persistence, then closes. In-flight outcomes that cannot be
finished are retained as unknown, not rewritten as success.

### 7.1 Lifecycle boundary

`octarium-server` is a replaceable daemon generation, not the process owner. A
resident, business-blind host supervisor owns generation activation and keep-alive;
a task host keeps PTY/agent children alive across a daemon swap. The server owns
the store lock, business protocol and client leases. After an epoch change the
client reconnects, refreshes capabilities, reacquires permission/workspace/control
leases and resubscribes; the server never auto-adopts old connections. The full
authority and handoff contract is
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).

Remote management uses the supervisor's paired management QUIC endpoint. First SSH
initialization is the only SSH step; afterwards the client verifies the pinned host
SPKI, presents its management certificate and auto-pairs without a code or SSH. The
endpoint is separate from the business dispatcher and accepts only deployment
operations. The process/authority diagram is in the
[11-07 target section](../11-07-unified-daemon-management/design.md#target-update-business-blind-supervisor-and-hot-generation-handoff).

## 8. Limits and flow control

`Hello`/`Ready` negotiate application limits after the QUIC connection exists.
QUIC transport parameters are set before that negotiation, so they are a backstop
with fixed deployment defaults; they never replace the negotiated values.

| Application limit | QUIC parameter | Enforcement |
| --- | --- | --- |
| `max_in_flight` 64 | `max_concurrent_bidi_streams` 384 | per-connection semaphore; excess streams reset `OVERLOADED` |
| `max_subscriptions` 256 | same stream budget | subscription registry and permits |
| `max_control_frame` 1 MiB | stream receive window 20 MiB | header-first codec check before allocation |
| `max_bulk_frame` 16 MiB | stream receive window 20 MiB | per-frame codec check |
| `max_chunked_bytes` 64 MiB | connection receive window 128 MiB | chunk assembler budget |
| `max_event_backlog` 1024 | per-subscription bounded queue | drop + `Resync` |
| `max_request_history` 4096 | not a transport parameter | server retention |

The default 384-stream budget covers 64 in-flight requests, 256 subscriptions and
64 headroom; the concrete value is fixed at review. Flow-control windows are credits,
not allocations; per-stream queues remain bounded. The frame reader reads the 12-byte
header first and refuses a payload above the negotiated limit before buffering it.

## 9. Recovery and error mapping

| Event | Reported meaning |
| --- | --- |
| Complete `Result` then FIN | the operation's own success/failure |
| Reset or truncated stream before `Result` | `Unknown`; query `request.outcome` |
| `StopSending(CANCEL)` | cancellation requested; never a rollback |
| Connection close `GOING_AWAY` / `SERVER_RESTART` | reconnect; new epoch means resync |
| Idle timeout or path loss | reconnect; subscriptions resume from cursor |
| TLS/SPKI/certificate failure | terminal trust error; no fallback |
| Schema outside the window | `Unsupported` with the supported range |
| Missing capability / operation | structured `Unsupported`; UI should not have offered it |
| Event backlog overflow | `Resync`; reload the snapshot |
| Unknown outcome | show unknown; do not auto-retry side-effecting commands |

`request.outcome` is retained per backend epoch as today. A host restart changes the
epoch, so in-flight work from the previous epoch is unknown even if the client
reconnects successfully. A hot generation handoff also changes the epoch: PTY/agent
tasks continue in the task host, but individual request outcomes that crossed the
boundary may be unknown and are not silently retried.

## 10. Diagnostics

`octarium-client doctor <host>` performs a bounded sequence and prints one report:

1. DNS resolution and UDP socket creation for the business and management ports.
2. QUIC handshake (distinguishes timeout, unreachable, TLS and ALPN failures).
3. SPKI pin comparison, host identity and certificate validity.
4. Business client certificate presence, expiry and revocation.
5. Management endpoint reachability, ALPN `octarium-admin/1`, management certificate
   role, expiry and deployment status. A business certificate must be refused here.
6. Application handshake: protocol window, wire window, server epoch and limits.
7. Capability inventory and any missing feature the client expects.

The first-initialization flow reports its own structured failures: host-key mismatch,
unavailable authentication, missing prerequisites, artifact verification failure,
activation or rollback failure, readiness timeout and management-endpoint enrollment
failure. After initialization, the same checks run over paired management QUIC; a
failed step is never retried with host verification disabled or by silently
reopening SSH.

Logs include connection ID, client ID, stream class, request ID, operation, schema,
epoch, outcome and duration. They never include pairing codes, private keys, file
contents or raw credentials.

## 11. Testing and conformance

Unit and loopback:

- SSH first initialization: known-host verification, first-contact trust, changed-key
  stop, no agent forwarding, fixed helper with structured stdin, unverified artifact
  refusal, interrupted install rollback, readiness parse and initial admin enrollment.
- Paired management: automatic reconnect without SSH, pinned SPKI, management mTLS,
  business-certificate refusal, business-operation refusal, admin pairing code,
  renewal and lost-credential break-glass diagnostics.
- SPKI pin accept/reject; changed identity; expired certificate; revoked client.
- Pairing proof: wrong code, expired code, reused code, replayed exporter, rate limit.
- Frame reader: header-first bound, truncated header, truncated payload, oversize.
- Stream classes: wrong first frame, second control stream, server-initiated stream.
- Schema window: bounds, negotiation and structured refusal; multi-version fixtures
  are deferred until a second schema is actually supported.

The shared conformance suite runs at the `BackendLink`/server-operation level, not at
the single-lane `Transport` trait, because QUIC has multiple streams. The QUIC lane
adapter has frame-level and control/request/subscription routing tests; the
operation-level suite proves that both transports produce the same request,
subscription and recovery behavior.

Session and recovery:

- Request/result, cancel vs stop, duplicate request, outcome lookup, epoch change.
- Subscription snapshot handshake, replay, lag/resync, stream reset, reconnect.
- Bulk transfer interruption, reset and retry-after-unknown.
- Stream exhaustion, slow reader, control responsiveness under bulk and many
  subscriptions.
- Server restart and graceful shutdown.

Compatibility matrix for a future `N..=N+1` window (the current release is `8..=8`):

| Client | Host | Expected |
| --- | --- | --- |
| N | N+1 | negotiates N; N+1 fields are optional or ignored |
| N+1 | N | negotiates N; client gates N+1-only features on capabilities |
| N+1 | N+1 | negotiates N+1 |
| N | N+1 with min N+1 | refused with a structured range |
| any | any | unknown operation is `Unsupported`, not a parse failure |

Native acceptance: macOS client against a Linux host over LAN and WAN, Wi-Fi change,
sleep/wake, firewall/UDP-blocked failure, large file transfer and at least two
concurrent subscriptions.

## 12. Rollout

1. Land the wire window and capabilities behind the existing Unix path. No transport
   change, no new dependency.
2. Add `octarium-quic` with a single control stream and prove the protocol handshake
   and frame transport against loopback. This is the reachability/identity gate.
3. Add request and subscription streams plus `BackendLink`; keep the Unix client on
   its existing path.
4. Add bulk, recovery, limits and conformance.
5. Add `octarium-server` operations, first SSH initialization, paired management,
   enrollment UX and diagnostics.
6. Run native acceptance, then mark the TCP transport and SSH tunnel scope
   superseded in the plan index. Keep the SSH first-initialization requirements and
   historical evidence.
