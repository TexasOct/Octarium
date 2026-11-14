# QUIC-direct remote target architecture

Status: target architecture for the design proposal in [README.md](README.md),
[design.md](design.md) and [decisions.md](decisions.md). This page is a visual
companion, not a delivery claim. The normative shared surface is
[contracts.md](contracts.md).

Implemented today: the wire-schema window, the `octarium-quic` transport slice
(control/request/subscription lanes, SPKI pin, optional mTLS, CSR issuance and TLS
exporter), and the local/remote `octarium-bootstrap` profiles. Business dispatch,
bulk policy, the server/client applications, first SSH initialization, paired
management and recovery remain planned; see
[implement.md](implement.md#progress).

Rendered overview: [final-architecture.png](diagrams/final-architecture.png).
The Mermaid block in §1 is the source of truth; the PNG is a rendered snapshot.

| Diagram | Section |
| --- | --- |
| System topology | [§1](#1-system-topology) |
| Identity and enrollment | [§2](#2-identity-trust-and-enrollment) |
| Connection and stream model | [§3](#3-connection-and-stream-model) |
| First initialization and paired management | [§4](#4-first-initialization-and-paired-management) |
| Protocol and crate layering | [§5](#5-protocol-and-crate-layering) |

## 1. System topology

Solid arrows are the QUIC data planes (business and paired management). Dashed
arrows are first-initialization and local-management control paths. The local Unix
path is shown for contrast; it never links the QUIC stack.

```mermaid
flowchart LR
    subgraph client["Client host · desktop"]
        direction TB
        UI["Client UI"]
        RB["RemoteBackend"]
        BL["BackendLink<br/>transport-neutral"]
        UL["UnixLink<br/>existing RemoteClient"]
        QL["QuicLink<br/>Tokio runtime<br/>reconnect supervisor"]
        SETUP["setup.rs + octarium-ssh<br/>first-init SSH orchestration"]
        ENROLL["enroll.rs<br/>business pairing"]
        ADMIN["ipc/admin.rs<br/>paired management"]
        CRED[("Credential store<br/>Keychain / 0600 fallback<br/>business + admin certs<br/>host SPKI pin")]
        BOOT["octarium-bootstrap · shared<br/>LocalPaths/token<br/>RemoteProfile/AdminProfile"]
        DM["octarium-daemon-manager<br/>local lifecycle"]

        UI --> RB --> BL
        BL --> UL
        BL --> QL
        SETUP --> CRED
        ENROLL --> CRED
        ADMIN --> CRED
        QL --> BOOT
        UL --> BOOT
        DM --> BOOT
    end

    subgraph host["Managed host · local or remote"]
        direction TB
        SUP["octarium-supervisor<br/>resident · business-blind<br/>process + generation + journal<br/>management QUIC endpoint"]
        TH["octarium-task-host<br/>PTY / agent child custody<br/>bounded event buffers"]
        DAEMON["Business daemon generation N<br/>local: octarium-daemon<br/>remote: octarium-server<br/>store lock · protocol · leases · subscriptions"]
        STORE[("Business store<br/>single writer")]
        EXEC["Pi execution · workspace · files"]

        SUP -->|"spawn / watch"| DAEMON
        SUP -->|"spawn / watch"| TH
        DAEMON -->|"store lock"| STORE
        DAEMON <-->|"private attach / replay"| TH
        DAEMON --> EXEC
    end

    UL <-->|"local only<br/>Unix socket + 0600 token"| DAEMON
    QL <-->|"business plane<br/>QUIC v1 · TLS 1.3 · mTLS<br/>ALPN octarium · UDP 7878"| DAEMON
    ADMIN <-->|"management plane<br/>QUIC v1 · TLS 1.3 · mTLS<br/>ALPN octarium-admin/1 · UDP 7879"| SUP
    SETUP -.->|"first initialization only<br/>verified SSH · no tunnel"| SUP
    DM -.->|"local management socket"| SUP
```

- `BackendLink` is the one remote abstraction; `UnixLink` and `QuicLink` are its
  two implementations. Desktop callers stay synchronous; `QuicLink` owns a Tokio
  runtime on a dedicated thread.
- Local mode keeps the existing Unix socket/token path and does not link the QUIC
  stack. Remote business and management are QUIC-only in v1.
- The supervisor is business-blind. The solid business path never enters it;
  management authority is separate from business authority. The supervisor never
  opens the store or reads session/PTY data.
- The management endpoint stays available while the business daemon is absent or
  being replaced.
- The task host is the only component that keeps live PTY/agent children across a
  daemon generation change.
- 0-RTT, datagrams and connection migration are disabled in v1; a path change
  reconnects and resyncs.
- SSH is a bootstrap channel only: install, establish identity, start the
  supervisor, enroll the initial administrator. It is never a data transport or a
  fallback.
- The business ALPN is the stable `octarium`, now used by the protocol4
  transport slice; `octarium/3` is retired (see [design.md](design.md) §3).
  This does not by itself implement the remote business link.

### Planes and authority

| Plane | Endpoint | ALPN | Authentication | Authority |
| --- | --- | --- | --- | --- |
| Business | daemon/server UDP 7878 | `octarium` | pinned host SPKI + business mTLS | session, file, workspace, permission, subscription, agent |
| Management | supervisor UDP 7879 | `octarium-admin/1` | pinned host SPKI + management mTLS | deployment only: `status`, `ensure`, `stage`, `activate`, `rollback`, `stop`, `pair`, `renew`, `clients`, `revoke` |
| Local | Unix socket | n/a | owner-only `0600` token | existing local business and local management |
| First init | system OpenSSH | n/a | user's SSH host-key policy | install, probe, start, enroll the initial administrator; no tunnel |

The management endpoint is feature-gated (`remote-admin`) so a local-only
supervisor build need not link QUIC/Tokio. A business certificate, a business
pairing code and any business operation are refused there.

## 2. Identity, trust and enrollment

```mermaid
flowchart TB
    subgraph hostid["Host identity"]
        HK["ECDSA P-256 host key<br/>self-signed X.509 · SAN octarium"]
        PIN["SPKI pin<br/>sha256:..."]
        CA["Client CA<br/>role-scoped issuance"]
        HK --> PIN
        HK --> CA
    end

    subgraph paths["Enrollment paths"]
        SSH["First-init SSH<br/>verified host key<br/>no agent forwarding"]
        CODE["Business pairing code<br/>single use · 10 min<br/>HMAC-SHA256 + TLS exporter"]
        MCODE["Management pairing code<br/>issued by an existing admin"]
    end

    subgraph creds["Client credentials"]
        BC["Business client cert<br/>90 days · renew at 2/3"]
        AC["Management client cert<br/>90 days · renew at 2/3"]
    end

    SSH -->|"read and pin"| PIN
    SSH -->|"initial admin CSR"| AC
    SSH -.->|"optional business CSR"| BC
    CODE -->|"business only"| BC
    MCODE -->|"management only"| AC
    CA --> BC
    CA --> AC
```

- The host key and client CA are generated by first initialization. The host's
  private keys never leave the host and stay `0600`. The same host key/SPKI serves
  both the business and management endpoints, so the client pins one host identity.
- The client stores the host pin and its certificate/key pairs in the macOS
  Keychain (Linux Secret Service or an explicit `0600` fallback).
- A changed SPKI is a terminal identity error until the user re-trusts it out of
  band. A changed SSH host key stops first initialization.
- Business and management roles have separate certificates, allowlists and
  revocation. Losing management authority does not stop an already running daemon
  or existing business access.
- A lost or expired management credential requires the explicit, user-consented
  break-glass first-initialization/recovery flow; normal operation never falls back
  to SSH.

## 3. Connection and stream model

The client opens every stream; the server never initiates one in v1.

```mermaid
flowchart LR
    subgraph conn["One business QUIC connection · ALPN octarium"]
        direction TB
        CTRL["Control stream<br/>first client-initiated bidi<br/>Hello/Ready · Ping/Pong<br/>request.cancel · request.outcome · client.renew"]
        REQ["Request stream<br/>one per call<br/>Request → Result"]
        SUB["Subscription stream<br/>one per subscription<br/>Subscribe → Snapshot/Event/Resync"]
        BULK["Bulk stream<br/>file.read / file.write<br/>Request + Chunk → Result"]
    end

    subgraph server["Server side"]
        direction TB
        CH["Control handler<br/>cancel · outcome · renew · keepalive"]
        DISP["Dispatcher<br/>schema/capability gate<br/>workspace grant<br/>max_in_flight permit"]
        FAN["Subscription registry<br/>bounded queue per subscription"]
        ASM["Chunk assembler<br/>max_chunked_bytes"]
        BACKEND["Business backend<br/>host · service · store"]
    end

    CTRL --> CH
    REQ --> DISP
    SUB --> FAN
    BULK --> ASM --> DISP
    DISP --> BACKEND
    FAN --> BACKEND
```

- There is no cross-stream order. Request IDs correlate results; event cursors
  provide cross-stream order.
- Bulk reuses the request path and the existing chunk frames; no new `FrameKind`
  is introduced for bulk, subscriptions or cancellation. Bulk consumes the same
  in-flight budget as other requests and cannot starve control.
- Control operations are admitted ahead of ordinary requests.
- A stream whose first frame is not the class it was opened for is reset with
  `PROTOCOL_ERROR`. A second control stream is also `PROTOCOL_ERROR`.
- Close and reset codes are diagnostics; they never replace an operation result or
  an outcome lookup.
- A reset or truncated stream before `Result` means `Unknown`, resolved through
  `request.outcome`; it is never reported as success and side-effecting commands
  are never blindly retried.
- Each subscription owns a bounded queue. Overflow emits `Resync`; a blocked
  stream that cannot even write `Resync` is reset with `RESYNC_REQUIRED`. Slow
  readers never block execution or other subscribers.

### Limits

Application limits remain authoritative; QUIC transport parameters are fixed
deployment backstops set before the application handshake.

| Application limit | Value | Transport backstop |
| --- | --- | --- |
| `max_in_flight` | 64 | `max_concurrent_bidi_streams` 384 |
| `max_subscriptions` | 256 | same stream budget |
| `max_control_frame` | 1 MiB | stream receive window 20 MiB |
| `max_bulk_frame` | 16 MiB | stream receive window 20 MiB |
| `max_chunked_bytes` | 64 MiB | connection receive window 128 MiB |
| `max_event_backlog` | 1024 | per-subscription bounded queue |
| `max_request_history` | 4096 | server retention |

## 4. First initialization and paired management

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant SSH as System OpenSSH
    participant S as Supervisor
    participant D as Daemon
    participant T as Task host

    C->>SSH: verify host key · probe · upload signed artifact
    SSH->>S: install supervisor/task-host/daemon artifacts · start · enroll admin CSR
    S-->>C: deployment id · SPKI pin · admin cert · management endpoint
    Note over C,SSH: SSH is not used after initialization
    C->>S: QUIC admin mTLS · ALPN octarium-admin/1
    S-->>C: status · capabilities
    C->>S: stage + activate artifact
    S->>D: start successor in handoff mode
    D->>D: fence old generation · store/listener handoff
    D->>T: attach / replay
    D-->>C: new epoch ready
    C->>D: business QUIC reconnect · Hello/Ready
    C->>D: reacquire leases · resubscribe from cursors
```

- First contact requires an explicit host-key trust decision. The flow never uses
  `StrictHostKeyChecking=no`, never forwards the SSH agent and never reads or
  copies a private key.
- The first SSH flow installs only a pinned, verified artifact: probe before
  transfer, stage under the remote user, activate atomically, retain the previous
  version for rollback.
- The first flow enrolls the initial management administrator and may also enroll
  the business client certificate. Later administrators pair with a single-use
  management code issued over the paired channel.
- After initialization, status, stage, activate, rollback, pairing, renewal and
  revocation all run over the management QUIC endpoint with SSH disabled.
- Supervisor self-update is a separate two-slot transaction staged over the same
  admin channel, not a daemon generation handoff. It must not replace the
  executable serving the current transaction; if safe self-replacement is
  unavailable, the update is reported blocked and uses the consented break-glass
  recovery flow.

## 5. Protocol and crate layering

QUIC replaces the pipe, not the contract. `octarium-protocol` owns framing,
handshake, limits and operation identity; `octarium-wire` owns business DTOs, the
schema window and capabilities. Both stay transport-independent.

```mermaid
flowchart TB
    APPS["Applications<br/>octarium-client · octarium-server / octarium-daemon · octarium-supervisor"]
    LINK["Link and dispatch<br/>BackendLink (UnixLink / QuicLink) · operation dispatcher"]
    CONTRACT["Transport-independent contract<br/>octarium-protocol: frames · handshake · limits · outcomes<br/>octarium-wire: DTOs · schema window · capabilities"]
    TRANSPORT["Transport adapters<br/>octarium-transport: Transport trait · Unix · memory<br/>octarium-quic: quinn 0.11 · rustls 0.23 · Tokio"]
    BOOT["Bootstrap and trust<br/>octarium-bootstrap: LocalPaths/token · RemoteProfile/AdminProfile<br/>SPKI pin · client certificate references"]

    APPS -->|"uses"| LINK
    LINK -->|"uses"| CONTRACT
    TRANSPORT -->|"implements"| CONTRACT
    BOOT -.->|"feeds endpoint + trust"| LINK
    BOOT -.->|"feeds endpoint + trust"| TRANSPORT
```

Arrows point from consumer to provider. Transport adapters implement the
transport-independent contract; the contract never depends on a transport.

- `octarium-transport` stays synchronous and dependency-light; `octarium-quic`
  owns the async runtime and the QUIC/TLS stack, so the local daemon never links
  it.
- `octarium-bootstrap` resolves the endpoint and trust inputs before a transport
  opens. It does not start processes, perform TLS or execute business operations.
- Paired management uses `octarium-management` (planned) for `RemoteAdminProfile`,
  the management request/result envelope and role checks. It may reuse the frame
  codec but does not enter the business operation registry.
- `octarium-ssh` (planned) is first-initialization only: profile, probe, install,
  identity enrollment and diagnostics. It has no tunnel or data path.
- The remote server composes the existing `host`/`service`/`store` backend; it is
  the remote counterpart of the local daemon, not a second business protocol.
- The current wire window is `10..=10`. The protocol version is for framing and
  frame kinds; the wire schema is for payloads. A new business operation is a new
  `OperationName`, not a new `FrameKind`.

## 6. Lifecycle and recovery invariants

| Event | Contract |
| --- | --- |
| Complete `Result` then FIN | the operation's own success or failure |
| Reset or truncated stream before `Result` | `Unknown`; query `request.outcome`; no blind retry |
| Connection loss | reconnect with the pinned identity; `Hello`/`Ready`; compare epoch; resubscribe from cursor |
| Host restart or generation handoff | new epoch; retained outcomes from the old epoch are invalid; client reacquires leases |
| Task-host crash | reported separately; a daemon activation cannot hide it, and live tasks are not silently recreated |
| Graceful shutdown | `GOING_AWAY`; stop admitting, drain to a terminal outcome or deadline, retain unfinished work as `Unknown` |
| Slow subscriber | `Resync` or `RESYNC_REQUIRED`; execution and other subscribers continue |
| Trust failure (SPKI, certificate, role) | terminal; no weaker fallback |
| Schema outside the negotiated window | `Unsupported` with the supported range |
| UDP blocked | reachability diagnostic; no SSH tunnel or TCP fallback |

A hot generation handoff changes the epoch: PTY/agent tasks continue in the task
host, but individual request outcomes that cross the boundary may be `Unknown` and
are not silently retried. The full authority and handoff contract is in
[11-07](../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).

## 7. Explicit non-goals

- SSH tunneling, SSH port forwarding or SSH as the application data transport.
- SSH as the normal post-initialization management/upgrade path; only the explicit
  user-consented break-glass recovery flow may use SSH after initialization.
- TCP/TLS fallback in v1. The seam stays transport-agnostic so a later plan can
  add it without changing the wire contract.
- QUIC 0-RTT application data, QUIC datagrams, HTTP/3 or WebTransport.
- QUIC connection migration in v1.
- Silent or unverified remote installation, root-by-default installation, SSH
  agent forwarding, and multi-user collaboration.
- New business operations beyond what the current wire catalog exposes.
