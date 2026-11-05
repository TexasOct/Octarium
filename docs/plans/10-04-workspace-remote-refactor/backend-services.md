# Backend services: from one crate to a composed daemon

[Plans](../README.md) · [Parent plan](../10-04-workspace-remote-refactor/prd.md) · [Protocol decisions](../10-04-define-remote-protocol/decisions.md)

## Why

`minipi-backend` grew as one library that composes storage, sessions, files,
terminals, git, agents and instrumentation. It is a library of definitions plus a
process-sized composition, not a service. The daemon now owns a backend process
(`apps/minipi-daemon`), so the code that process runs should be split into crates
that own one service each: the daemon composes services, it does not import a
monolith.

This document is the extraction plan. It does not change any contract in
`minipi-api` or any wire message in `minipi-protocol`.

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

Size decides the shape. A module becomes a crate only when it is big enough to
justify its own build unit **and** more than one binary needs it. Everything else
is a module inside the process that runs it.

| Situation | Destination |
| --- | --- |
| Large and shared (store, files, sessions, workspaces) | a workspace crate |
| Small and used by the daemon only (instrumentation, agents, terminal, git) | a module under `apps/minipi-daemon/src/` |
| Small and used by the desktop only (locale policy) | a module under `apps/minipi-desktop/src/` |
| The in-process `Backend` implementation | becomes daemon dispatch; no crate survives it |

Threshold in practice: below ~2,000 lines a module costs more as a crate than it
saves, because every crate adds a manifest, a README, an index row and a check
target.

## Target crates

| Crate (dir) | Owns | Depends on |
| --- | --- | --- |
| `minipi-store` (`crates/store`) | UI metadata, drafts, split store paths, atomic writes | `minipi-api`, `minipi-domain` |
| `minipi-workspaces` (`crates/workspaces`) | Registry, admission tokens, generations | `minipi-api`, `minipi-store` |
| `minipi-backend-files` (`crates/backend-files`) | File reads/writes, revisions, fences | `minipi-api`, `minipi-store`, `minipi-workspaces` |
| `minipi-sessions` (`crates/sessions`) | Session lifecycle, projection, runtime host, scheduling, session log inventory | `minipi-api`, `minipi-domain`, `minipi-store`, `minipi-logging` |

The daemon (`apps/minipi-daemon`) keeps its own modules for the small services and
receives the composition that `LocalBackendOwner` performs today:
`instrumentation`, `agents`, `terminal`, `git`, plus `dispatch` (the wire-facing
replacement for the in-process `Backend` implementation).

The desktop keeps `locale` policy (`apps/minipi-desktop/src/locale.rs`,
`os_locale.rs`): it is 50 lines with a single consumer, so it is not a crate.

## End state

`crates/backend` is deleted. There is no facade crate and no `minipi_backend::*`
path left in the workspace: services own their state, the daemon owns composition,
and the desktop reaches them through the protocol instead of linking the host.

Two things must exist before the crate can be removed:
1. The session/file operation DTOs and dispatch, so the daemon can serve what the
   desktop asks for today.
2. `RemoteBackend` on the client side, so `apps/minipi-desktop` no longer constructs
   `LocalBackendOwner` in-process.

Until both land, `crates/backend` keeps only what has not been extracted yet. Each
move shrinks it; none adds a re-export back into it.

## Rules

- One persistent format has exactly one owning crate. Nothing else opens the
  metadata, drafts or session store directly.
- A service never depends on the daemon and never on a UI crate.
- Cross-service calls use `minipi-api` contracts or the owning service's public
  API, never a shared internal module.
- `minipi-agent-protocol` stays independent; `minipi-acp`, `minipi-codex` and
  `minipi-pi` still depend on `crates/backend`, so the agent set lives in
  `minipi-builtin-agents` until those runtimes stop depending on it.
- A moved module is not re-exported from `crates/backend`. Callers import the new
  owner directly; a compatibility re-export would keep the facade alive.
- Every step keeps the workspace green: `cargo ck`, `cargo ckt`,
  `cargo nextest run -p <crate>` and the README/code-index rows move in the same
  change.

## Order

Leaves first, so each step deletes code instead of creating a cycle.

| Step | Move | Green gate |
| --- | --- | --- |
| 1 | `persistence` → `crates/store` | store, draft and path tests |
| 2 | `workspaces` → `crates/workspaces` | registry and admission tests |
| 3 | `files` → `crates/backend-files` | file fence and save tests |
| 4 | `sessions` → `crates/sessions` | session lifecycle, projection and queue-control tests |
| 5 | `instrumentation`, `agents`, `terminal`, `git` → daemon modules | their tests move with them; `LocalBackendOwner` keeps calling them |
| 6 | `backend` module splits into dispatch groups inside the daemon | `crates/backend/tests` |
| 7 | delete `crates/backend` once the desktop is a protocol client | full workspace gate |

Step 5 needs the allocator move first: `try_allocate_service_id` lives in
`crates/backend/src/backend.rs` and `git` calls it, so it moves to
`minipi-api::identity` when `git` leaves the crate.

## Progress

| Date | State |
| --- | --- |
| 2026-11-05 | Daemon owns the backend process: store, agents, owner, `backend.info`, drained shutdown. |
| 2026-11-05 | Sessions extracted: `sessions.rs` + `sessions/**` moved to `minipi-sessions` (`crates/sessions`). The session log inventory moved with it (step 5 keeps only `agents`, `terminal`, `git`): the cluster uses 22 of its 37 public event/context items and the inventory is one validated list, so splitting it would duplicate specs and change the validated workspace inventory. The backend aliases both internally (`pub(crate) use minipi_sessions as sessions;`, `pub(crate) use minipi_sessions::instrumentation;`); `AgentDirectory` reaches the scheduler through the `SessionAgentDirectory` trait the backend implements. The crate is `minipi-sessions`, not the earlier `minipi-backend-sessions` placeholder. |
| 2026-11-05 | Locale policy left the backend: it is 50 lines with one consumer, so it lives in `apps/minipi-desktop/src/locale.rs` + `os_locale.rs`. `crates/backend` no longer re-exports it or depends on `sys-locale`, and no `minipi-settings` crate exists. |
