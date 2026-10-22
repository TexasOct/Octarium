# Refactor Cargo workspace and remote Pi host

## Goal

Preserve the desktop application's local behavior while reorganizing it into a Cargo workspace, then reuse its headless capabilities for authenticated remote Pi execution and host-file access.

This parent owns the requirement set, child-task map, and integration acceptance. It is not a product-code implementation target.

## Background

The user requested a workspace-first plan with target file trees, later TCP/TLS and QUIC communication, and consideration of SSH-assisted host authentication and installation. The user now authorizes Trellis planning-task creation. Implementation has not been authorized by this request.

At original planning the checkout contained one Cargo package. It now has seven:
desktop, API, Domain, Pi, Backend, i18n and UI. The first structural child is
archived with qualified automated acceptance; Backend extraction is accepted and
completed by the user (see its [archived PRD](../../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria)).
Remote protocol, TCP/TLS, QUIC and SSH children remain planning. Historical
source evidence is in `research/current-source-map.md`; the current architecture
discussion is preserved in [the modular/multi-Agent supplement](research/modular-multi-agent-direction.md).

## Requirements

- R1: Complete the local Cargo workspace migration before starting backend-ownership or network behavior changes.
- R2: Preserve desktop launch, retained sessions, dormant history opening, composer selection, file editing/drafts, workspace switching, dock persistence, Markdown selection, and native close behavior.
- R3: Organize Rust modules as `foo.rs` with children in `foo/`; retain `lib.rs` and `main.rs` as crate roots.
- R4: Keep headless capabilities buildable/testable without GPUI and preserve existing test assertions and resources across package boundaries.
- R5: Support local operation and a later remote host that owns Pi execution and contained files, with explicit state and lifetime ownership.
- R6: Use a common application protocol over TCP + TLS and QUIC, including authentication, bounded queues, request outcome tracking, event recovery, and version-checked file saves.
- R7: Keep disconnect, panel close, subscription cancellation, and stopping Pi distinguishable.
- R8: Plan SSH-assisted verified host setup, user-scoped installation/upgrade, credential enrollment, and TCP tunnel mode without forwarding or copying private SSH keys.
- R9: Preserve unrelated staged, unstaged, and untracked work and current dependency resolution during each migration batch.
- R10: Decompose each delivery stage into assignable work packages with explicit prerequisites, permitted parallel combinations, exclusive file ownership, integration order, verification and rollback boundaries.

## Child requirement map

| Child | Requirement ownership | Prerequisite |
| --- | --- | --- |
| `10-04-split-cargo-workspace` | R1-R4, R9; first six-package workspace | None beyond a fresh source/test baseline and planning review |
| `10-04-extract-backend-capabilities` | R2, R4-R5, R7; Backend API and UI capabilities | Workspace child accepted |
| `10-04-define-remote-protocol` | R5-R8; independent network contract | Backend API child accepted |
| `10-04-implement-remote-tcp-host` | R5-R7; server, TCP/TLS, RemoteBackend | Backend API and protocol children accepted |
| `10-04-add-quic-recovery` | R6-R7; QUIC and recovery conformance | TCP/TLS child accepted |
| `10-04-ssh-host-bootstrap` | R8; host setup and distribution | TCP/TLS server artifact/readiness contract accepted; QUIC is not required for tunnel mode |

## Acceptance Criteria

- [ ] AC1: The first child delivers six intended packages, a working root desktop launch, and GPUI-free headless dependency graphs.
- [ ] AC2: Existing local behavior and serialized metadata remain compatible through the structural migration, with source/resource/test inventories and regression evidence.
- [ ] AC3: Local and remote adapters expose the same service operations, while UI and network transport remain independently owned.
- [ ] AC4: Both transports satisfy the protocol's authentication, request, event, file-version, cancellation, and resource-limit contracts.
- [ ] AC5: Remote disconnection preserves server execution according to its accepted retention policy; unknown command outcomes are represented accurately.
- [ ] AC6: SSH setup verifies host identity, preserves user data during upgrade/rollback, and supports loopback TCP/TLS forwarding with enrolled application credentials.
- [ ] AC7: Each child has independent verification evidence before final parent integration review; hierarchy alone never substitutes for prerequisite acceptance.
- [ ] AC8: The execution plans cover every child with an acyclic work-package dependency map; concurrent packages have disjoint write ownership, and every shared-contract change and child acceptance has a named integration owner.

## Out of scope for the first child

- New network dependencies, wire schemas, SSH installation, server listeners, and changes to process ownership.
- Package-version upgrades, restoration of removed vendor patches, and unrelated feature fixes.
- Multi-user collaborative editing, account synchronization, and HTTP-based application communication.

## Planning status

This parent remains `planning` as the integration/roadmap owner. Its structural
child is archived, Backend extraction is `completed` (user accepted B1–B5), and four remote children
remain `planning`. Original AC1–AC8 stay unchecked: structural archival did not
complete native AC-W1/AC-W6 or this parent's integration acceptance.

The latest discussion proposes splitting business logic and UI and introducing
an Agent-neutral driver seam before further extraction. Pi remains the first
driver; a real second Agent is undecided. The supplement records this proposal
for review; it does not authorize new implementation or alter the current
Backend task's approved source lease.
