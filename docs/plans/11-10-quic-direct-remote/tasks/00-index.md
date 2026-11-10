# Remote execution task split

Status: implementation task index derived from the plan contracts. One subagent
owns one task document; the integration owner owns shared files.

## Goal

Deliver QUIC-direct remote business access, first-time SSH initialization, paired
management QUIC, task-host-backed hot generation handoff, and client reattachment
without reintroducing a second lifecycle owner.

## Worker context budget

Minimum read for a task:

1. [../contracts.md](../contracts.md) — frozen surface; read only the sections
   named by the task's Frozen boundary.
2. This index — task table, write scope and wave.
3. The task document — deliverables, acceptance and task-specific prohibitions.

Reference only when the task names a section: [../README.md](../README.md),
[../design.md](../design.md), [../decisions.md](../decisions.md),
[../implement.md](../implement.md), [../wire-schema.md](../wire-schema.md),
[../quic-selection.md](../quic-selection.md), [../architecture.md](../architecture.md).

Do not load the whole plan for a single task. If a task and a frozen contract
disagree, stop and ask the integration owner; do not invent a third contract.

Task card shape: Status → Goal → Owns → Frozen boundary → Deliverables →
Acceptance → Do not → Handoff. Keep protocol detail in
[../contracts.md](../contracts.md); do not duplicate it in the task doc.

## Execution graph

```mermaid
flowchart LR
    T01["01 protocol"] --> T02["02 QUIC transport"]
    T01 --> T05["05 daemon server"]
    T01 --> T06["06 client link"]
    T02 --> T03["03 first-init SSH"]
    T02 --> T04["04 paired admin"]
    T02 --> T05
    T02 --> T06
    T04 --> T03
    T04 --> T07["07 task host + handoff"]
    T05 --> T06
    T05 --> T07
    T06 --> T07
    T03 --> T08["08 acceptance"]
    T04 --> T08
    T05 --> T08
    T06 --> T08
    T07 --> T08
```

Dependency edges mean the frozen input is available, not that the upstream code is
complete. A task may start with mocks/fixtures; implementation acceptance still
requires the real integration.

## Task table

| ID | Document | Exclusive write scope | Starts when |
| --- | --- | --- | --- |
| 01 | [01-protocol-contract.md](01-protocol-contract.md) | `crates/protocol`, `crates/wire`, `wire-schema.md`, `reference/protocol-decisions.md` | Immediately |
| 02 | [02-quic-transport.md](02-quic-transport.md) | `crates/quic` | 01 planning surface frozen |
| 03 | [03-first-init-ssh.md](03-first-init-ssh.md) | `crates/ssh`, `apps/octarium-client/src/setup.rs`, `apps/octarium-client/src/ipc/enroll.rs` | 01, 02 and the 04 admin profile/DTO planning surface frozen |
| 04 | [04-paired-admin.md](04-paired-admin.md) | `crates/management`, `apps/octarium-supervisor/src/admin.rs`, `crates/bootstrap/src/remote.rs`, `apps/octarium-client/src/ipc/admin.rs` | 01, 02 planning surface frozen |
| 05 | [05-daemon-server.md](05-daemon-server.md) | `apps/octarium-server` | 01, 02 planning surface frozen |
| 06 | [06-client-link.md](06-client-link.md) | `apps/octarium-client/src/ipc/link.rs`, `quic.rs`, `connection.rs` | 01, 02 planning surface frozen; server operation seam can be mocked |
| 07 | [07-task-host-hot-update.md](07-task-host-hot-update.md) | `crates/task-host`, `apps/octarium-task-host`, `crates/supervisor`, `apps/octarium-supervisor/src/lifecycle.rs`, `apps/octarium-daemon/src/backend/` | 04 activate contract; can start task-host extraction after 01 |
| 08 | [08-acceptance.md](08-acceptance.md) | `crates/client-daemon-tests/tests/remote_*`, `acceptance.md`, operator docs | All implementation tasks report ready |

