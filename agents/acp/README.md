# ACP connection and stream projection

`octarium-acp` uses the official Rust `agent-client-protocol = 3.6.0` SDK with its
`process` feature. The SDK owns JSON-RPC, request correlation and stdio; this
crate uses its spawn helper and explicitly owns process shutdown and reaping.
It connects typed ACP v1 sessions and maps accepted updates to
the same `octarium_domain::session::event::SessionEvent` consumed by Pi and native
Codex. It has no GPUI dependency.

For Codex, use the existing `@agentclientprotocol/codex-acp` server (`codex-acp` on
PATH, or `OCTARIUM_CODEX_ACP_PATH`). A historical real control used server 2.5.0 and
Codex 0.165.0; it is not acceptance evidence for the current composer controls. `CODEX_PATH` is the server's override for its Codex executable. The crate
does not install either executable or replace the native Codex adapter.

## Module routes

| Module | Responsibility |
| --- | --- |
| `src/connection.rs` | Public typed connection, prompt receipts, cancellation, event wake and bounded application queue |
| `src/driver.rs` | Ordered SDK startup/config/mode callbacks, concurrent prompt/cancel, reserved terminal custody and latched errors |
| `src/permissions.rs` | Exact SDK responders, bounded pending decisions, deadlines and responding-consumer cancellation |
| `src/process.rs` | Owned child/process group termination and actual child wait |
| `src/agent.rs` | ACP host/catalog mechanisms and adapter identity; product profile and registration live in the daemon |
| `src/agent/catalog.rs` | Bounded initialize/list discovery, captured process/storage authority and exact native locators |
| `src/agent/host.rs` | Public runtime routing by local SessionId; independent process/conversation leaves and exact-session custody |
| `src/agent/runtime.rs` | Per-session runtime bootstrap, prompt/settings/permission receipts, live history, physical stop and drained-state retirement |
| `src/agent/controls.rs` | Canonical full configuration snapshots, opaque choices/presentation, legacy modes and bounded live command inventories/hints |
| `src/agent/queue.rs` | Separate bounded known-unsent FIFO, settings provenance, pause and explicit Resume |
| `src/agent/custody.rs` | Host-managed dispatch holds/gate, exact replay provenance and joined/drained custody |
| `src/stream.rs` | Accepted prompt ownership, message/plan projection, canonical entries and settlement |
| `src/stream/replay.rs` | Bounded load-response replay, stable imported identities and source-only continuation |
| `src/history.rs` | Adapter-owned retained history metadata codec; no ACP decoding in Backend or UI |
| `src/stream/content.rs` | ACP content to domain text, images and retained structured content |
| `src/stream/tools.rs` | Exact tool identity, partial updates, explicit status and result projection |
| `src/stream/terminal.rs` | Codex ACP v1 terminal metadata and accumulated output |

## Stream contract

`AcpStream::connect(config, SessionOptions::new(absolute_workspace), scope)` starts
a new ACP session. `scope` identifies one runtime attachment; use a fresh opaque
value for each attachment. Register `set_event_ready_wake` before submitting work,
then drain `poll()` on each wake. Enqueue happens before wake delivery. Both local
prompt admission and asynchronously received updates wake the consumer.

Apply only `StreamEvent::Session(event)` to `ConversationState::apply(event)`.
`Source` retains connection/control evidence, including prompt responses,
permissions and session/model/config metadata. `Refused` is a projection failure;
the wrapper fails any active prompt and closes the source instead of continuing
with a partially trusted stream.

| ACP source | Domain stream |
| --- | --- |
| Accepted local prompt | Canonical user entry, `AgentStart`, `TurnStart` |
| `agent_message_chunk`, `agent_thought_chunk` | Stable `MessageStart` plus text/thinking deltas; interleaved message IDs restore their own accumulated snapshot |
| `tool_call` | Exact source tool ID and immutable join name, input, presentation and `ToolStart` |
| `tool_call_update` | Only supplied fields change; content/location collections replace; output changes alone do not complete a tool |
| Pending / InProgress / Completed / Failed | Queued / Running / Succeeded / Failed; terminal output precedes `ToolEnd` and canonical tool-result history |
| Plan | `PlanUpdated` with source statuses |
| `usage_update` | Ordered absolute session context used/size; no inferred model identity or consumption counters |
| Matching prompt response | Canonical assistant entries, `TurnEnd`, `AgentEnd`, `AgentSettled`; ACP cancellation retains the domain's aborted-message semantics |

