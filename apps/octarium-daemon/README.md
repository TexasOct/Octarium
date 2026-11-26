# octarium-daemon

The local backend daemon. It opens the store, composes the built-in agents, hosts the
backend owner and serves typed queries, commands, workspace acquisition, files, Git and
PTY over the protocol.

**Layer**: L5 composition root (daemon graph).

## Entry points

| Path | Owns |
| --- | --- |
| `main.rs` | argument parsing, logging, store lock, host startup, accept loop, signals |
| `ipc/` | admission policy and token auth, dispatch, control, streams, PTY lane, Unix half |
| `ipc/outcome.rs` | request outcome retention |
| `backend/host/` | `Host`, `StoreLock`, lifecycle |
| `backend/state/` | `DaemonState` |
| `backend/files/`, `backend/git/`, `backend/pty/`, `backend/resources/` | backend-facing adapters |
| `backend/provisioning.rs` | workspace draft reservations |
| `agents/` | built-in agent products (Pi, Codex, Claude Code, Codex ACP, Antigravity ACP) and fixtures |
| `metadata.rs` | best-effort host display metadata (never backend identity) |
| `logging.rs` | daemon logging instance |

## Boundaries

- Single instance per store: the store lock decides. A second daemon exits.
- Local Unix sockets require the owner-only token; remote listeners currently use
  `RemoteNoAuth` and exist for development only.
- Native agent hooks reuse this executable and return before any startup work.
- The daemon owns execution authority; it never reads client documents and never
  replays an admitted request.
- Client disconnects do not stop running sessions.

Lifecycle: [运行时与生命周期](../../docs/architecture/runtime.md).
Persistence: [持久化与身份](../../docs/architecture/persistence.md).

## Run

```sh
octarium-daemon [--listen <socket path | tcp://host:port>] [--listen-remote <host:port>]
```

## Verify

```sh
cargo nextest run -p octarium-daemon --lib
```
