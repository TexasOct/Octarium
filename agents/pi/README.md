# octarium-pi

[Core index](../../docs/code-index/core/README.md)

Pi boundary: RPC/JSONL codecs, subprocess transport and lifecycle, saved-history
decoding, detached activity adapters and offline SDK model discovery. Read here
when changing wire behavior or process ownership; neutral projection lives in
domain and user-facing policy in Backend/UI.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-pi`; domain and headless protocol/process dependencies |
| [src/lib.rs](src/lib.rs) | agent/activity/history/offline/process/protocol/runtime_resolution branches |
| [Pi RPC GUI contract](../../docs/spec/architecture/pi-rpc-gui-contract.md) | Primary transport, session-history and ownership contract |

## Ownership for adding another agent

- Shared command intent, operation identity, capability and receipt contracts live
  in [octarium-agent-protocol](../agent-protocol/README.md). Backend owns product admission/scheduling;
  Domain retains neutral drafts, images and projections. None encodes Pi JSON.
- This crate owns Pi protocol names, intent adaptation, native receipt correlation,
  subprocess semantics, saved formats and SDK/plugin compatibility.
- Production JavaScript uses ESM `.mjs` and lives in [assets](assets/README.md), embedded through
  [one inventory](src/assets.rs). Root scripts are development/test entrypoints,
  not embedded runtime dependencies. Rust `src/` contains no executable JS/TS.
  Node controls live in `tests/node/` and helper modules in `tests/support/`.
  Installed public-observer acceptance uses the unchanged stock SDK/plugin;
  superseded fork-bound native capture tooling is deleted.
- A new agent implements the existing ports in its own crate and is registered by
  Desktop; do not reuse Pi's protocol or extensions through neutral crates.

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [protocol facade](src/protocol.rs), [codec](src/protocol/codec.rs) | Selected wire/decoder exports and crate-internal decoding helpers | [RPC boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [rpc](src/protocol/rpc.rs), [decode](src/protocol/decode.rs), [coverage](src/protocol/coverage.rs) | Bounded streaming JSONL frames, malformed/unknown records, normalized dispatch and source-envelope correspondence proof | [JSONL ownership](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [command](src/protocol/command.rs), [command kind](src/protocol/command/kind.rs), [response](src/protocol/response.rs) | Pi-only command names and typed envelopes, prompt/image encoding, correlated replies and clear-queue decoding | [RPC vocabulary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [manual compaction](../../docs/spec/architecture/pi-rpc-gui-contract.md#manual-compaction), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [event facade](src/protocol/event.rs), [event schema](src/protocol/event/schema.rs), [message](src/protocol/message.rs), [content](src/protocol/content.rs), [delta](src/protocol/delta.rs) | Wire enums and conversion to domain events/content/deltas | [Replay/projection boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [session titles](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [settings](src/protocol/settings.rs) | Typed model/selection/level payloads preserving future metadata | [Composer settings](../../docs/spec/sessions/session-settings-contract.md) |
| [extension](src/protocol/extension.rs) | Extension dialog/UI wire decoding and dedicated reply encoding | [Extension replies](../../docs/spec/sessions/extension-reply-contract.md) |
| [liveness](src/protocol/liveness.rs), [subagents](src/protocol/subagents.rs), [observation](src/protocol/subagents/observation.rs) | Dedicated widgets, observation validation and command encoding | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [activity](src/activity.rs), [activity/wire](src/activity/wire.rs) | Tool/custom-message adaptation into detached activity facts | [Activity boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [subagents](../../docs/spec/sessions/subagent-observation-contract.md) |
| [agent catalog](src/agent/catalog.rs) | `AgentCatalog`: storage defaults, discovery, workspace-validated saved hydration, captured-source decoding and complete semantic SDK catalog | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [settings](../../docs/spec/sessions/session-settings-contract.md) |
| [agent commands](src/agent/commands.rs) | Shared intents/operations ↔ Pi typed wire commands; compatibility fixture ingress, no process state | [Agent contract](../agent-protocol/README.md), [RPC vocabulary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [agent runtime](src/agent/runtime.rs), [value adaptation](src/agent/values.rs) | `AgentRuntimeHost`: native receipt correlation, response normalization, identity validation before domain conversion | [Settings](../../docs/spec/sessions/session-settings-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [active subagents](src/agent/subagents.rs), [child evidence](src/agent/child.rs) | Optional `SubagentObserver`: exact legacy/observed requests, fresh typed capabilities, refresh and steering/probes; bounded message/tool/slot normalization before product adoption | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [process facade](src/process.rs), [supervisor](src/process/supervisor.rs) | Per-session process ownership, bounded queues, generation events and command/stop coordination; the supervisor keeps shared state, handles and constructors only | [Process lifecycle](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [launch](src/process/supervisor/start.rs), [stdio](src/process/supervisor/stdio.rs), [identity](src/process/supervisor/identity.rs) | Runtime launch, capacity/slot checks and registry insertion, shared-Tokio async pipe reader/writer tasks (`AsyncFd` on Unix), and the native-start handshake with deferred events | [Process lifecycle](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [commands](src/process/supervisor/commands.rs), [events](src/process/supervisor/events.rs), [custody](src/process/supervisor/custody.rs) | Command admission/backpressure errors and delivery, poll drain with generation filtering, and queue-response custody reservations | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [shutdown](src/process/supervisor/shutdown.rs), [worker](src/process/supervisor/worker.rs) | Stop/release deadlines, exit retirement, and the async process worker (`SIGCHLD` + deadline task on Unix) that owns the child and honors kill deadlines | [Process lifecycle](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [event_queue](src/process/event_queue.rs) | Bounded condition-variable backpressure; production consumers receive enqueue wake and drain without waiting; reaping releases producers | [JSONL ownership](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [lifecycle](src/process/lifecycle.rs), [transport](src/process/transport.rs) | Runtime status/outcomes and subprocess I/O; unconditional `octarium.runtime` application logging is retired | [Process boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [diagnostic status](../../docs/spec/sessions/session-stream-controls-contract.md#capturing-streamabort-lifecycle-diagnostics) |
| [liveness_bridge](src/process/liveness_bridge.rs), [embedded inventory](src/assets.rs), [Pi assets](assets/README.md) | Process-owned bridge lease and independent public Pi observer extensions; no producer source rewrite or loader preload | [Observation bridge](../../docs/spec/sessions/subagent-observation-contract.md) |
| [history facade](src/history.rs), [wire](src/history/wire.rs), [entry](src/history/entry.rs) | Saved/get_entries wire records and conversion to neutral history entries | [History boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [saved opening](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [history/index](src/history/index.rs), [saved](src/history/saved.rs), [saved/observation](src/history/saved/observation.rs) | Session discovery, record-at-a-time hydration of already bound files (still retains full history), append/ancestry distinction and bounded saved observer index | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [dormant observations](../../docs/spec/sessions/subagent-observation-contract.md) |
| [history/pages](src/history/pages.rs), [neutral port bridge](src/history/pages/port.rs) | Read-only bounded append-order tail/older pages through `AgentCatalog::open_history_pages`; admitted v3+ files, reader-scoped cursors and source reset, not full hydration | [Pi page validation and remaining integration](../../docs/plans/11-14-scroll-memory/pi-history-pages.md) |
| [offline](src/offline.rs), [offline-settings.mjs](assets/offline-settings.mjs) | Session-free SDK catalog reader, model capabilities and recorded/default selection | [Read-only SDK settings](../../docs/spec/sessions/session-settings-contract.md#session-free-sdk-read-only-storage-contract) |
| [runtime](src/runtime.rs) | Lazy shared Node/Pi identity and launch/helper commands | [Packaging prerequisites](../../packaging/macos-release.md), [settings](../../docs/spec/sessions/session-settings-contract.md) |

`RuntimeSupervisor::poll_bounded(max_events)` is an additive raw Pi foundation:
it examines at most `max_events` queued records (stale or otherwise rejected
records consume the same budget), returns at most that many events, and proves
queue exhaustion only through an actual empty receive. Completions remain in
their existing per-session order; cross-session order is the supervisor's existing
unspecified map order. A bounded poll that stops at its quota does not retire a
finished live runtime or advance queue-response custody drain proof, so a later
bounded poll must observe the empty queue first. `poll()` retains unlimited legacy
behavior, and ordinary neutral `poll` still drains a whole `Vec`.
`poll_bounded_with_status(max_events)` exposes that observation directly: a
batch is drained only when this call observed an empty receive, retained
completions are empty, and the final reap did not join a stopping generation.
A stale-only or exact-quota batch therefore reports `false`; zero is a strict
no-op. The neutral override forwards the same raw result after normalizing
exactly once, so legacy `poll` keeps its old output-only contract.

The neutral optional `BoundedPoll` port is also exposed by `RuntimeSupervisor`.
Its quota counts source records examined, not envelopes, bytes, RSS or queue space,
and each deferred completion is its own record. `max_envelopes_per_record` is 2:
normalization may emit one tool event plus its presentation/output annotation, and
the pair is always emitted together within the `2 * max_records` result bound.
Both the bounded and ordinary neutral endpoints call the same
`normalize_polled_events` helper, preserving response correlation, native liveness
identity and Exited cleanup. `poll(0)` is a strict no-op; a positive call may be
empty after examining only stale records while valid records remain, which is not
exhaustion or custody proof, so consumers retain readiness and continue without a
fresh wake. `None` means the port is unsupported and must not silently fall back
to unbounded poll. No production caller is migrated to this port yet; `poll()`
remains the production path, and this does not claim the B5 intake issue is fixed.
This is a record-count boundary, not a byte, RSS, end-to-end intake, provider or
restart backpressure limit and does not prove whole-queue custody. Controls are in
[bounded poll tests](src/process/supervisor/tests/bounded_poll.rs) and
[bounded neutral poll tests](src/process/supervisor/tests/bounded_agent_poll.rs).

## Tests and non-Rust resources

| Entry | Coverage route |
| --- | --- |
| [domain_projection integration target](tests/domain_projection.rs), [committed append regressions](tests/domain_projection/entry_appended.rs), [recorded lifecycle replay](tests/domain_projection/window_lifecycle.rs) | Mounted history replay, message assembly, extension, diagnostics, activity and work-timing controls; entry_appended shares the history decoder without taking cursor/stream authority. The offline lifecycle recording keeps ended bodies across observation adoption and delayed canonical reads; late response IDs remain opaque, not native identity or exact-handoff proof |
| [protocol tests](src/protocol/tests.rs), [RPC tests](src/protocol/rpc/tests.rs), [subagent tests](src/protocol/subagents/tests.rs) | Wire/framing/normalization; additional decoder children are declared by their source owners |
| [saved history tests](src/history/saved/tests.rs), [saved observer tests](src/history/saved/observation/tests.rs), [index tests](src/history/index/tests.rs) | Ancestry, selection, saved observation hydration and discovery |
| [page tests](src/history/pages/tests.rs), [native page acceptance](tests/history_pages.rs), [fixture generator](tests/support/history-page-fixture.mjs) | Count/byte/scan bounds, reader-scoped cursors, source reset, exact installed SessionManager entries without provider or user data |
| [process supervisor tests](src/process/supervisor/tests.rs), [stderr retirement controls](src/process/supervisor/tests/stderr.rs), [bridge tests](src/process/liveness_bridge/tests.rs) | Rust process/generation/transport controls, no legacy app-stderr output, blocked-stderr lifecycle, and bridge lease behavior |
| [offline tests](src/offline/tests.rs), [offline-settings.test.mjs](tests/node/offline-settings.test.mjs), [runtime resolution tests](src/runtime/tests.rs) | Rust-launched Node discovery regressions, selection and runtime resolution |
| [liveness.test.mjs](tests/node/liveness.test.mjs), [subagents_bridge.test.mjs](tests/node/subagents_bridge.test.mjs), [observer-extension.test.mjs](tests/node/observer-extension.test.mjs) | Embedded public extensions, child persistence receipts, socket framing/backpressure and optional integration |
| [get_entries fixture](tests/fixtures/pi_get_entries.json), [title fixture](tests/fixtures/pi-session-titles.json), [title oracle](tests/support/pi-session-titles-oracle.mjs) | Integration inputs and retained title-comparison helper |
| [source layout controls](tests/node/source-layout.test.mjs), [installed controls](tests/node/installed/) | ESM/ownership/no-injection guards and explicit installed SDK/producer requirements |
| [installed public observer](tests/node/installed/subagents-startup.test.mjs), [SDK session fixture](tests/support/public-observer-session.mjs), [offline provider](tests/support/public-observer-provider.mjs) | Real foreground/detached/nested sessions, live-to-canonical receipts, parent settlement with child activity, independent capture identities and native runner close proof |
| [process safety controls](tests/node/process-safety.test.mjs), [ownership](tests/support/ownership.mjs), [network guard](tests/support/network-guard.mjs), [lifecycle](tests/support/lifecycle.mjs) | Authenticated process cleanup and offline Node fixture defense-in-depth; not an OS sandbox |

The installed scenarios use an offline scripted provider, not credentials or a
real model. They neither join captures to plugin executions nor certify steering,
parent-process-exit streaming or native Desktop behavior. Removed fork-bound
wire/control/outlive tests are not current acceptance requirements.

The `entry_appended` adapter validates source identity and decodes the committed
entry through the history owner, preserving unknown entries and malformed event
fallbacks. Recent custom notification types retain full generic content/details
and their source display flag; they are not aliases for the older detached-activity
schema. Explicit null `context_edit` records are context-only hidden metadata,
not transcript deletion. See the [archived bounded adaptation record](../../.archive/10-15-extensible-information-bodies/research/entry-appended-adaptation.md)
for pinned producer inspection, regression evidence and remaining limits.

`normalize_compaction_result` prepares a readable neutral summary and typed
boundary correspondence from validated compact results. The same message
normalizer handles saved compaction records; UI does not interpret raw result
keys. [Compaction integration controls](tests/domain_projection/compaction_stream.rs)
cover live outcomes and exact saved-entry reconciliation.

## Public extension observation

The app entry composes independent parent/child Pi observers. Optional integration
resolves only the documented `pi-subagents/required-child-extensions` export from
registered tool provenance; missing integration degrades explicitly. Parent
status/RPC notifications preserve stock inventory while independent captures use
their own session/capture namespace. No plugin source hashes, bundle filenames,
module-loader hooks, execution-owned identity guesses or runner argv rewrites
participate in production. Native/external coverage and exact execution controls
are distinct capabilities. See [current scope and limitations](../../docs/spec/sessions/subagent-observation-contract.md#public-extension-observation).

Superseded source-transforming observers, patch installers/manifests and their
exclusive controls/helpers are deleted. Existing wire decoders do not imply that
the new observer can manufacture execution facts unavailable through public
interfaces; there is no source-patching fallback.

## Normalized fact ownership

Consumers import shared message/history/activity facts from `octarium-domain`, and
model catalogs, selections and observation metadata from `octarium-agent-protocol`.
Pi does not re-export these types as another public route. The process API lives
at `process`; command encoding lives at `agent::commands`. `agent::runtime` owns
host adaptation, not command forwarding. Native Pi model/selection wire types
remain separate and are converted at the adapter boundary. Concrete Pi dev
fixtures remain permitted; they should use neutral owners for shared values.

Pi alone interprets native content shape, saved wrapper tags, usage keys,
retry scheduling numbers, unknown `contentIndex`, direct Bash IDs and unknown
event discriminators. The generic Domain/Backend consumers receive typed facts
and retain raw only as evidence. Native malformed/missing numbers stay absent;
unknown records remain lossless rather than becoming synthetic known messages.

`protocol::normalize_message` supplies title eligibility and context occupancy.
Positive unsigned input/cache usage sums retain priority over `totalTokens`;
zero/malformed split values keep the existing total fallback. Checked-add overflow
also falls back to a valid unsigned total, or None, never panic/wrap. Saved
custom/branch/compaction wrappers explicitly authorize normalized reconciliation;
ordinary message payloads cannot gain that permission by carrying a wrapper tag.
[Decoder controls](src/protocol/decode/tests.rs), [entry controls](src/history/entry/tests.rs)
and the projection integration suite cover these conversions.

## Scoped check routes

The [root README](../../README.md) is command authority. From the workspace:

```sh
cargo check -p octarium-pi --all-targets --locked --offline
cargo clippy -p octarium-pi --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-pi --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-pi --test domain_projection --locked --offline -- --test-threads=1
```

The [ownership contract](../../docs/spec/architecture/directory-structure.md) also routes
`cargo test -p octarium-pi --lib installed_sdk_discovery_regressions --locked --offline -- --test-threads=1`
and `node --test crates/pi/tests/node/*.test.mjs`.
Node must be on `PATH` or selected by `OCTARIUM_NODE_PATH` for the Rust discovery
driver. Offline Cargo checks require cached dependencies; they do not make SDK
discovery independent of its Node/SDK prerequisites. Use the root README for
formatting and combined gates.

## Related owners and status

[Domain](../domain/README.md) owns normalized reducer values; [Service](../service/README.md) owns
request custody, retained session admission and execution scheduling above the
supervisor. Typed clients use [API](../api/README.md), rather than encoding Pi commands.
Backend/UI production graphs exclude concrete adapters; Pi-specific dev fixtures
use the process and command owners directly, without compatibility forwarding.

[Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) records
implemented local transport and offline installed public-observer controls;
real-provider and native Desktop acceptance remain separate.
[Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md)
has bounded historical evidence and separate production integration limits.
Current source and test entrypoints are navigation evidence, not a fresh
installed-SDK, provider, native or whole-task acceptance claim.

## Safe process instrumentation

`src/instrumentation.rs` owns the enumerable static inventory and independent
process event definitions. Neutral `ObservationProducer` metadata belongs to
`octarium-agent-protocol`. The same producer owner/source/sequence travels
from stdout (including valid EOF tail), synthetic diagnostics and supervisor
completion into Backend. Allocation is independent of filters. Process spawn/exit,
command admission vs physical stdin write, protocol advisories and dropped-output
facts are separate. No argv/path/raw error/protocol content reaches safe records;
child transcript diagnostics remain unchanged. Desktop injects the optional logger;
there is no legacy sink or module-local writer initialization. Catalog coverage
and remaining detail gaps are listed in the application instrumentation matrix.

Backend supplies canonical service/workspace/session logging identity immediately
before a process start. Each runtime/stopping handle retains its bound sender;
observations share an immutable identity value rather than consulting a mutable
session map on delivery. Old events therefore keep their original identity after
rebinding/restart. Producer owner/sequence and generation stay separate; unbound
standalone supervisors retain owner-scoped session aliases. Failed start attempts
consume their one-shot binding. The [daily-output controls](../../.archive/unified-client-logging/daily-output.md)
exercise concurrent runtimes, failure, restart and an original Backend prompt.

The JSONL decoder retains `FrameResult::Malformed::raw_bytes` before lossy UTF8
conversion, excluding LF and the existing stripped CR terminator. Runtime child
transcript strings/errors are unchanged. Protocol-invalid logs use that original
count, not replacement-character string length. Cached launch versions are checked
with logging's single version-shape validator; absent/invalid values are omitted
without new discovery. Supervisor tests exercise real isolated subprocesses with
explicit/shared valid/invalid/absent cached launch facts, byte/count/lower-bound and
reap-truncation fields. A private cfg(test) bounded receipt channel observes actual
spawn/protocol emission outcomes outside lazy fields; integration testing uses at most three
fresh, complete suite runs only for attributable admission loss, not production replay
or deterministic delivery. Captures/limits are documented in the r5 milestone-B report.

The neutral host requires canonical launch requests and typed receipts. Pi alone
adapts supported file resume references and rejects foreign opaque handles; its
native supervisor start and `send_command` APIs retain their process semantics.
Extension replies use the dedicated typed, receipt-less delivery method.
Pi exposes its native response protection through the optional `QueueCustody`
port. Reservations pin exact session/generation responses across stop and
replacement; only producer join followed by poll drain supplies physical proof.
A stop result, accepted receipt or pin release alone supplies no such proof.

## Registered agent

[src/agent.rs](src/agent.rs) exports protocol/runtime/catalog mechanisms, not a
product profile. The [daemon Pi product](../../apps/octarium-daemon/src/agents/pi.rs)
owns identity, capabilities, cached availability, factory and registration.
Reading those launch facts uses only `runtime::cached`; unprobed,
not-installed and incompatible are distinct. Registration/host construction
never launches Node. Adapter test assembly is exposed only through the explicit
`test-support` feature and is not production composition. Active subagent controls still require fresh command
inventory in addition to the static feature declaration. Tool categories are
descriptive; current specialized UI rendering remains unchanged.

PiCatalog owns file candidate selection and bounded native source identity
interpretation for reservation admission. Foreign opaque references remain
unsupported, never fresh Pi launches. Generic Backend retains conflict claims,
canonical aliases/inodes and cleanup. The explicit-stop outcome can suppress
`Exited`; it is not proof that queue responses have physically drained.

`protocol/notice.rs` recognizes the exact native custom role/type
`subagent_supervisor_request` with validated producer details.
`protocol/notice/subagent.rs` also validates `subagent_control_notice`,
`subagent-notify`, `subagent_steering_notice` and
`subagent-incremental-child-notify`. Their private producer DTOs are translated
to the neutral `MessageNotice` kind and summary facts; no producer taxonomy
leaks into the renderer. These supply no ToolResult, execution identity, reply
authority or live child-state inference.
Mixed result notifications retain per-run outcomes, not their prose heading's
blanket “completed” claim. Existing detached-activity adaptation is independent.
Unknown/malformed custom records and downgraded user/XML text remain unchanged;
original content/details/raw and `display: false` visibility are preserved.
The native fixture and provenance are under `tests/fixtures/supervisor-request*`;
`tests/fixtures/subagent-notices.json` contains explicitly source-derived
synthetic controls for pi-subagents 0.88.1, not captured sessions or a runtime
version gate.
