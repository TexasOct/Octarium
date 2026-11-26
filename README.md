# Octarium

A macOS desktop UI for local coding-agent sessions. The app is a client: a separate
daemon owns sessions, agent processes, workspace files, Git and PTYs, and a supervisor
owns the daemon's process lifetime.

## Build and run

```sh
cargo build --locked -p octarium-client -p octarium-daemon -p octarium-supervisor \
  --bin octarium-ui --bin octarium-daemon --bin octarium-supervisor
cargo run --locked --bin octarium-ui
```

The default workspace is `apps/octarium-client`. Startup registers a local daemon
profile, starts `octarium-supervisor` on demand, then attaches to the daemon socket.
`--socket PATH` attaches without starting anything.

## Workspace layout

| Path | Package(s) | Role |
| --- | --- | --- |
| `apps/octarium-client` | `octarium-client` | NSH desktop UI plus the headless IPC client |
| `apps/octarium-daemon` | `octarium-daemon` | Backend: store, agents, sessions, files, Git, PTY |
| `apps/octarium-supervisor` | `octarium-supervisor` | Process management for one deployment |
| `agents/protocol` | `octarium-agent-protocol` | Agent-neutral port contract |
| `agents/pi`, `agents/codex`, `agents/claude`, `agents/acp` | adapter crates | Concrete agent products |
| `crates/` | core, daemon and support crates | Domain values, API/contracts, wire, transport, store, service, sessions, host, Git, logging |
| `ui/` | `octarium-ui-*`, `octarium-i18n` | Feature views and the shared visual layer |

## Boundaries

- The client graph excludes backend execution crates. It opens no store and starts no
  agent.
- `octarium-wire` is the versioned cross-process boundary; `octarium-api` is the
  in-process contract. Adding one does not add the other.
- Feature crates reach the daemon only through injected ports; they never open a socket.
- Explicit connections are attach-only. Business requests are never replayed after a
  failure.

Details: [architecture](docs/architecture/README.md).

## Validation

The inner loop, test strategy, quality gates and build profiles are owned by one page:

- [engineering conventions](docs/engineering.md)

Quick check for one package:

```sh
cargo ck -p <crate>
cargo nextest run -p <crate> --lib
```

## Packaging

```sh
python3 packaging/distribute.py     # internal macOS arm64 .app / .dmg
```

`cargo rel` is an optimized local/QA build with limited debug information; `cargo ship`
uses the size-focused `dist` profile. Packages contain `octarium-ui` with adjacent
`octarium-daemon` and `octarium-supervisor`. Users supply compatible Node, a Pi agent
newer than 1.2.0, and plugins. See [macOS release](packaging/macos-release.md).

Only macOS is currently supported; historical Linux packaging does not establish a
supported build.

## Documentation

- [docs/README.md](docs/README.md) — task-based navigation
- [DESIGN.md](DESIGN.md) — visual and interaction rules
- `<crate>/README.md` — that package's entry points, boundaries and tests
