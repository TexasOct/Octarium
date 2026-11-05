# minipi-agents

[Core index](../../docs/code-index/core/README.md)

Agent directory: which agents exist, which agent owns a durable session, and
which project/session settings a read may use. Desktop registers the
implementations through `minipi-agent-protocol`, so nothing here launches a
runtime, owns a PTY, writes a log record or knows about GPUI.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `minipi-agents`; protocol, API, domain, store, logging and `serde_json` dependencies, `test-support` feature |
| [src/lib.rs](src/lib.rs) | `AgentDirectory` construction, workspace scoping, durable bindings, project/session catalogs and the composite host/catalog |
| [src/test_support.rs](src/test_support.rs) | Deterministic registry fakes, fixture and trace, compiled for tests or behind `test-support` |
| [src/tests.rs](src/tests.rs) | Directory-level admission, binding and dispatch contracts |
| [src/tests/discovery_scope.rs](src/tests/discovery_scope.rs) | Discovery ownership across foreign workspaces |
| [src/tests/legacy_opening.rs](src/tests/legacy_opening.rs) | Legacy saved-file opening adopts a native header only after current admission |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [src/lib.rs](src/lib.rs) | Registration lookup, session→agent bindings, native identity adoption, project/session settings and storage overrides | [Backend agents](../backend/README.md) |
| [src/lib.rs](src/lib.rs) | Settings snapshot of a model catalog for a new project or session | [API snapshots](../api/src/snapshots.rs) |
| [src/test_support.rs](src/test_support.rs) | Fakes that record launches, validations and catalog reads for owner-level tests | [Backend owner tests](../backend/src/agents_owner_tests.rs) |

## Rules

`minipi-agents` must not depend on `minipi-backend`, `minipi-store` consumers or
any client/UI crate: the backend aliases it (`pub(crate) use minipi_agents as
agents;`) and keeps the `crate::agents` spelling, while other consumers import
`minipi_agents` paths directly. Bindings are durable and go through the
workspace registry adapter passed in by the caller; this crate never opens a
workspace, never persists state itself and never constructs a runtime.

The fakes live behind `test-support` because the owner test that composes them
through `LocalBackendOwner` sits one layer up in `minipi-backend`; that
dependency disappears once the owner moves to its own crate.

## Tests

| File | Cases | Covers |
| --- | --- | --- |
| [src/tests.rs](src/tests.rs) | 5 | Native adoption, injected directories, project preference restart, atomic discovery, dispatch/validation |
| [src/tests/discovery_scope.rs](src/tests/discovery_scope.rs) | 3 | Foreign-owned sessions, empty foreign catalogs, coincident local keys |
| [src/tests/legacy_opening.rs](src/tests/legacy_opening.rs) | 2 | Legacy opening after admission, FIFO refusal |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p minipi-agents
cargo ckt -p minipi-agents
cargo nextest run -p minipi-agents
cargo clippy -p minipi-agents --all-targets --all-features --locked --offline -- -D warnings
```
