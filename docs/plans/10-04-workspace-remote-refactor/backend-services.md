# Backend services: from one crate to a composed daemon

[Plans](../README.md) · [Parent plan](../10-04-workspace-remote-refactor/prd.md) · [Protocol decisions](../10-04-define-remote-protocol/decisions.md)

## Why

`octarium-backend` grew as one library that composes storage, sessions, files,
terminals, git, agents and instrumentation. It is a library of definitions plus a
process-sized composition, not a service. The daemon now owns a backend process
(`apps/octarium-daemon`), so the code that process runs should be split into crates
that own one service each: the daemon composes services, it does not import a
monolith.

This document is the extraction plan. It does not change any contract in
`octarium-api` or any wire message in `octarium-protocol`.

## Measured starting point

`crates/backend/src/*/` (files and lines, excluding the root re-export modules):

| Module | Files | Lines | What it owns |
| --- | ---: | ---: | --- |
| `backend` | 80 | 47,960 | Backend implementation: requests, snapshots, subscriptions, session operations |
| `sessions` | 46 | 16,413 | Session lifecycle, projection refresh, persistence timing |
| `app` | 28 | 14,798 | Composition: `LocalBackendOwner`, host bootstrap, config, capabilities |
| `persistence` | 26 | 9,795 | UI metadata store, drafts, split store paths |
| `files` | 17 | 7,737 | File reads/writes, revisions, fences |
| `workspaces` | 10 | 3,454 | Workspace registry and admission |
| `terminal` | 8 | 1,730 | Terminal agent admission and tracks |
| `agents` | 4 | 1,432 | Agent directory and catalog plumbing |
| `git` | 5 | 1,392 | Repository inspection |
| `instrumentation` | 3 | 1,135 | Tracing and counters |
| `settings` | 3 | 91 | Settings projection |

Total: ~106k lines in one crate, one test-support feature, one compile unit.

## Rule: crate or module

Size decides the shape, and a second consumer overrides size. A module becomes a
crate when it is big enough to justify its own build unit, or when another crate
needs it; everything else is a module inside the process that runs it.

| Situation | Destination |
| --- | --- |
| Large and shared (store, sessions, host, service) | a workspace crate |
| Needed by another crate but small (agents, telemetry, git) | a workspace crate, because the consumer lives elsewhere |
| Used by one process only and small (terminal, locale policy) | a module inside that process (`apps/octarium-desktop/src/`) |
| The in-process `Backend` implementation | becomes `octarium-service`; the daemon calls it, no facade survives |

Threshold in practice: below ~2,000 lines a module costs more as a crate than it
saves — unless another crate needs it. `agents` (2,656 including tests) and
`telemetry` (1,839) are under the line but cannot stay behind: `octarium-sessions`
calls them, so leaving them in the backend would make the session crate depend on
the crate it is replacing.

## Target crates

| Crate (dir) | Owns | Depends on |
| --- | --- | --- |
| `octarium-store` (`crates/store`) | UI metadata, drafts, split store paths, workspace registry, file revisions/fences | `octarium-api`, `octarium-domain` |
| `octarium-git` (`crates/git`) | Git controller, diff parsing, commit inspection, real-repository tests | `octarium-api` |
| `octarium-agents` (`crates/agents`) | `AgentDirectory`: which agents exist, session bindings, settings snapshot | `octarium-agent-protocol`, `octarium-api`, `octarium-store` |
| `octarium-telemetry` (`crates/telemetry`) | Backend evidence: event specs, field inventory, service context | `octarium-api`, `octarium-logging` |
| `octarium-sessions` (`crates/sessions`) | Session lifecycle, projection, persistence timing | `octarium-api`, `octarium-agents`, `octarium-store`, `octarium-telemetry` |
| `octarium-host` (`crates/host`) | Composition, admission, rebind, execution reservations, shutdown, `RuntimeDependencies` | `octarium-api`, `octarium-agents`, `octarium-service`, `octarium-store` |
| `octarium-service` (`crates/service`) | The `Backend` state machine: dispatch, queue, opening, release, permissions, inspection | `octarium-api`, `octarium-agents`, `octarium-sessions`, `octarium-store`, `octarium-telemetry` |

`persistence`, `workspaces` and `files` cannot leave one at a time: `workspaces`
uses `persistence` 29 times, `persistence` uses `workspaces` 21 times and `files`
12 times. They are one state layer (21k lines) and move as one crate.

The daemon (`apps/octarium-daemon`) keeps only what belongs to the process: `main`
(socket, signals, accept loop), `dispatch` (the wire-facing replacement for the
in-process `Backend` implementation), and `host.rs` wiring, which builds the
`octarium_host` owner around the `octarium_service` worker. `terminal` leaves the
backend for `apps/octarium-desktop/src/workspaces/terminal/`: PTY spawn is
client-side and the backend only admits it.

The desktop keeps `locale` policy (`apps/octarium-desktop/src/locale.rs`,
`os_locale.rs`): 50 lines with a single consumer, so it is not a crate.

## End state

`crates/backend` is gone. There is no facade crate and no `octarium_backend::*`
path left in the workspace: each service owns its state (`octarium-store`,
`octarium-agents`, `octarium-telemetry`, `octarium-sessions`, `octarium-service`), the
daemon owns composition through `octarium-host` + `octarium-service`, and the last
module the crate held — PTY ownership and the terminal agent lifecycle — lived
beside the workspace view in `apps/octarium-desktop/src/workspaces/terminal/`.

Two things were required before the crate could be removed:
1. The session/file operation DTOs and dispatch, so the daemon can serve what the
   desktop asks for today. It landed as `octarium-api` operations dispatched by
   `octarium-service`.
