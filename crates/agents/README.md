# octarium-agents

[Core index](../../docs/code-index/core/README.md)

Agent directory: which agents exist, which agent owns a durable session, and
which project/session settings a read may use. Desktop registers the
implementations through `octarium-agent-protocol`, so nothing here launches a
runtime, owns a PTY, writes a log record or knows about GPUI.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-agents`; protocol, API, domain, store, logging and `serde_json` dependencies, `test-support` feature |
| [src/lib.rs](src/lib.rs) | `AgentDirectory` construction, workspace scoping, durable bindings, project/session catalogs and the composite host/catalog |
| [src/test_support.rs](src/test_support.rs) | Deterministic registry fakes, fixture and trace, compiled for tests or behind `test-support` |
| [src/tests.rs](src/tests.rs) | Directory-level admission, binding and dispatch contracts |
| [src/tests/discovery_scope.rs](src/tests/discovery_scope.rs) | Discovery ownership across foreign workspaces |
| [src/tests/legacy_opening.rs](src/tests/legacy_opening.rs) | Legacy saved-file opening adopts a native header only after current admission |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [src/lib.rs](src/lib.rs) | Registration lookup, session→agent bindings, native identity adoption, project/session settings and storage overrides | [Service admission](../service/README.md), [daemon registration](../../apps/octarium-daemon/src/agents.rs) |
| [src/lib.rs](src/lib.rs) | Settings snapshot of a model catalog for a new project or session | [API snapshots](../api/src/snapshots.rs) |
| [src/test_support.rs](src/test_support.rs) | Fakes that record launches, validations and catalog reads for owner-level tests | [Agent directory tests](src/tests.rs), [local owner tests](../host/src/tests.rs) |

## Rules

`octarium-agents` must not depend back on its service/host consumers or any
client/UI crate. Consumers may alias it as `agents` or import `octarium_agents`
paths directly; the former monolithic `octarium-backend` crate is retired. Bindings are durable and go through the
workspace registry adapter passed in by the caller; this crate never opens a
workspace, never persists state itself and never constructs a runtime.
`bind_new_with_project_agent` validates the registered candidate, then delegates
the fresh session plus project-default transaction to the scoped registry. It
never substitutes separate preference and binding writes; an absent transaction
port is unsupported. Existing session ownership remains immutable. Bounded history paging forwards
through `bound_catalog`'s captured owner only; a scoped source opening verifies
membership epoch and exact confirmed native identity. An unbound composite cannot
infer ownership from an opaque native ID. Reader results still require caller-side
stale-request fences; paging never falls back to full saved hydration.

The fakes live behind `test-support` because the owner test that composes them
through `LocalBackendOwner` sits one layer up in `octarium-backend`; that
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
cargo ck -p octarium-agents
cargo ckt -p octarium-agents
cargo nextest run -p octarium-agents
cargo clippy -p octarium-agents --all-targets --all-features --locked --offline -- -D warnings
```