Prompt completion does not manufacture tool completion. Known tool IDs remain
available for late source updates after settlement. Foreign sessions, orphan tool
updates and conflicting terminal receipts are refused. Canonical entries and live
updates share stable producer identities; consumers must not append a second
transcript from `Source` notifications. No timer infers completion and no source
execution duration is fabricated. Message/thought chunks leave per-message state
unspecified: ACP has not supplied an individual completion fact. Interleaved
thoughts, prose, focus changes and tool completion do not invent one. The matching
prompt terminal supplies the final message outcomes and retires every exact
producer preview.

Codex ACP's unnamed `Think` tool with the source identity
`guardian_assessment:<reviewId>` is projected as `GuardianReview`, with the neutral
`Review` category. A supplied raw `reviewId` must match that identity; action-only
AIR input is also supported. The classification is retained through partial
updates, while exact call identity, arguments, output and explicit ACP status
remain authoritative. Review verdict text does not grant permission or finish a
tool. Ordinary `Think` tools and explicitly named tools keep their existing
classification. The UI uses the normal tool disclosure and a localized action
review summary; this does not introduce a transcript group boundary.

Codex ACP v1 sends output chunks in tool-call `_meta.terminal_output_delta`
(or `terminal_output`). For a known tool, metadata may establish tool-local
terminal output even without a content `Terminal` reference: classified
read/search commands can emit that form. A truly unknown tool ID remains refused.
The mapper accumulates plaintext chunks into ordinary domain `ContentBlock::Text`.
Identical consecutive chunks are legitimate and are not deduplicated by text. `terminal_info` and
`terminal_exit` are observations; a terminal reference is not a process handle,
and exit metadata does not replace the explicit ACP tool status. ACP v2's base64
terminal protocol is not negotiated by this client.

## Ownership and current limits

Historical discovery uses a separate bounded initialize/`session/list` connection;
it never calls `session/new`, `session/load` or `session/prompt`. Listings retain
the source native ID, workspace, title and timestamp through the registered
catalog. Pagination is bounded to 128 pages, 4,096 sessions and 8 MiB, with duplicate
identities/cursors refused. The owned catalog process is reaped on every outcome.

Opening an already-bound saved ACP session opts into runtime admission. It
reserves execution capacity and resumes the exact native session with `session/load`;
correlated bootstrap adopts the replay. The open receipt confirms retention, not
a successful attachment. Repeated opens of an already-retained session do not
start another load. A draft, discovery, or a history query cannot activate ACP.
Connect and an admitted first input still use the same admission path. The input
keeps its original completion and deadline through bootstrap and once-only delivery.
An unattached session with no retained history reports NotRunning rather than a
successful empty transcript. Already-retained history stays readable after release.
The opaque locator captures native ID, workspace and process/storage authority;
the registered executable and physical CODEX_HOME are pinned. Foreign locators,
changed authority and peers without load support are refused, never replaced by a
new session and never recovered by replaying an accepted prompt.

Load notifications spill to session-private SQLite storage, independently of the
ordinary live event queue. The 1 MiB per-notification limit remains; cumulative
notification count and history size are not session-lifetime capacity limits.
The ordered load-response callback closes capture, not a quiet timer. Replay
preserves user/assistant/tool order, stable source identities, original parents,
explicit tool states, source evidence and absolute usage. It emits no synthetic
prompt lifecycle or tool completion. Source-only continuation after the load
frontier updates the same imported entries without settling an unrelated live
prompt. Exact retained replacements use `HistoryEntryUpdated`, not duplicate
appends or a history read that could be lost on same-batch exit. Only imported
continuation of Load-seeded entries before the first successful history read or
accepted input receives `HistoryBootstrapEntryUpdated` provenance. This producer
window never expands or reopens; Backend's separately fenced one-shot first-input
handoff cannot authorize ordinary edits or unrelated history reads.

