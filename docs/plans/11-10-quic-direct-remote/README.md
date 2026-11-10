# QUIC-direct remote host, first-time SSH initialization and flexible wire schema

Status: design proposal. The schema-window foundation and the first QUIC internal lane
slice (control/request/subscription) are implemented (2026-11-10); business dispatch,
bulk policy, the server/client applications, first SSH initialization and paired
management are not. The shared protocol, public types and cross-task coupling are
frozen in [contracts.md](contracts.md), so tasks may implement against them with
mocks and fixtures. Production installation, artifact activation and real-host
contact are not authorized by this document. The old `10-04-*` remote tasks have
been deleted. Their retained first-initialization, protocol, server-composition
and recovery content now lives
in [tasks/00-index.md](tasks/00-index.md), with accepted reference material under
[reference/](reference/). The SSH **first-initialization** scope is retained; the
tunnel, SSH-as-transport and SSH-for-every-upgrade scope is not.

## Direction

Remote business and management use QUIC:

- QUIC v1 with TLS 1.3, a stable business ALPN, a separate management ALPN, and a
  host identity pinned by SPKI.
- SSH is the **first-initialization channel only**: install artifacts, establish
  identity, start the supervisor and enroll the initial administrator. After that,
  management and upgrades use paired management QUIC. SSH is never a data transport,
  there is no SSH tunnel, and there is no TCP fallback in v1. Local mode keeps the
  Unix-domain socket.
- Business enrollment uses a short-lived pairing code. The first SSH flow may enroll
  the business and management credentials directly; later administrators pair over
  the management channel. A business pairing code never grants management authority.
- Payloads evolve through a negotiated wire-schema window and per-operation
  capabilities, not an exact `WIRE_SCHEMA_VERSION` match.

The architectural seam does not change: a transport moves complete protocol frames,
`octarium-protocol` owns framing and handshake, and `octarium-wire` owns business
DTOs. QUIC is a new implementation of that seam, not a second protocol.

## Reading order

| File | Use |
| --- | --- |
| [prd.md](prd.md) | Requirements, acceptance criteria and scope |
| [contracts.md](contracts.md) | Frozen protocol surface, public types, task coupling, agent-owned interior and schedule policy |
| [architecture.md](architecture.md) | Visual target: process/transport topology, identity, streams, first initialization and crate layering |
| [design.md](design.md) | First initialization/trust, paired management, streams, schema, client/server composition |
| [decisions.md](decisions.md) | Accepted design decisions and consequences |
| [quic-selection.md](quic-selection.md) | Library/version selection, rejected alternatives and dependency-spike checklist |
| [implement.md](implement.md) | Phased delivery, write ownership and gates |
| [tasks/00-index.md](tasks/00-index.md) | Parallel subagent task split, dependency graph and exclusive write scopes |
| [Wire schema contract](wire-schema.md) | The compatibility rules this plan implements |

## Scope boundaries

In scope: QUIC transport, first SSH initialization, paired remote management,
enrollment and identity, server acceptor, client link, wire-schema window and
capabilities, recovery, diagnostics and conformance.

Lifecycle ownership is split: this plan owns QUIC transport, first SSH
initialization and remote reattach, while
[11-07](../11-07-unified-daemon-management/design.md) owns the supervisor,
task-host and hot generation handoff contract. Local Unix mode does not use the
remote acceptor but follows the same supervisor/task-host lifecycle.

Out of scope: SSH tunneling or SSH as an application transport, SSH as the normal
post-initialization management/upgrade path, TCP fallback, 0-RTT, QUIC datagrams,
HTTP/3, multi-user collaboration, and silent/unverified remote installation. The
explicit user-consented break-glass recovery flow is the only SSH exception after
initialization.

## Relationship to earlier plans

| Plan | Disposition |
| --- | --- |
| [Unified daemon management](../11-07-unified-daemon-management/design.md) | Lifecycle authority. This plan uses its resident business-blind supervisor, task host and hot generation handoff for local and remote upgrades; it does not define a second lifecycle model. |
| [Protocol contract](tasks/01-protocol-contract.md) | Carries the accepted envelope, limits, operation/outcome, cursor and file-revision rules; normative decisions are in [reference/protocol-decisions.md](reference/protocol-decisions.md). |
| [First-initialization SSH](tasks/03-first-init-ssh.md) | Carries S1-S4/S6 from the deleted SSH task; tunnel S5 and SSH-for-every-upgrade are not retained. |
| [Daemon server](tasks/05-daemon-server.md) | Carries the deleted TCP host's server composition, dispatcher, subscription fan-out and conformance scenarios; TCP/TLS itself is not retained. |
| [Client link and recovery](tasks/06-client-link.md) | Carries the deleted QUIC recovery task's stream mapping, cursor and unknown-outcome rules. |

All old `10-04-*` remote task documents are deleted. Protocol reference material
is under [reference/](reference/); the two legacy planning supplements are in the
[10-04 archive reference](../../../.archive/10-04-extract-backend-capabilities/reference/).
Neither is an active task.

## Current code baseline

`crates/transport` implements Unix and in-memory lanes; `crates/protocol` owns the
v3 frame/handshake envelope and the 8..=8 wire-schema range; `crates/wire` checks the
schema window and advertises it in capabilities; `crates/octarium-bootstrap` owns the
local socket/token profile and the future remote host/pin profile; `crates/octarium-quic`
implements the endpoint, identity pinning, optional client authentication, the control
handshake and independent request/subscription lanes; `apps/octarium-client` has a
single-lane remote driver. Business dispatch, bulk policy, the server executable,
first SSH initialization, paired management and the enrollment UI do not exist yet.
The plan starts from that baseline and does not pretend the TCP plan was delivered.
