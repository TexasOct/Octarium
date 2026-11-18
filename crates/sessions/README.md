# octarium-sessions

[Core index](../../docs/code-index/core/README.md)

Per-session runtime coordination and retained state, independent of GPUI. The
crate owns the session half of the local backend: the retained
`SessionResource` projection, the `SessionRuntimeHost` execution seam, the
`RuntimeService` scheduling authority, and the session logging inventory.
Nothing here knows about GPUI, the desktop, or backend composition.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-sessions`; API, domain, protocol, logging and store dependencies |
| [src/lib.rs](src/lib.rs) | Public module declarations and crate-root exports |
| [resource](src/resource.rs) | Retained conversation, presentation, generation, close and settings state |
| [runtime](src/runtime.rs) | Neutral runtime vocabulary and the per-session execution host |
| [service](src/service.rs) | `RuntimeService` shared state, public vocabulary, constructors and facade |
| [service scheduling](src/service/) | One scheduling/lifecycle change domain per file: startup, stop, idle, poll, prompt, queue, validation, command, inspection, logging, lifecycle |
| [bounded poll](src/service/bounded.rs) | Opt-in bounded poll ownership: typed refusal, quota, maintenance turn and readiness/gate predicates |
| [instrumentation alias](../telemetry/src/lib.rs) | Session event specs, log contexts and the validated inventory |
| [agents](src/agents.rs) | `SessionAgentDirectory` seam the backend implements for catalogs and bindings |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [resource](src/resource.rs), [routing](src/resource/routing.rs), [state](src/resource/state.rs), [settings](src/resource/settings.rs) | Generation admission, presentation transitions and separate local/recorded/confirmed selection | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md), [settings](../../docs/spec/sessions/session-settings-contract.md) |
| [observation](src/resource/observation.rs), [provenance](src/resource/provenance.rs), [workspace](src/resource/workspace.rs) | Typed presentation adoption, transcript invalidation and retained switch/close transitions | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [workspace switching](../../docs/spec/workspace/workspace-switch-contract.md) |
| [runtime host](src/runtime/host.rs) | Per-session accepted receipts, unsent prompts and reservations | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [service](src/service.rs), [adapter](src/service/adapter.rs), [neutral vocabulary](src/runtime.rs) | Headless scheduling, exact-generation stops, enqueue wake/nonwaiting drain and the injectable `SessionRuntimeHost`; `RuntimeAdapter` is its compatibility name | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md), [release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [lifecycle](src/service/lifecycle.rs), [startup](src/service/startup.rs), [stop](src/service/stop.rs), [idle](src/service/idle.rs) | Ownership lifecycle, start reservation and bounded retry, exact-generation stop custody, idle-release grace | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [poll](src/service/poll.rs), [prompt](src/service/prompt.rs), [queue](src/service/queue.rs) | Poll scheduling and burst drain, deferred/retained prompt delivery, queue custody phases and dispatch authority | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [bounded](src/service/bounded.rs), [poll](src/service/poll.rs), [idle](src/service/idle.rs), [lifecycle](src/service/lifecycle.rs), [queue](src/service/queue.rs) | Opt-in bounded poll ownership, typed failures, maintenance, retirement cleanup and drain gates | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [validation](src/service/validation.rs), [command](src/service/command.rs), [inspection](src/service/inspection.rs), [logging](src/service/logging.rs) | Capability and lifecycle admission, command/settings delivery, inspection transport, diagnostic snapshots | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| [instrumentation alias](../telemetry/src/lib.rs) | Bounded, reviewable event fields for session start, dispatch and stop | [Logging policy](../logging/README.md) |

`src/service.rs` keeps the `RuntimeService` struct, shared private state, all
public types and constants, the constructors and the facade accessors. Each
`src/service/` child owns one `impl<A: RuntimeAdapter + 'static> RuntimeService<A>`
block for a single change domain, so a scheduling edit lands in one file and the
public paths (`service::RuntimeService`, `service::{START_TIMEOUT, STOP_TIMEOUT,
MAX_START_RETRIES, EVENT_QUOTA, LIFECYCLE_QUOTA}`) stay put. Cross-domain helpers
are `pub(super)`; nothing widens to `pub(crate)`.

The native session startup budget is 60 seconds from admission, including worker
scheduling, filesystem/SDK discovery and the adapter handshake. Adapter-specific
handshake deadlines still apply within that outer budget. Expiry retires the
original attempt; a late generation cannot attach and must be stopped. The
separate 10-second stop budget is unchanged.

`RuntimeService::enable_bounded_poll` is an opt-in, local scheduling seam; the
default stays `None` and production callers are unchanged. Enabling is refused
while stopping, in flight, or with retained output, producer work or broken
accounting. A successful configuration polls `BoundedPollBatch` with quota
`capacity / max_envelopes_per_record` and preserves a batch that exceeds the
reserved count whole, recording `BoundedPollFailure::Overproduced` without
truncating or accepting its drained verdict; unsupported, invalid multiplier and
poisoned runtime results are typed too, and failures stop automatic polling
until an explicit re-enable (allowed only after retained output and the
maintenance turn are consumed). An empty `drained: false` result stays
unresolved; `drained: true` advances the drained epoch. Source-change hooks
(pending commands/extension replies, start/stop outcomes, retirement transition)
mark readiness without clearing a failure or bumping the epoch. Idle release,
retirement readiness and consumer queue drain include the bounded gate so
retirement can prove a quiet, exactly-drained source. This is count-based source
poll completeness only: it is not production-enabled, does not account bytes or
RSS, keeps no held rejected-resource event or control bypass, and is not B5
closure.

## Rules

`octarium-sessions` must not depend back on its service/host consumers,
`octarium-ui-*` or the apps. Consumers import the crate directly or alias it
internally (`pub(crate) use octarium_sessions as sessions;`); the former
monolithic `octarium-backend` package is retired. The service composition implements
`agents::SessionAgentDirectory` and supplies it through
`RuntimeService::with_agent_directory`, so catalog and binding policy stays in
the backend while the session scheduler only sees the seam. Test-only hooks are
compiled under `cfg(test)` or the `test-support` feature; the production build
never sees them. `SessionAgentDirectory::bind_new_with_project_agent` is the
explicit atomic fresh-session/default seam; its default implementation refuses
unsupported composition rather than splitting the transaction. The runtime
scheduler does not own project-preference persistence.

## Tests

| Entry | What to inspect |
| --- | --- |
| [resource tests](src/resource/tests.rs), [routing](src/resource/tests/routing.rs) | Retained projection, generation admission and stream routing |
| [settings tests](src/resource/settings/tests.rs), [provenance tests](src/resource/provenance/tests.rs) | Separate selection facts and transcript invalidation |
| [host tests](src/runtime/host/tests.rs) | Accepted receipts, unsent prompts and queue receive custody |
| [service tests](src/service/tests.rs), [cases](src/service/tests/) | Starts, exact stops, queue control, drains, readiness and controller polling |
| [bounded poll tests](src/service/tests/bounded_poll.rs) | Opt-in default, quotas and typed failures, whole-batch overproduction, maintenance turns, newer wakes, source-change hooks and retirement cleanup |
| [logging tests](src/service/tests/logging.rs), [telemetry inventory tests](../telemetry/src/tests.rs) | Session event inventory and paired log identity |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-sessions
cargo ckt -p octarium-sessions
cargo nextest run -p octarium-sessions --lib
```

Test-support changes also need the feature build:

```sh
cargo ck -p octarium-sessions --features test-support
```