The [daemon ACP product](../../apps/octarium-daemon/src/agents/acp.rs) owns the
`codex-acp` profile, **Codex ACP（实验）** display, captured launch configuration,
factory and registration, alongside Pi and native Codex. The default remains Pi.
This adapter crate exports mechanisms rather than product/default selection.
The factory creates public `AcpHost`, which routes each fresh local `SessionId`
to an independent process/conversation leaf. Session settings, history, permissions,
queue receipts, dispatch holds and physical stop remain scoped to that leaf.
Stopping one session does not replace it or stop another. A stopped local session
may restore only its exact retained native locator, after physical and semantic
retirement; successful attachment has a new generation. A fresh start cannot
silently replace that old conversation. Joined leaves release heavy history/tool
state only after final semantic drain, zero response custody and no dispatch holds;
lightweight retired identity/physical-stop evidence fences later admission. The
profile supports SavedHistory, streaming, tool events, ModelSwitch, ThinkingLevels,
SessionOptions, Approvals,
QueueFollowUp, QueueControl and QueueResume, never QueueSteering. Static support is not
per-session availability: model/reasoning/options come only from the connected
session's full configuration inventory, never Pi's catalog. Offline model discovery
remains empty and side-effect-free; explicit Connect creates no prompt. Model-less
and reasoning-less sessions are valid. Mutations require the observed runtime
lease, configuration revision and exact advertised opaque value. They complete
from the original remote result, followed by the existing settings synchronization.
Cached facts do not resolve unknown mutation outcomes. Legacy modes require a
matching post-admission current-mode observation; an empty Ack cannot overwrite a
conflicting observation or manufacture confirmation.

Prompt/image input, cancellation, selection reads and authoritative live history
remain supported. Images require the initialized prompt capability. The shared
input budget matches the pinned SDK's serialized content array (including text
escapes, image multiplicity and base64), not just raw image bytes. Backend's first
session-discovered prompt automatically connects and waits for correlated
selection/history bootstrap as well as native identity and input admission.
Cached model/thinking choices are not replayed into the new connection.
Disconnected image drafts may be staged for that input, but only negotiated
capabilities and the exact serialized budget authorize sending them. Running messages enter an adapter-owned
known-unsent FIFO, not ACP-native queuing or steering. Its 16-item/8 MiB budget
includes retained clear/replay provenance. Only a poll may dispatch, after the
captured source batch and under exact generation/settings authority with no
transaction hold. Cancellation, failed turns and changed settings pause dispatch;
explicit Resume revalidates/rebinds only known-unsent inputs. Clear/replay retains
original occurrence identity and settings provenance; an unknown active prompt is
never replayed. Physical exit alone is not semantic custody-drain proof.

Live command updates replace the whole bounded inventory. Backend and UI share
that inventory and retain explicit application/Agent collision targets through
queue/recovery. Hints are presentation, never inserted arguments. Typed absolute
usage is session-scoped: unavailable counters are not zero, missing identity does
not authorize a model ring, and changed effective configuration retires old
occupancy until a fresh update. Additional settings require an explicit
session-only UI confirmation; primary selectors retain advertised presentation.
Settings triggers share one inline capability-driven viewport, with bounded
horizontal overflow and focused-trigger reveal. Stock Agent/context styling is
unchanged; unsupported controls are absent rather than disabled placeholders.

Extension UI remains unsupported. Restoring an ACP session requires an explicit
native locator and never converts an existing native Codex binding to ACP.

Permission requests retain their exact SDK responder and expose only the peer's
offered decisions through the typed Backend and inline UI. There is no implicit
approval or editor-Enter approval. Missing responding consumer, foreign request,
invalid/overflowing options, expiry, requester cancellation, Stop and teardown
fail closed with explicit cancellation. A responding consumer is scoped to a
usable retained client, not tab visibility or an arbitrary event subscriber.
Decisions validate the full lease/token/option; the original API completion means
the SDK reply was enqueued, not that the peer acknowledged execution. Backend
retains no-replay custody until authoritative settlement, including after a
successful Ack or an unknown outcome. Expiry settlement carries an explicit
timeout fact; Backend retains its generation/request identity so snapshot
coalescing cannot silently hide it, and UI announces a localized notice once.
Ordinary cancellation does not become a timeout. A pending prompt receives one matching
success/failure receipt before the closed event, including on disconnect,
shutdown or queue overflow. Cancellation can be sent while that response is
pending. A single bounded dispatcher publishes an accepted prompt before its
exact-target cancellation; duplicate or late cancellation cannot cancel the next
turn. Priority wakes yield to accepted commands and SDK I/O. The driver drains stderr without retaining private output, terminates
its owned process group, and awaits the actual child status. Only that successful
wait publishes physical exit evidence; `AgentStopOutcome::Forced` requires both
completed shutdown and that evidence. A timeout does not become a successful
stop. Accepted terminal events remain drainable after physical exit.

