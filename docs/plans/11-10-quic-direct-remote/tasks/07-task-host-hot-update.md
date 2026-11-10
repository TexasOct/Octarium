# 07 — Task host and hot generation handoff

Status: wave A for task-host extraction; handoff acceptance waits for 04/05/06.

## Goal

Keep live PTY and agent child processes alive while the daemon generation is
replaced. The supervisor stays business-blind; the task host owns execution custody;
the daemon owns the store and business protocol; the client reacquires business
control after the epoch changes.

## Owns

Exclusive: `crates/task-host/` (new), `apps/octarium-task-host/` (new),
`crates/supervisor/` (new), `apps/octarium-supervisor/src/lifecycle.rs`,
`apps/octarium-daemon/src/backend/`, this task.

Read-only: `apps/octarium-supervisor/src/admin.rs` (04), `apps/octarium-server`
(05), `apps/octarium-client/src/ipc/link.rs` (06), existing `backend/pty.rs` and Pi
runtime until the extraction seam is agreed.

## Frozen boundary

[../contracts.md](../contracts.md) §5, §7, §8; [11-07 §4/§9.1](../../11-07-unified-daemon-management/design.md#91-hot-generation-handoff).
Inputs: 01 types, 04 activate contract, 05 daemon seam.

- **Task host:** owns PTY masters, agent children, pipes and bounded event buffers;
  private owner-only attach/replay; never opens the store, serves the client protocol
  or decides permissions; backpressure, never silently drops output.
- **Supervisor:** owns process lifetime, generation/artifact pointer, journal and
  crash budget; starts/watches the task host and daemon; never speaks the task-host
  or business protocol; never opens the store.
- **States:** `stage`, `successor`, `fence`, `store/listener handoff`, `attach`,
  `publish`, `commit`, `rollback`.
- Agent-owned: buffer implementation, PTY extraction, attach mechanics, tests.
  Time/sequencing: §9. Change: §8.

Migration note: the M1 `serve_local` owner lives in
`crates/daemon-manager/src/supervisor.rs`. This task may propose extracting it into
`crates/supervisor`; the integration owner performs module/export/dependency changes.
Do not run two restart owners during migration.

## Deliverables

1. Task host: stable task/terminal identity, attach/detach, cursor replay,
   input/resize/signal, wait/exit, bounded buffers/backpressure and crash diagnostics.
2. Daemon reattach: replace direct PTY/agent ownership with task-host custody,
   reattach after start/handoff, replay from the last cursor, no duplicate spawn.
3. Supervisor lifecycle: generation journal, atomic artifact pointer, process
   handles/crash budget, the handoff states above and no business operation names.
4. Handoff: old daemon fences/checkpoints; listener/store boundary transferred;
   successor revalidates the store and attaches; new epoch published; client
   reconnects/reacquires; old generation exits and previous artifact is retained.
5. Failure/rollback: before store commit the old generation resumes and the task host
   reattaches; after commit exactly one writer; incompatible migration reports
   recovery-required; a handoff deadline is not a kill deadline.
6. Tests: live PTY/agent survives a swap with the same process identity and
   continuous output; failed successor rolls back without killing tasks; duplicate
   attach does not spawn; store lock stays single-writer; management rejects business
   operations.

## Acceptance

- A live PTY and a live agent task continue across a daemon generation swap.
- The client reconnects, reacquires leases and resubscribes from cursors.
- The old generation exits only after commit; rollback restores it without a second
  writer.
- The supervisor never opens the store or reads session/PTY data.
- Task-host crash is reported separately and cannot be hidden by an activation.
- `cargo ck -p octarium-task-host -p octarium-supervisor -p octarium-daemon` and
  scoped nextest pass.

## Do not

- Do not put lifecycle logic in the client or a shell script.
- Do not let the supervisor perform business operations.
- Do not auto-adopt old client leases or claim hot update without the task host.

## Handoff

Freeze the task-host attach protocol and generation state machine for 08.