Tasks 02, 03, 04, 05, 06 and 07 may run concurrently after their stated planning
surface is frozen, because their write scopes are disjoint. 03 waits for the 04
profile/DTO planning surface, not for the full admin endpoint. 07 may build the
task host before 04/05 finish, but cannot claim handoff acceptance without them.

## Integration owner

The integration owner is the only writer of:

- root `Cargo.toml`, `Cargo.lock` and workspace membership;
- shared crate/app `lib.rs`/`main.rs` exports and module registration;
- `apps/octarium-supervisor/src/main.rs`;
- `apps/octarium-client/src/ipc.rs`;
- `crates/bootstrap/src/lib.rs`;
- `docs/plans/11-10-quic-direct-remote/contracts.md` (frozen surface; changes via
  the contract-change process);
- `docs/plans/README.md`, `docs/plans/current-status.md` and this index.

Workers send import/export/Cargo requests to the integration owner. A worker must
not edit another task's files, even to fix a compile error; report the blocker.

## Frozen boundary and agent autonomy

Normative surface: [../contracts.md](../contracts.md). Freeze has two levels:
planning freeze (public surface fixed; implement with mocks) and implementation
freeze (public shape + tests + integration-owner handoff).

Freeze points: 01 protocol/wire; 02 QUIC API; 04 admin profile/DTO; 05 server
dispatch seam; 07 task-host attach/replay + handoff states.

Agent-owned: internal module layout, algorithms, non-exported data structures, test
organization, implementation order and time estimates. Each task has at least 30%
internal slack; each wave has an integration buffer. Change a frozen item only via
[../contracts.md](../contracts.md#8-change-control); never fork a parallel type or
second protocol.

## Shared-file and command rules

- Read `AGENTS.md` and the task document before editing.
- Use scoped checks only: `cargo ck -p <crate>`, `cargo ckt -p <crate>`,
  `cargo nextest run -p <crate> --lib`.
- Never run `cargo clean`, workspace-wide Clippy/tests, or `cargo fmt --all`.
- Do not edit unrelated user changes in the worktree.
- Keep management operations deployment-only. A task that adds a business
  operation to the supervisor endpoint fails review.
- Report at completion: changed paths, tests run, contract changes, blockers.

## Migrated content

Old `10-04-*` content moved to the task docs. The two retained planning
supplements are in the
[10-04 archive reference](../../../../.archive/10-04-extract-backend-capabilities/reference/);
provenance is not required reading.

## Subagent launch template

Give one subagent the task document plus the contract sections named in its Frozen
boundary:

```text
You are worker <ID> for docs/plans/11-10-quic-direct-remote/tasks/<doc>.
Read AGENTS.md, the contracts.md sections named in the task, and the task document.
Respect the exclusive write scope; do not edit shared files or other tasks.
Run only scoped checks; report paths, tests, contract changes and blockers.
```

Parallel launch order:

1. Start 01 alone; freeze the protocol/wire surface in [../contracts.md](../contracts.md).
2. After 01 freezes, start 02. Once 02's public API (including the management ALPN
   builder) is frozen, start 04, 05 and 06 in parallel against that API. 05 and 06
   may use mocks/fixtures for 01/02 inputs that are still being implemented.
3. Start 03 after 04's profile/DTO freeze. 07 may start task-host extraction after
   01 freezes, but may not claim handoff acceptance before 04's activate contract,
   05's daemon seam and 06's reattach are integrated.
4. Start 08 after 03-07 report ready; 08 may prepare isolated fixtures earlier.

Each wave has an integration buffer before the next wave starts. The buffer is for
replacing mocks with real producers, running scoped checks and resolving contract
questions; it is not extra scope.

## Definition of done

A task is done only when its document's acceptance items pass, its scoped checks
are recorded, it implements the frozen surface in
[../contracts.md](../contracts.md) without a parallel type, its contract changes
are linked and approved, and the integration owner has accepted the shared-file
handoff. Planning-only completion or a green build alone is not acceptance.