2. `RemoteBackend` on the client side, so `apps/octarium-desktop` no longer
   constructs `LocalBackendOwner` in-process. This one did not block the
   deletion: in-process composition moved to the `octarium-host` crate, so the
   desktop links a real crate instead of a facade. Routing the desktop through
   the daemon protocol remains open work.

While the crate existed it kept only what had not been extracted yet. Each move
shrank it; none added a re-export back into it.

## Rules

- One persistent format has exactly one owning crate. Nothing else opens the
  metadata, drafts or session store directly.
- A service never depends on the daemon and never on a UI crate.
- Cross-service calls use `octarium-api` contracts or the owning service's public
  API, never a shared internal module.
- `octarium-agent-protocol` stays independent; the agent set lives in
  `octarium-builtin-agents` so no facade crate has to know about it.
- A moved module is not re-exported from `crates/backend`. Callers import the new
  owner directly; a compatibility re-export would keep the facade alive.
- Every step keeps the workspace green: `cargo ck`, `cargo ckt`,
  `cargo nextest run -p <crate>` and the README/code-index rows move in the same
  change.

## Order

Leaves first, so each step deletes code instead of creating a cycle.

| Step | Move | Green gate |
| --- | --- | --- |
| 1 | `persistence` + `workspaces` + `files` → `crates/store` | store, draft, registry and file-fence tests |
| 2 | `git` → `crates/git` | controller and real-repository tests |
| 3 | `agents` → `crates/agents` | agent directory tests |
| 4 | `instrumentation` → `crates/telemetry` | event inventory tests |
| 5 | `sessions` → `crates/sessions` | session lifecycle and projection tests |
| 6 | `app` → `crates/host` | host, binding, reservations and shutdown tests |
| 7 | `backend` → `crates/service` (package `octarium-service`; the old module name disappears) | the moved backend tests, unchanged |
| 8 | daemon composes `octarium-host` + `octarium-service`; `dispatch` answers more than `backend.info` | daemon end-to-end tests |
| 9 | `terminal` → `apps/octarium-desktop/src/workspaces/terminal/` | PTY tests move with it |
| 10 | delete `crates/backend` once the desktop is a protocol client | full workspace gate |

During a move, `crates/backend` keeps a `pub(crate) use octarium_store as persistence;`
style alias so call sites inside the crate do not churn; the alias is deleted with
the crate. Consumers outside the crate import the new crate directly — no public
re-export, ever.

## Parallel execution

Lanes run in separate git worktrees and merge into `main` after each is green,
because every lane touches `Cargo.toml`/`Cargo.lock`. Observed order:
`refactor/store` (step 1), `refactor/service-id` (the allocator that unblocked
step 2), `refactor/git` (step 2), `refactor/sessions` (step 5).

Steps 3 and 4 are forced before 5: `sessions/service.rs` calls `agents`, and
`sessions/**` calls `telemetry` 32 times. Steps 6 and 7 are sequential: `host`
constructs the worker at `app/backend_host.rs:507-513`, so `service` can only
leave once that constructor is a parameter. The daemon then passes
`octarium_service`'s constructor in and `dispatch` routes `OperationRequest`s to it.

## Progress

| Date | State |
| --- | --- |
| 2026-11-05 | Daemon owns the backend process: store, agents, owner, `backend.info`, drained shutdown. |
| 2026-11-05 | ServiceId allocation moved to `octarium_api::identity` (`allocate_service_id`, `allocate_service_id_or_panic`); the backend keeps delegating signatures, so `git` can leave the crate next. |
| 2026-11-05 | Locale policy left the backend: it is 50 lines with one consumer, so it lives in `apps/octarium-desktop/src/locale.rs` + `os_locale.rs`. `crates/backend` no longer re-exports it or depends on `sys-locale`, and no `octarium-settings` crate exists. |
| 2026-11-05 | `git` left the backend as the `octarium-git` crate (controller, parser, commit inspection and real-repository tests). The backend keeps only a crate-private `git` alias; consumers import `octarium_git` directly, and the controller allocates its `ServiceId` through `octarium_api::identity`. |
| 2026-11-05 | `git` merged as `octarium-git` (33/33 tests). Plan revised: `sessions`, `agents` and `telemetry` stay separate crates, `host` and `service` are separate crates, and the remaining backend module becomes `octarium-service`. |
| 2026-11-05 | `sessions` left the backend as `octarium-sessions` (projection, runtime host, scheduling, queue custody); `agents` and `instrumentation` moved to `octarium-agents` / `octarium-telemetry` in the same wave, so the sessions crate imports both instead of copying them. |
| 2026-11-05 | `service` left the backend as `octarium-service` (`crates/service`): request dispatch, queue, opening, release, permissions, inspection and `desktop_capabilities` (now `capabilities::desktop()`). The backend keeps `app`, `terminal` and the test trees behind a crate-private `backend` alias; no `octarium_backend::backend` path remains. |
| 2026-11-05 | Steps 3–10 closed: `terminal` moved to `apps/octarium-desktop/src/workspaces/terminal/` (parent module plus `environment`, `instrumentation`, `managed`, `wait`, `tests`), `agents_owner_tests` moved to `crates/host/src/tests/`, `instrumentation_tests` moved to `crates/service/src/instrumentation_tests.rs`, and `crates/backend` was deleted with its workspace dependency, feature propagation and docs rows. `grep -rn "octarium_backend\|octarium-backend" --include=*.rs --include=*.toml` finds no crate reference. |
| 2026-11-05 | `app` left the backend as `octarium-host` (`crates/host`): composition (`LocalBackendOwner`, `RuntimeDependencies`, `StartupConfig`), workspace acquisition/admission, execution reservations, rebind and shutdown. The backend keeps `terminal` and crate-private aliases (`octarium_host as app`) and is scheduled for deletion once `terminal` moves to the desktop. |
