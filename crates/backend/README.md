# minipi-backend

[Core index](../../docs/code-index/core/README.md)

Terminal execution that outlived the host extraction: PTY spawn and pumping,
terminal agent lifecycle and the readiness seam the desktop terminal surface
drives. Composition lives in the [`minipi-host` crate](../host/README.md) and the
state machine in [`minipi-service`](../service/README.md).

This crate is scheduled for deletion: once `terminal` moves to
`apps/minipi-desktop/src/workspaces/terminal/`, nothing here is left.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `minipi-backend`; PTY dependencies plus the temporary `minipi-host` edge its test trees read |
| [src/lib.rs](src/lib.rs) | `pub mod terminal` plus the crate-private aliases the cases still spell (`crate::app`, `crate::sessions`, `crate::persistence`, `crate::instrumentation`, `crate::domain`, `crate::runtime`) |
| [terminal](src/terminal.rs) | PTY ownership: spawn, resize, title/color/exit reporting, `TerminalSize` and the runtime handle |
| [host](../host/src/lib.rs) | Composition, workspace acquisition/admission, execution reservations, rebind and shutdown |
| [service](../service/src/lib.rs) | State machine behind `minipi_api::Backend` |

## Module routes

| Source | Responsibility |
| --- | --- |
| [terminal](src/terminal.rs) | PTY spawn and pump, `TerminalEvents`, `TerminalRuntime` and start-failure reporting |
| [managed](src/terminal/managed.rs) | `ManagedTerminalAgent`/`PreparedTerminalAgent`: preparation, start and result reporting |
| [environment](src/terminal/environment.rs) | Login-shell environment capture (`LoginEnvironment`) |
| [wait](src/terminal/wait.rs) | PTY readiness and coalescing ingress wakeups; owns no child/process state |
| [instrumentation](src/terminal/instrumentation.rs) | Physical PTY facts; operation settlement lives in `ui-terminal` |

## Rules

The composition rules left with the code: `crates/backend` must not grow
workspace admission, reservations, rebind or shutdown back. Those belong to
[`minipi-host`](../host/README.md); the request and lifecycle state machine
belongs to [`minipi-service`](../service/README.md).

Internal aliases are crate-private and temporary (`pub(crate) use minipi_host as
app;`, `minipi_service as backend;`…). They exist so moved cases compile unchanged;
none is a public facade, and consumers outside this crate import `minipi_host::…`,
`minipi_service::…`, `minipi_sessions::…` or `minipi_store::…` directly.

`minipi-agent-protocol` stays independent of this crate. Adapter composition
lives in [`minipi-host`](../host/README.md) and the registration set in
`minipi-builtin-agents`; nothing here installs an adapter.

## Tests

| Entry | What to inspect |
| --- | --- |
| [terminal tests](src/terminal/tests.rs), [latency](src/terminal/tests/latency.rs) | PTY spawn/pump behavior and first-output latency |
| [managed tests](src/terminal/managed/tests.rs) | Managed agent preparation, start and reporting |
| [wait tests](src/terminal/wait/tests.rs) | Readiness wakeups and coalescing |
| [agent owner tests](src/agents_owner_tests.rs) | Durable agent bindings survive owner admission and shutdown without constructing a runtime |
| [instrumentation tests](src/instrumentation_tests.rs) | Evidence cases kept beside the code that emits them, exercising the `minipi-telemetry` seam |
| [test support](src/test_support.rs) | Headless fixture copy for the cases above; each tree owns the fixtures it reads |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p minipi-backend
cargo ckt -p minipi-backend
cargo nextest run -p minipi-backend --lib
```
