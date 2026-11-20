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
| [bounded poll](src/service/bounded.rs) | Opt-in count-only bounded and record/byte accounted poll ownership: typed refusal, shared maintenance and readiness/gate predicates |
| [instrumentation alias](../telemetry/src/lib.rs) | Session event specs, log contexts and the validated inventory |
| [agents](src/agents.rs) | `SessionAgentDirectory` seam the backend implements for catalogs and bindings |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [resource](src/resource.rs), [routing](src/resource/routing.rs), [state](src/resource/state.rs), [settings](src/resource/settings.rs) | Generation admission, presentation transitions and separate local/recorded/confirmed selection | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md), [settings](../../docs/spec/sessions/session-settings-contract.md) |
| [admission](src/resource/admission.rs) | Opt-in fixed-default preview-growth admission around legacy routing; a refusal returns the exact owned runtime event with required usage and budget | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md), [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [observation](src/resource/observation.rs), [provenance](src/resource/provenance.rs), [workspace](src/resource/workspace.rs) | Typed presentation adoption, transcript invalidation and retained switch/close transitions | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [workspace switching](../../docs/spec/workspace/workspace-switch-contract.md) |
| [runtime host](src/runtime/host.rs) | Per-session accepted receipts, unsent prompts and reservations | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [service](src/service.rs), [adapter](src/service/adapter.rs), [neutral vocabulary](src/runtime.rs) | Headless scheduling, exact-generation stops, enqueue wake/nonwaiting drain and the injectable `SessionRuntimeHost`; `RuntimeAdapter` is its compatibility name | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md), [release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [lifecycle](src/service/lifecycle.rs), [startup](src/service/startup.rs), [stop](src/service/stop.rs), [idle](src/service/idle.rs) | Ownership lifecycle, start reservation and bounded retry, exact-generation stop custody, idle-release grace | [First prompt](../../docs/spec/sessions/first-prompt-delivery-contract.md), [release](../../docs/spec/workspace/workspace-switch-contract.md) |
| [poll](src/service/poll.rs), [prompt](src/service/prompt.rs), [queue](src/service/queue.rs) | Poll scheduling and burst drain, deferred/retained prompt delivery, queue custody phases and dispatch authority | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [bounded](src/service/bounded.rs), [poll](src/service/poll.rs), [idle](src/service/idle.rs), [lifecycle](src/service/lifecycle.rs), [queue](src/service/queue.rs) | Opt-in bounded and accounted poll ownership, typed failures, maintenance, retirement cleanup and drain gates | [Retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [provisioning](src/service/provisioning.rs), [dispatch arbitration](src/service/dispatch.rs) | Consuming, already-attached Pi text and image transport, exact original registry/runtime/settings fences and nonwaiting withdrawal with retained producer drain | [Dispatch custody](../../docs/spec/workspace/client-preference-persistence-contract.md#durable-dispatch-slot-marker) |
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

`SessionResource::history_source` publishes a local identity token for the
source behind retained history. It rotates only when an adopted session file or
native session identity actually changes, so a source sequence A → B → A is
distinguishable even though `RetainedOwner` stays stable and the observed file
values repeat. The service consumer captures it with `RetainedOwner` and the
runtime lease for each accepted/deferred history read, then validates that exact
scope with `SessionResource::read_scope_is_current` before applying a receipt.
The token alone is not that receipt fence: it is process-local, opaque, not
serializable, and is neither a native message key, a source epoch, nor wire API.
`ended_message_history_obligation` states the retained-resource part of an ended
message catchup; runtime lease, retirement and extension lifecycle checks stay
with the service.
Attaching or detaching a runtime does not rotate it; the runtime lease separately
fences a generation.

`RuntimeService::enable_bounded_poll` and
`RuntimeService::enable_accounted_poll` are opt-in, local scheduling seams; the
default stays `None` and production callers are unchanged. Both share the same
refusal checks: enabling is refused while stopping, in flight, or with retained
output, producer work or broken accounting, and a refused call leaves the
current mode unchanged without touching the runtime.

Count-only bounded polling polls `BoundedPollBatch` with quota
`capacity / max_envelopes_per_record` and preserves a batch that exceeds the
reserved count whole, recording `BoundedPollFailure::Overproduced` without
truncating or accepting its drained verdict. Accounted polling acquires only the
independent `AccountedPoll` port, forwards `(min(max_records, capacity /
max_envelopes_per_record), max_source_bytes)` once per turn and validates the
reported totals before transferring the batch: over-quota records and bytes are
`OverexaminedRecords` and `OverexaminedSourceBytes`, a marked contract violation
or a byte charge without an examined record is `AccountedContractViolation`, and
excess envelopes reserve `examined_records * max_envelopes_per_record` for
`Overproduced`. A malformed batch stays whole and in adapter order with its
drained verdict ignored; an empty or stale-only `drained: false` result stays
unresolved and continues to a later turn. The byte ceiling must admit the
source's legal record sizes, since a ceiling below a retained head yields an
empty `drained: false` result rather than progress. Unsupported, invalid
multiplier and poisoned runtime results are typed for both modes;
`bounded_poll_failure` reports the latest refusal for either configured mode,
and failures stop automatic polling until an explicit re-enable (allowed only
after retained output and the maintenance turn are consumed). `drained: true`
advances the drained epoch. Source-change hooks (pending commands/extension
replies, start/stop outcomes, retirement transition) mark readiness without
clearing a failure or bumping the epoch. Idle release, retirement readiness and
consumer queue drain include the limited-mode gate so retirement can prove a
quiet, exactly-drained source. These are source poll completeness seams only:
they are not production-enabled, do not account decoded heap or RSS, keep no
held rejected-resource event or control bypass, and are not B5 closure.

`SessionResource::try_route_runtime_event` is an additive opt-in seam retained
for direct callers; the production worker consumes the original runtime FIFO
through `RuntimeService::try_take_event` and the same borrowed preflight.
`RuntimeService::queued_event_is_current` reports `None` for an empty FIFO or
`Some(bool)` for the owned-generation/quarantine predicate used by normal
routing, without taking the front. `SessionResource::check_runtime_event_admission` is the same fixed-default
preflight borrowed read-only: invalid session/close/generation/foreign-owner
events return `Ok` so normal routing keeps their exact rejection, and only a
valid growing `MessageStart`/`MessageUpdate` is measured. `RuntimeService::
try_take_event` borrows the front queued event, invokes a caller callback once
and pops only after `Ok`, so a rejection or panic leaves the exact envelope and
suffix queue-owned; `take_events` remains the unchanged legacy drain. Callers
must route an admitted event before taking the next to preserve serial resource
state; this is local borrowed admission, not a transactional callback, a copied
rejected event or a FIFO control bypass. A blocked original stays in the
service queue with its exact suffix; only one metadata-only pressure record may
latch its observation, owner/source markers, transcript revisions and lifecycle
facts. A same-source capacity change retries the original once, a source change
(including ABA) stays fail-closed as `source_changed`, and stale/closed heads
fall through to ordinary rejection. `try_route_runtime_event` first runs
the same read-only session identity, close-phase, generation and
foreign-native-owner checks, delegating invalid events to the legacy route so
their `EventRejection` and tracing remain unchanged rather than becoming budget
errors. A valid `Session(MessageStart)` or `Session(MessageUpdate)` is then
checked against the fixed `PreviewBudget::default()` (128 total current plus
suspended previews; 8 MiB conservative sparse payload) before any first-message
cache, transcript revision, prompt label, runtime/clock, settings, conversation
body or activity mutation. On excess, `RuntimePreviewAdmissionError` returns the
exact owned `RuntimeEvent` and observed demand with nothing applied; success and
every non-growth event delegate to the unchanged legacy route. The fixed total
metric dominates the legacy suspended-only bound (its payload includes every
legacy block component and it counts the current draft too), so an admitted
growth event cannot reach legacy eviction. This is not B5 closure or
end-to-end boundedness: production intake remains legacy, and timeline/raw/RSS
accounting, whole-poll queue progress and durable recovery remain outside it.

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
scheduler does not own project-preference persistence. Fresh reserved startup
captures the registered product without rebinding membership. Its owner-local
policy pins the exact recorded selection and nonzero membership epoch, refuses
saved native substitution or joining an existing generation, and propagates the
epoch into the actual worker launch. Only the matching start outcome can attach
that fresh generation.

## Reserved prompt transport

`RuntimeService::dispatch_reserved_prompt` consumes a newly acknowledged store
`WorkspaceDispatchWinner` for one already-attached Pi destination. It does
not Open, Create, Ensure, replace an ordinary prompt, reconnect or retry. Exact
confirmed model/thinking and lifecycle facts must come from the same retained
resource through `sync_reserved_prompt_settings`, never reservation/chooser
intent. Attachments and other products are refused by this bounded slice.

A background worker holds the original registry membership and runtime-generation
fences through a bounded send. Withdrawal shares an atomic commitment point; a
winning send retains its producer through physical drain, including close and
preparation. Completion is published and native receipt correlation registered
before event intake resumes. The current conservative gate can delay other
sessions while an original dispatch worker is pending. Empty, ambiguous or lost
receipts settle as unknown, never replay permission.

`ReservedPromptReceipt` and its retained recorder prove transport admission
only, not a positive native ACK, durable handoff or native acceptance. The local
service correlates the exact positive native response before returning private
acceptance proof. The host supports attached and fresh-start forwarding; the
daemon Execute route consumes that proof on its worker and records durable
historical evidence. First-Send UI and exact client draft handoff remain pending.

Hidden failed-start cleanup is separate from attached-session state, poll output
and queue exhaustion. Runtime-lock contention conservatively retains cleanup
eligibility without waiting on the pump. Retirement and ordinary/bounded polling
continue while `has_pending_cleanup` is true, including with no resident sessions
and empty or explicitly drained output.

## Tests

| Entry | What to inspect |
| --- | --- |
| [resource tests](src/resource/tests.rs), [routing](src/resource/tests/routing.rs) | Retained projection, generation admission and stream routing |
| [admission tests](src/resource/admission/tests.rs) | Opt-in fixed-budget routing: count/byte pressure atomically refuses the exact owned event, sparse preview identity and the legacy no-eviction invariant, invalid routes unchanged |
| [settings tests](src/resource/settings/tests.rs), [provenance tests](src/resource/provenance/tests.rs) | Separate selection facts and transcript invalidation |
| [host tests](src/runtime/host/tests.rs) | Accepted receipts, unsent prompts and queue receive custody |
| [service tests](src/service/tests.rs), [cases](src/service/tests/) | Starts, exact stops, queue control, drains, readiness and controller polling |
| [bounded poll tests](src/service/tests/bounded_poll.rs), [accounted poll](src/service/tests/bounded_poll/accounted.rs), [queued admission](src/service/tests/bounded_poll/queued_admission.rs) | Opt-in default, count/accounted quotas and typed failures, port independence, whole-batch overproduction and malformed-report retention, maintenance turns, newer wakes, source-change hooks and retirement cleanup; borrowed FIFO admission retains the exact rejected/panicking front and suffix, and currentness reports empty/current/stale/quarantined fronts without taking them |
| [reserved dispatch tests](src/service/tests/provisioning.rs), [arbitration tests](src/service/dispatch/tests.rs) | Original membership/settings fences, send/event ordering, withdrawal, close/drain, worker loss and one-shot commitment |
| [fresh start tests](src/service/tests/fresh_start.rs) | Exact selection/epoch and original start-outcome fences, no generation adoption, nonblocking cleanup observation |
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
