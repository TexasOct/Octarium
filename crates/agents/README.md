# octarium-agents

[Core index](../../docs/code-index/core/README.md)

Agent directory: which agents exist, which agent owns a durable session, and
which project/session settings a read may use. Desktop registers the
implementations through `octarium-agent-protocol`, so nothing here launches a
runtime, owns a PTY, writes a log record or knows about GPUI.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-agents`; protocol, API, domain, store, logging and `serde_json` dependencies, `test-support` feature |
| [src/lib.rs](src/lib.rs) | Public facade: `AgentDirectory` and `settings_snapshot` re-exports plus test/test-support wiring |
| [src/directory.rs](src/directory.rs) | `AgentDirectory` construction, workspace scoping, registration lookup, session routing, project preference and storage overrides |
| [src/directory/binding.rs](src/directory/binding.rs) | Candidate selection and durable session ownership |
| [src/directory/native.rs](src/directory/native.rs) | Confirmed native identity lookup and adoption |
| [src/directory/catalog.rs](src/directory/catalog.rs) | Captured-owner history paging, saved-session discovery/admission and source opening |
| [src/directory/host.rs](src/directory/host.rs) | Runtime host multiplexer, command dispatch, queue custody and subagent observation |
| [src/settings.rs](src/settings.rs) | Settings snapshot projection of a model catalog |
| [src/test_support.rs](src/test_support.rs) | Deterministic registry fakes, fixture and trace, compiled for tests or behind `test-support` |
| [src/tests.rs](src/tests.rs) | Directory-level admission, binding and dispatch contracts |
| [src/tests/bounded_poll.rs](src/tests/bounded_poll.rs) | Deterministic bounded forwarding across lazily started child hosts |
| [src/tests/discovery_scope.rs](src/tests/discovery_scope.rs) | Discovery ownership across foreign workspaces |
| [src/tests/legacy_opening.rs](src/tests/legacy_opening.rs) | Legacy saved-file opening adopts a native header only after current admission |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [src/directory.rs](src/directory.rs) | Registration lookup, project/session settings, storage overrides and session routing | [Service admission](../service/README.md), [daemon registration](../../apps/octarium-daemon/src/agents.rs) |
| [src/directory/binding.rs](src/directory/binding.rs) | Candidate selection and durable session ownership, including the fresh-session project-default transaction | [Service admission](../service/README.md) |
| [src/directory/native.rs](src/directory/native.rs) | Confirmed native identity lookup and adoption | [Service admission](../service/README.md) |
| [src/directory/catalog.rs](src/directory/catalog.rs) | Captured-owner history paging, saved-session discovery/admission and legacy source opening | [Service admission](../service/README.md) |
| [src/directory/host.rs](src/directory/host.rs) | Runtime host multiplexing, command dispatch, queue custody and subagent observation | [daemon registration](../../apps/octarium-daemon/src/agents.rs) |
| [src/settings.rs](src/settings.rs) | Settings snapshot of a model catalog for a new project or session | [API snapshots](../api/src/snapshots.rs) |
| [src/test_support.rs](src/test_support.rs) | Fakes that record launches, validations and catalog reads for owner-level tests | [Agent directory tests](src/tests.rs), [local owner tests](../host/src/tests.rs) |

## Rules

`octarium-agents` must not depend back on its service/host consumers or any
client/UI crate. Consumers may alias it as `agents` or import `octarium_agents`
paths directly; the former monolithic `octarium-backend` crate is retired. Code is
split by change domain: `directory` owns registration and routing, `binding` and
`native` own the two ownership transitions, and `catalog` and `host` own the
adapters; the public root exports stay stable. Bindings are durable and go
through the workspace registry adapter passed in by the caller; this crate never opens a
workspace, never persists state itself and never constructs a runtime.
`bind_new_with_project_agent` validates the registered candidate, then delegates
the fresh session plus project-default transaction to the scoped registry. It
never substitutes separate preference and binding writes; an absent transaction
port is unsupported. Existing session ownership remains immutable. Bounded history paging forwards
through `bound_catalog`'s captured owner only; a scoped source opening verifies
membership epoch and exact confirmed native identity. An unbound composite cannot
infer ownership from an opaque native ID. Reader results still require caller-side
stale-request fences; paging never falls back to full saved hydration.

The directory host also forwards the optional bounded port. It is available only
when every currently existing child host exposes it with a positive envelope
bound; the accessor never constructs, starts or drains a child. Each
successful accessor recaptures the sorted child keys and the conservative maximum envelope
bound, while a persistent cursor rotates predetermined source-record quotas
across children so small quotas cannot starve later children. `poll(0)` is a
strict no-op, a stale-only allowance still consumes its quota without
redistribution, and a group is never split. `poll_with_status` asks each
positively allowed child for its explicit result and ANDs them; any unqueried
child, child `false`, or zero allowance reports `false`, while every queried
child draining a positively sized empty directory reports `true`. Prior proof
is not cached across calls. Empty directories report multiplier 1. Ordinary
`poll`, queue custody and dispatch are unchanged, and callers must reacquire
the port after lifecycle mutations.

The independent accounted port requires positive fanout and an accounted port on
every instantiated child. It partitions the record allowance and passes each
queried child the remaining global source-byte allowance. Its starting child
advances by one on each positive call, so each child can receive the full byte
allowance on its turn. A skipped or undrained child prevents exhaustion, and
either zero allowance returns the default result without moving the cursor.
The directory checks each child against that child's allowances and fanout. On
a violation it stops, preserves the envelopes already returned in order and
marks the batch undrained with `contract_violation`. Capability on an empty
directory says nothing about hosts created by a later start.

The fakes live behind `test-support` because the owner test that composes them
through `LocalBackendOwner` sits one layer up in `octarium-backend`; that
dependency disappears once the owner moves to its own crate.

## Tests

| File | Cases | Covers |
| --- | --- | --- |
| [src/tests.rs](src/tests.rs) | 6 | Native adoption, injected directories, project preference restart, atomic discovery, dispatch/validation, captured history paging |
| [src/tests/bounded_poll.rs](src/tests/bounded_poll.rs) | 20 | Bounded and accounted capability, source quota rotation, complete fanout, child violations, explicit exhaustion |
| [src/tests/discovery_scope.rs](src/tests/discovery_scope.rs) | 3 | Foreign-owned sessions, empty foreign catalogs, coincident local keys |
| [src/tests/legacy_opening.rs](src/tests/legacy_opening.rs) | 2 | Legacy opening after admission, FIFO refusal |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-agents
cargo ckt -p octarium-agents
cargo nextest run -p octarium-agents
cargo fmt -p octarium-agents --check
cargo clippy -p octarium-agents --all-targets --all-features --locked --offline -- -D warnings
```
