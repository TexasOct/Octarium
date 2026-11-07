# octarium-service

[Core index](../../docs/code-index/core/README.md)

The local service state machine behind `octarium_api::Backend`: request dispatch,
the owned queue, opening and release lifecycles, permission and inspection
custody, and the capability advertisement the desktop host and daemon publish.
Nothing here knows about GPUI, the desktop, PTYs, Git or the composition in
`octarium-backend`.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-service`; API, agent-protocol, domain, logging, sessions, store and telemetry dependencies, plus `test-support` |
| [src/lib.rs](src/lib.rs) | `LocalBackend` handle, `LocalBackendWorker` retained state and request pumping for `octarium_api::Backend` |
| [capabilities](src/capabilities.rs) | Capabilities and local lifetime policy one local service advertises |
| [runtime](src/runtime.rs) | Agent-neutral live-session names the state machine reads at `crate::runtime` |
| [test_support](src/test_support.rs) | Fake runtime adaptation, event injection and store fixtures for this crate's tests |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [session](src/session.rs) | Session command/query dispatch into real composed services | [Pi boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [opening](src/opening.rs), [history_preview](src/history_preview.rs) | Dormant history/catalog workers and captured-source previews without canonical session registration | [Saved opening/history](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [prompt](src/prompt.rs), [runtime_intent](src/runtime_intent.rs) | Original prompt/attachment/rename continuations and retained-owner checks | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [retained owner](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [session_projection](src/session_projection.rs) | Correlated attached settings/history reads | [Settings](../../docs/spec/sessions/session-settings-contract.md) |
| [queue_control](src/queue_control.rs), [queue_reconciliation](src/queue_reconciliation.rs) | Queue phase observers, original outcomes and recovery ledger | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [command_completion](src/command_completion.rs) | Timing custody for original command completions, never API constructors | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [extension](src/extension.rs), [editor_text](src/editor_text.rs) | Dialog incarnation authority and accepted editor-intent observation | [Extension reply/observation](../../docs/spec/sessions/extension-reply-contract.md) |
| [permissions](src/permissions.rs) | Original permission decision completion, retained owner/lease/deadline, bounded unsent mutex-contention waits and no-replay settlement custody | [Session decisions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [inspection](src/inspection.rs), [child_history](src/child_history.rs), [watch](src/child_history/watch.rs) | Hidden subagent inspection, read-only child history and native change invalidation. Withdrawn captures are retained under identity de-duplication, 8-per-parent/256-global count limits and a 64 MiB estimated-byte budget that evicts oldest-first | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [preparation_admission](src/preparation_admission.rs), [release](src/release.rs), [close_ownership](src/close_ownership.rs) | Bounded preparation admission, connection-custodied uncommitted session closes, exact captured authority and retained release progress | [Exact release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [retirement](src/retirement.rs), [idle](src/idle.rs) | Admission fencing, terminal handoff and injected idle-retirement seam | [Current continuation/lifetime scope](../../docs/spec/sessions/legacy-session-continuation-contract.md) |
| [native_commands](src/native_commands.rs) | Agent compaction intent on the exact lease, with original completion and deadline custody; native encoding stays in the adapter | [Manual compaction](../../docs/spec/architecture/pi-rpc-gui-contract.md#manual-compaction) |
| [terminal_agents](src/terminal_agents.rs) | Bounded observation ingress; only the worker reduces and publishes the resulting observations, and the PTY remains the physical owner | [Archived terminal agent plan](../../.archive/11-02-terminal-agent-adaptation/README.md) |

## Rules

`octarium-service` must not depend on `octarium-backend`, `octarium-ui-*` or the apps.
Consumers alias the crate crate-privately (`pub(crate) use octarium_service as
backend;` inside [`octarium-host`](../host/README.md)) or import
`octarium_service::…` paths directly; there is no public re-export module. The
[`octarium-host`](../host/README.md) crate composes the state machine and hands it
its composed services, runtime adapter and host-owned identity.

The capability advertisement lives here, and every consumer calls
[capabilities::desktop](src/capabilities.rs) directly. Test-only hooks are
compiled under `cfg(test)` or the `test-support` feature; the production build
never sees them.

## Tests

| Entry | What to inspect |
| --- | --- |
| [backend tests root](src/tests.rs) | Composed typed API behaviors; mounted children group opening, initialization, projection, requests, queues and inspection |
| [prompt ownership](src/tests/prompt_ownership.rs), [runtime intent](src/tests/runtime_intent.rs) | Original request and retained-owner lifecycle controls |
| [close custody](src/tests/close_ownership.rs) | Revoked connection preparation/parked admission cleanup without queue capacity, foreign-token isolation and committed-release survival |
| [inspection tests](src/tests/inspection.rs), [observation recovery](src/tests/inspection/observation_refresh.rs), [watch tests](src/child_history/watch/tests.rs), [retention tests](src/child_history/tests.rs) | Composed observation routes, own recovery completion/deadlines/retirement, watcher invalidation/failure controls and retained-capture eviction |
| [permission tests](src/permissions/tests.rs) | Exact original outcomes, mutex contention without duplicate delivery, unsent owner/request/deadline revalidation, no-replay custody and final idle-settlement admission |
| [queue tests](src/tests/queue_items.rs), [queue control](src/tests/queue_control.rs) | Owned queue custody, phase observers and recovery |
| [idle tests](src/idle/tests.rs), [host retirement](src/tests/host_retirement.rs) | Injected idle retirement, admission fencing and terminal handoff |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-service
cargo ckt -p octarium-service
cargo nextest run -p octarium-service
```

Test-support changes also need the feature build:

```sh
cargo ck -p octarium-service --features test-support
```
