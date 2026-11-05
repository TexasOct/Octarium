# minipi-git

[Core index](../../docs/code-index/core/README.md)

Headless Git controller over installed Git. Calls are blocking, so a host runs
them on a background worker, never in GPUI render/update. A controller binds one
canonical workspace directory and serializes operations with Busy admission (no
unbounded internal queue). It does not register workspaces and knows nothing
about sessions, agents, storage or GPUI.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `minipi-git`; API, `libc` process control and `tempfile` snapshot dependencies |
| [src/lib.rs](src/lib.rs) | `GitController` construction, observation incarnation/revision, Busy admission and shared reads |
| [process](src/process.rs) | Argument-array subprocesses, deadline/cancel/output bounds and Unix process-group cleanup |
| [parse](src/parse.rs) | Porcelain v2/NUL status, worktree and config parsing; byte-preserving paths |
| [mutation](src/mutation.rs) | Explicit file stage/unstage, branch create/switch, safe linked-worktree CRUD and locks |
| [diff](src/diff.rs) | Immutable commit manifest and per-file patch from private, removed temporary blobs |
| [src/tests.rs](src/tests.rs) | Parser-only controls |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [src/lib.rs](src/lib.rs) | Repository discovery, capability probing, status/branch/worktree/remote/log reads and service/revision identity | [Controller contract](docs/git-controller.md) |
| [process](src/process.rs) | Installed-Git execution without a shell, inherited redirection, lazy fetch or hooks | [Controller contract](docs/git-controller.md#host-usage) |
| [parse](src/parse.rs) | Status, worktree and remote configuration formats | [Controller contract](docs/git-controller.md#observation-identity-and-paths) |
| [mutation](src/mutation.rs) | Contained, non-forced local mutations | [Controller contract](docs/git-controller.md#host-usage) |
| [diff](src/diff.rs) | First-parent or root commit inspection, independent of the workspace index | [Controller contract](docs/git-controller.md) |

## Rules

`minipi-git` must not depend on `minipi-backend`, `minipi-store` or any client/UI
crate: consumers import `minipi_git` paths directly and there is no facade. The
crate allocates its service identity through
`minipi_api::identity::allocate_service_id`, the same process-wide allocator the
local backend uses. It executes installed Git rather than a second repository
engine, and every mutation stays refuse-instead-of-force. Test-only repositories
live under `tests/` and are isolated `TempDir` clones; nothing here registers a
workspace or retires other owners.

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p minipi-git
cargo ckt -p minipi-git
cargo nextest run -p minipi-git
cargo clippy -p minipi-git --all-targets --all-features --locked --offline -- -D warnings
```
