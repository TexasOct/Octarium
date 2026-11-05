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
| `minipi-store` (`crates/store`) | UI metadata, drafts, split store paths, workspace registry, file revisions/fences | `minipi-api`, `minipi-domain` |
| `minipi-backend-sessions` (`crates/backend-sessions`) | Session lifecycle, projection, persistence timing | `minipi-api`, `minipi-store` |

`persistence`, `workspaces` and `files` cannot leave one at a time: `workspaces`
uses `persistence` 29 times, `persistence` uses `workspaces` 21 times and `files`
12 times. They are one state layer (21k lines) and move as one crate; splitting
them further would need shared key/value types first, which is not worth a
separate crate while the daemon is the only process reading them.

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
| 1 | `persistence` + `workspaces` + `files` → `crates/store` | store, draft, registry and file-fence tests |
| 2 | `sessions` → `crates/backend-sessions` | session lifecycle and projection tests |
| 3 | `instrumentation`, `agents`, `terminal`, `git` → daemon modules | their tests move with them; `LocalBackendOwner` keeps calling them |
| 4 | `backend` module splits into dispatch groups inside the daemon | `crates/backend/tests` |
| 5 | delete `crates/backend` once the desktop is a protocol client | full workspace gate |

During a move, `crates/backend` keeps a `pub(crate) use minipi_store as persistence;`
style alias so call sites inside the crate do not churn; the alias is deleted with
the crate. Consumers outside the crate (the desktop today) import the new crate
directly — no public re-export, ever.

## Parallel execution

Steps 1 and 4 are large but sequential; the only independent lanes are (a) the
state-layer move and (b) prep moves such as the `ServiceId` allocator leaving
`crates/backend/src/backend.rs` for `minipi-api::identity`. Lanes run in separate
git worktrees (`refactor/store`, `refactor/service-id`) and are integrated by
merging into `main` after both are green, because every lane touches
`Cargo.toml`/`Cargo.lock` and the final integration happens inside the daemon.

Step 5 needs the allocator move first: `try_allocate_service_id` lives in
`crates/backend/src/backend.rs` and `git` calls it, so it moves to
`minipi-api::identity` when `git` leaves the crate.

## Progress

| Date | State |
| --- | --- |
| 2026-11-05 | Daemon owns the backend process: store, agents, owner, `backend.info`, drained shutdown. |
| 2026-11-05 | ServiceId allocation moved to `minipi_api::identity` (`allocate_service_id`, `allocate_service_id_or_panic`); the backend keeps delegating signatures, so `git` can leave the crate next. |
| 2026-11-05 | Locale policy left the backend: it is 50 lines with one consumer, so it lives in `apps/minipi-desktop/src/locale.rs` + `os_locale.rs`. `crates/backend` no longer re-exports it or depends on `sys-locale`, and no `minipi-settings` crate exists. |
| 2026-11-05 | `git` left the backend as the `minipi-git` crate (controller, parser, commit inspection and real-repository tests). The backend keeps only a crate-private `git` alias; consumers import `minipi_git` directly, and the controller allocates its `ServiceId` through `minipi_api::identity`. |