Application admission limits are 16 ordinary commands, 128 ordinary events,
8 MiB ordinary queued payload, and 1 MiB per update/prompt. One prompt and one
configuration operation retain terminal custody until polled. There are at most
16 admitted permission requests (1 MiB aggregate normalized payload, 64 options
per request) and 16 unpolled decision results, with five-minute request deadlines.
A separate bounded 34-event terminal ledger preserves settlements, decisions,
prompt and settings results in receive order under ordinary queue pressure;
cancellation has its own coalesced channel and reserved runtime receipt.

Retained history, cold tool records, cold message accumulators and startup replay
use owner-private temporary SQLite backing with a 1 MiB page cache per store;
closing the owner closes the connection and removes its file. There is no
session-lifetime 512-message, 1,024-tool, 4,096-entry or 8 MiB aggregate-history
limit. The live message hot set is 16; individual normalized messages and tool
records still have an 8 MiB working-set limit, and notifications remain limited
to 1 MiB. A genuine retained-history storage fault latches one advisory and stops
the source while draining the original prompt's terminal evidence. It cannot
later return a successful incomplete history.

Production prompt completion drains one message at a time before the original
source receipt, with at most three pending projected events. A corrupt cold
record does not erase other readable records, and exact preview IDs still retire
on failure. Explicit full-history results and public vector-returning projection
APIs may allocate the requested result; these bounds do not constrain the SDK's
internal transport/frame allocation. Startup defaults to 30 seconds; drop waits
at most 2 seconds for the owned worker.

## Validation

```sh
cargo ck -p octarium-acp
cargo ckt -p octarium-acp -p octarium-domain
cargo nextest run -p octarium-acp -p octarium-domain --locked --offline
```

`tests/connection.rs` uses a private Python ACP peer through the real SDK for
initialization/load, cancellation, permissions, disconnect, wake, size/overflow
and process cleanup. `tests/runtime.rs` validates bootstrap receipts, local/native
identity, live history, wake and physical stop through the neutral runtime port.
Its isolation tests use one registration host for multiple fresh sessions,
including identical per-process permission tokens and equal-generation dispatch
gates/holds. Stopped leaves retain identity fences without retaining heavy state.
`tests/backend_registration.rs` exercises explicit connection, real fenced
configuration mutations, first-image admission and exact permission decisions
through the production Backend with an empty offline catalog, plus FIFO dispatch,
settings-change pause/Resume, clear-before-abort Stop and two fresh sessions through
one actual registration/Directory, with independent settings/history and physical
stop. Its historical controls exercise paged read-only discovery, tab opening
without activation, replay larger than the ordinary event queue, exact native
re-attachment with stable entry IDs and a new generation, and final entry updates
surviving physical exit. Catalog tests fence retargeted storage symlinks; replay
and domain tests cover late imported-tool evidence and pre-bootstrap replacements
surviving stale reads. Private runtime tests cover bounded FIFO pressure, holds,
original receipt/ID custody, metadata and usage invalidation. It also contains
an explicit ignored current-provider registration control. Private SDK tests
cover expiry, consumer withdrawal, duplicate decisions and saturated cancellation;
Backend/UI tests additionally fence stale leases, unknown outcomes and late Ack. `tests/stream.rs` applies projected events to the actual
domain reducer, including queued output, explicit completion/failure, interleaved
messages, cancellation and late updates. `tests/installed.rs` verifies
the existing Codex ACP server produces both a completed activity and actual
command output in that reducer. It is ignored by default and makes a real model
request using the current Codex configuration:

```sh
OCTARIUM_CODEX_ACP_PATH=/absolute/path/to/codex-acp \
CODEX_PATH=/absolute/path/to/codex \
cargo nextest run -p octarium-acp --test installed --run-ignored only --locked --offline
# Full registration -> production Backend -> completed tool/output control:
OCTARIUM_CODEX_ACP_PATH=/absolute/path/to/codex-acp \
CODEX_PATH=/absolute/path/to/codex \
cargo nextest run -p octarium-acp --test backend_registration --run-ignored only --locked --offline
```

`--offline` limits Cargo resolution, not the model request. Sources:
[official SDK](https://github.com/agentclientprotocol/rust-sdk),
[Codex ACP server](https://github.com/agentclientprotocol/codex-acp), and the
installed version-pinned schema/renderer used by the controls above.
