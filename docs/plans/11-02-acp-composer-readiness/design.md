# ACP composer readiness design

Status: **implementation wired; final acceptance pending**. See [scope](README.md)
and the current [implementation checkpoint](implement.md#implementation-checkpoint).
Section 2 records the historical design-time baseline, not the current feature
inventory. Session contracts remain normative; deterministic coverage is not a
substitute for real-provider and native-desktop acceptance.

## 1. Product outcome

A user can open a Codex ACP session, discover its real settings, edit a prompt,
attach supported images, use completions, send, answer tool permissions, prepare
follow-up messages and stop work without losing drafts or misreading state.
Every visible control has a real execution owner and an observable outcome.

This is a completion of the existing composer, not a visual redesign or a second
ACP-only application flow. Preserve the existing retained textarea, Quiet theme,
shared input frame, settings picker family and conversation reading width.

### 1.1 Readiness definition

A control is ready only when all five exist:

1. authoritative availability for this session and current lifecycle;
2. keyboard and pointer routes through the same admission owner;
3. a typed request and an exactly correlated outcome;
4. visible pending, failure and recovery states;
5. behavioral tests and the relevant provider/native acceptance evidence.

An honest unsupported state is a valid compatibility outcome for a peer that
lacks a feature. It does not close a missing Octarium implementation for a feature
that the selected Codex ACP server actually offers.

## 2. Source-backed baseline

These are observations of the design-time working tree, not new PASS claims.

| Input feature | Current implementation | Gap to close |
| --- | --- | --- |
| Text / Enter / IME | `ui-sessions/src/panel.rs`, `panel/composer.rs`; marked text guards and common submit owner | Preserve behavior; include ACP loading, refusal and unknown-outcome cases |
| Agent selection | `panel/settings/agent.rs`; project default receipt precedes opening a different session | Explain that this is an Agent implementation, not a model provider; retain source draft |
| Model / thinking | ACP profile lacks switching; `driver.rs` drops session response except ID; runtime returns empty selection/catalog | Retain session options, normalize them and execute real setters |
| Attachment | Existing image picker, paste/drop and bounded import workers | UI admits images up to 20 MiB while ACP content is capped at 1 MiB; negotiated image support is not checked |
| Send | ACP supports fresh-session `PromptDelivery::Now` and one outstanding prompt | Running UI chooses Steer/FollowUp although ACP supports neither; default retained mode is Steer |
| Stop | ACP cancel notification and nonqueueing Backend Abort path exist | Preserve cancel versus terminal distinction; extend clear/custody only with queue implementation |
| `/` completion | Application commands always included; ACP returns an empty command inventory | Adopt agent command updates; remove unconditional Pi-specific compact dispatch |
| `@` completion | Workspace directory query inserts literal `@relative/path` text | Preserve truthful path-text semantics; do not label it an uploaded/read file |
| Context | Neutral selection/usage incomplete for ACP | Show only real usage/capacity; unknown is not zero |
| Permissions | Driver selects RejectOnce or Cancelled immediately | Safe but prevents useful approval-required operations; add an actual decision flow |

Paths in this table are below `crates/` unless stated otherwise. Implementation
owners are enumerated in section 10.

### 2.1 Version boundary

The crate pins SDK `3.6.0`, lockfile schema `1.13.0`, process transport, ACP v1.
The installed schema already has stable `SetSessionConfigOptionRequest`,
`SetSessionConfigOptionResponse`, `SessionUpdate::ConfigOptionUpdate`,
`SessionConfigKind::{Select, Boolean}` and mode APIs. No SDK upgrade is assumed.
The typed `NewSessionResponse` has `session_id`, `modes`, `config_options` and
metadata; it has **no typed legacy models field**.

Static inspection of locally installed Codex ACP package `2.2.2` found model,
reasoning, approval/sandbox mode, collaboration and fast-mode configuration.
This supports designing the path, not claiming a successful runtime handshake.
Option IDs such as `reasoning_effort` are evidence about that adapter, not
constants to embed in Octarium's generic UI.

## 3. Interface and layout

### 3.1 Normal connected state

```text
[ image preview × ] [ image preview × ]

Send a message or enter a command…

[attachment]  Codex ACP ▾  <actual model> ▾  <actual reasoning> ▾  [session settings…]    [context] [send]
```

The diagram is structural: actual labels are localized and values are
session-discovered. Keep current semantic spacing, text sizes, radii and shared
control recipes. The screenshot's large empty transcript is not a reason to add
onboarding cards or decorative content.

- Agent remains first. Its tooltip/accessible name identifies session Agent
  selection. Switching confirms the project default and opens a distinct
  session; it does not rebind the active conversation or migrate its draft.
- Model and thinking remain the existing compact, searchable picker family.
  Their displayed values are confirmed effective values, never pending intent.
- Session settings is one quiet command opening a standard popover/panel for
  additional discovered options: mode, boolean model options, custom selects.
  Do not add a toolbar chip for every server option. Omit the trigger when no
  additional supported options exist.
- Safety-related mode changes show the advertised description and actual scope.
  A change that broadens permissions requires an explicit decision; do not
  preselect a permissive mode to make a tool succeed.
- With active work, Stop remains independent. A draft reveals an adjacent
  follow-up Send action, with the accessible name “Add follow-up message”.
  This means after the current turn, not interrupt/steer now.
- Queue cards retain exact order and existing bounded scrolling. Use a concise
  “After current turn” label; do not show unsent queue items as transcript turns.

### 3.2 Connection and feature states

Before session initialization, show “Model: read after connecting” and an explicit
“Connect agent” command. Activating a setting can offer that same command.
`EnsureSessionRuntime` creates/attaches a session without a prompt or paid model
request. It must not be disguised as an offline catalog query. Sending the first
prompt may still connect through the existing guarded first-prompt path.

The new early connection path must satisfy native-identity persistence and
opening guards before it becomes usable. No render path, background catalog
query or project selection automatically starts the process.

| State | Presentation | Interaction |
| --- | --- | --- |
| Unconnected | Read after connecting | Explicit Connect; preserve draft |
| Connecting / discovering | Loading text/spinner attached to the actual request | Prevent duplicate connection; editing and Stop/close stay valid where applicable |
| Ready | Confirmed value and available options | Normal selection |
| Read-only | Effective value without dropdown affordance | Explain why it cannot change |
| Unsupported | “Not provided by this agent” / “This model has no adjustable reasoning” | No fake options; concise explanation remains keyboard reachable |
| Applying | Old confirmed value plus pending indicator | Serialize setters; editor remains editable |
| Failed, known unchanged | Old confirmed value plus local error | User may retry a new explicit request |
| Outcome unknown | “Setting not confirmed” | Block affected send; read/refresh only, never replay setter automatically |

Unknown current values remain visible as raw agent-provided values. If a value
is a valid advertised selectable value, it remains usable even when Octarium has
no built-in translation. Do not disable a genuine custom reasoning value simply
because `ThinkingLevel::is_known()` is false.

### 3.3 Keyboard and narrow panes

- Enter submits; Shift+Enter inserts newline; IME composition never submits.
- Completion Enter/Tab accepts the suggestion first, never also sends.
- Escape dismisses the top overlay and restores the correct trigger focus.
- Picker confirmation returns focus to the retained textarea; clicking elsewhere
  respects that clicked destination.
- Tab traverses real standard controls in task order. Disabled explanations are
  reachable through the surrounding status/help surface, not hover alone.
- Preserve Send and Stop hit targets at narrow widths. Auxiliary session settings
  move into a labeled overflow; long model labels ellipsize with a full label
  available. If necessary wrap settings to another row, not into the editor or
  horizontal clipping. Validate the existing minimum pane and larger text.
- Placeholder and accessibility copy become Agent-neutral. “Pi” is used only when
  Pi is actually the bound implementation.

## 4. One neutral composer-controls Interface

### 4.1 Ownership

```text
ACP wire / process
  → ACP session controls module (normalization, correlation, bounded queues)
  → neutral Agent events / intents
  → Backend settings and input admission
  → typed API snapshots / commands
  → ui-sessions retained controller, draft resource and pickers
  → ui-composer borrowed presentation
```

Keep raw ACP enums, request IDs, `_meta` and JSON inside `octarium-acp`.
Backend and UI must not depend on that concrete adapter. No parallel ACP picker
state machine or special backend selected by string matching `codex-acp`.

The existing settings owner remains responsible for model/thinking provenance,
mutation serialization, deadlines and unknown outcomes. Extend that owner for
additional session configuration, rather than creating another settings engine.
The ACP-owned module hides option parsing, category mapping and wire correlation.

### 4.2 Proposed neutral facts

These are design concepts, **not declarations of existing Rust APIs**. Final
names and builders are selected during implementation; new evolvable public
records use the repository's public-interface conventions.

- A lease-scoped controls snapshot: session/opening identity, local revision,
  connection/discovery state and feature-specific availability/reason.
- Availability combines adapter implementation support, current session
  advertisement, model-dependent facts and lifecycle admission. Static profile
  bits alone cannot make a selector usable.
- Input facts: supported content kinds, effective serialized-content budget,
  running-delivery policy, command inventory and context/usage provenance.
- Configuration facts: opaque option key, label/description, semantic category,
  kind, grouped values, confirmed current value, mutability and source revision.
- A typed generic session-option mutation for extra options, reusing original
  RequestId, exact RuntimeLease, settings context and terminal-outcome retention.
  Model/thinking commands stay compatible and are projections of the same
  canonical option state, not independent writes to a second store.
- Typed pending approval facts and decision commands, independent of extension
  dialogs. `Capability::Approvals` is declared only after the full reply path exists.

Reuse `SettingsSnapshot` for effective selection and settings operations. Add the
minimum neutral input/config facts to shared snapshots; do not publish a second
entire session snapshot. Query, subscription and bootstrap share the same
immutable version. New generic controls require Pi and native Codex regression
coverage even when those adapters expose no extra options.

Model identity is adapter namespace plus opaque model ID. ACP does not imply an
LLM provider namespace; choose an explicit adapter-owned stable namespace rather
than splitting a model string or pretending it came from the Pi provider catalog.

### 4.3 Shared delivery resolution

One pure policy combines runtime phase, current controls and draft state to
resolve: immediate prompt, supported steering, supported follow-up, or refusal
with a reason. Controller admission owns it; draft-slot binding, button text and
button availability consume the same result. Backend independently revalidates.

ACP's new running policy is FollowUp, not the existing default Steer. Do not only
change the button while the retained draft still binds images/text to Steer.
Changing Agent/session/capability generation cannot retarget a pending import or
completion to another draft owner.

## 5. ACP session configuration

### 5.1 Startup and normalization

1. Preserve initialize capabilities and the complete new-session response.
2. Queue startup notifications with session identity and local receive ordering;
   do not drop command/config updates that arrive before `session/new` resolves.
3. Install initial configuration, then apply valid same-session updates without
   overwriting a newer observed snapshot with an older startup baseline.
4. Normalize select and negotiated boolean options, preserving opaque IDs,
   group order, descriptions and current values. Unknown option kinds are not
   advertised as operable; the agent's default remains in effect.
5. Use semantic categories (`model`, `thought_level`, `mode`, `model_config`),
   not fixed option IDs, to place common controls. Multiple matches retain server
   priority; other options remain accessible in session settings. Never infer
   reasoning choices for unselected models from the selected model's list.
6. Config options take precedence over duplicate legacy modes. Legacy mode-only
   peers can use the pinned SDK's `session/set_mode` path. Do not add an untyped
   `session/set_model` escape hatch for a field absent from the pinned schema.

Select is baseline configuration support. Advertise the client's boolean-config
capability only when boolean display, setters, confirmation and tests exist.
Do not advertise file-system, terminal, auth or custom capabilities merely to
get more options. The agent may execute its own tools; that is distinct from a
Octarium client implementing ACP `terminal/*` or `fs/*` callbacks.

### 5.2 Mutation and confirmation

A mutation captures exact session/lease, controls revision, option/value IDs and
original request owner. Revalidate the advertised value before wire send.
Remote setters use the SDK's nonblocking completion callback; the driver must
continue receiving cancel, permission decisions and updates while a setter waits.

Transport enqueue is acceptance only. The full setter response is applied before
publishing successful effective-selection evidence. `config_option_update` also
contains a full snapshot: replace, do not merge missing stale options back in.
An unsolicited update can change displayed state but cannot acknowledge an
unrelated pending request.

ACP v1 has no server revision field. Give startup, notifications and responses a
monotonic local observation sequence; carry it through the output queue. Reconcile
under the one session owner in receive order, reject old leases, and test a
notification before, during and after the setter response. Local receive order
is not proof of remote causality and never substitutes for exact request result
correlation. Conflicting/insufficient evidence enters synchronization or unknown
outcome instead of inventing a successful setter.

Model change may replace reasoning choices/current effort and remove other
options. Adopt the complete returned snapshot atomically. A subsequent reasoning
selection must validate against that new model-bound snapshot; old popup entries
are stale even if their text happens to match.

The normal settings contract allows live settings during Streaming/Retrying/
Compacting, without aborting, queueing a setter or restarting. ACP v1 permits
config mutation during a turn, so implement that path when the peer honors it.
A peer's explicit Busy/refusal remains visible; do not silently defer. Already
prepared work retains its captured settings. Serialize all local setters until
synchronization completes, not merely until the RPC is enqueued.

Connection loss settles pending accepted mutations exactly once as unknown when
the remote result cannot be proved. Recovery reads existing-session facts;
it does not resend setters or start a replacement session behind the user.
If the pinned protocol offers no side-effect-free fresh-config read, report that
limitation explicitly: no synthetic readback or replayed setter may clear an
unknown outcome. Explicitly opening a new session is a separate recovery choice.

## 6. Prompt payload and draft integrity

### 6.1 Text and dispatch

Preserve the existing original-request and draft-revision custody. The textarea
and images clear only for the matching accepted submission; pre-admission refusal
retains them. Later failure recovery must not overwrite newer edits. An accepted
unknown prompt is not automatically sent again or restored as certainly unsent.
A runtime receipt does not mean the turn has finished.

The first-prompt identity/settings/history barriers remain in force. Connecting
for settings cannot bypass them or authorize a prompt using stale settings.

### 6.2 Images

All three import paths use one admission policy before committing an image to the
draft. Keep two bounded import workers and the existing cancellation/owner rules.
A not-yet-connected session may prepare a preview, but it is visibly awaiting
capability validation and cannot be dispatched until negotiation succeeds.

- Image support must be advertised by the agent. Text remains available if not.
- Existing image count/source limits still apply, but the tighter adapter budget
  wins. Retain the current 1 MiB serialized `Vec<ContentBlock>` limit; it is a
  Octarium limit, not an ACP-specified limit.
- Compute base64 size as `4 * ceil(binary_bytes / 3)`, then include all text,
  MIME/JSON/string overhead and existing images. Final exact serialization at
  the adapter is authoritative. A nominal per-file limit alone is insufficient.
- Validate after image import and on later text edits as well as before sending.
  Show the offending attachment or prompt budget status immediately. If import
  refuses, keep prior draft content and explain supported size/type and removal.
- Do not silently resize, drop an image, convert it to a filename, or strip an
  oversized prompt. A future explicit optimize action is a separate feature.
- Lowering a capability or budget invalidates Send, not the user's retained
  attachment; removal and saving the draft remain possible.

This deliberately makes today's ACP payload budget visible rather than raising
buffers speculatively. A later increase requires memory, backpressure and process
resource evidence, not a UI-only constant change.

### 6.3 Files and completion

`@` continues inserting a workspace-relative path in text. Directory discovery
uses the existing validated workspace file service; it does not mean the file
was read or attached. Typed paths are ordinary prompt text, not a client filesystem
instruction. Keep stale-query/session fencing and Unicode cursor tests.

The paperclip remains “Attach images”. This proposal does not promise arbitrary
file upload because the current domain payload owns images only. Do not add a
file-looking chip or advertise embedded context before a separate typed resource
and permission design exists. ACP baseline `resource_link` support alone does not
make Octarium's file-import path implemented.

## 7. Running input, queue and Stop

### 7.1 Why an adapter-owned queue

ACP v1 provides one active prompt and cancel, not a generic native steering queue.
A Octarium FIFO behind the neutral `QueueFollowUp` / `QueueControl` and
`QueueCustody` Interface can fulfill the existing running-input promise without
changing ACP wire behavior. No Pi-native queue IDs or ACP extension are required.

Keep this queue in the ACP single-writer host, not the view or a second Backend
ledger. Do not advertise `QueueSteering`. Until the queue and custody are verified,
active-turn Send is explicitly unavailable with its draft preserved; that interim
state does not satisfy the complete-feature milestone.

### 7.2 Required semantics

- Bound item count and aggregate text/image bytes at acceptance. Initial proposed
  limits are 16 pending items and 8 MiB retained payload bytes, plus the existing
  per-prompt 1 MiB serialized-content limit. Queues and retained responses must
  have independent accounting; final constants require capacity tests.
- Enqueue issues a correlated `Prompt { queued: true }` response only after exact
  payload custody. FIFO order and duplicate/image-only occurrences are preserved.
- Do not call `StreamProjection::begin_prompt` at local enqueue: that would append
  a user transcript message before dispatch. Begin only at accepted ACP dispatch.
- Dispatch only after the exact active prompt's terminal `PromptFinished`, through
  current lifecycle/settings eligibility. No dispatch based on silence, tool
  completion, thinking output or a fabricated idle state. Cancelled/failed turns
  pause pending work; show “Resume queued messages” in the queue surface. That
  explicit command revalidates settings/lifecycle and resumes known-unsent items
  through the same queue owner, without submitting the editor draft. Uncertain
  dispatched work cannot be resumed or replayed as a pending item.
- Queue Edit/Delete/Priority use existing typed item transactions and exact
  inventory checks. ACP follow-ups can prioritize within the pending follow-up
  FIFO; they cannot acquire Steer semantics. Extend current action eligibility to
  express this difference; never relabel a priority item as native steering.
  Capture settings provenance at acceptance as the existing prepared-work contract
  requires. Before dispatch, revalidate that captured selection against the current
  authoritative controls. If a live change makes it incompatible, pause and offer
  explicit edit/requeue under the new settings or recovery/removal. Never silently
  send with changed settings or auto-switch the Agent back to captured settings.
- On known pre-dispatch refusal, recover exact original text/images once. After
  actual or uncertain dispatch it is not safely-unsent inventory and cannot be
  replayed or returned again as a pending item.

### 7.3 Clear/abort interlock is a blocking design requirement

The existing StopWork protocol sends clear, waits, then aborts. Adding an
auto-dispatching local FIFO creates a race: the active turn may finish between
those phases and start another queued turn. A clear response alone is not enough.

Extend the **neutral internal queue-control owner/port**, not the public view,
with a transaction-scoped dispatch hold covering clear, replay, abort and exact
operation settlement. A plain ClearQueue also has an explicit hold lifetime.
The hold must be acquired under the same single-writer serialization as dequeue,
carry exact lease/operation ownership, and fail closed on uncertain settlement.
Stop inherits an existing item transaction's hold rather than opening a second
clear. Adapter-specific boolean flags in UI/Backend are not acceptable.

If this cannot be represented safely by existing custody semantics, amend the
neutral queue-control Interface and conformance tests first. Do not enable
QueueFollowUp as a shortcut. Pi/native Codex behavior must remain unchanged.

Queue custody reservations survive process stop/replacement until producer join,
output drain and semantic response ownership are settled. Empty FIFO, transport
acceptance or process exit alone is not drain proof. Stop clears/recoveries and
aborts at most once under the existing original deadline; late replies cannot
restart dispatch or recover an item twice.

The stop UI moves through stopping to the explicit terminal prompt result.
Sending `session/cancel` only means cancellation was requested. Physical shutdown
is a separate close/release owner and never the first interpretation of Stop.

## 8. Slash commands and blocked decisions

### 8.1 Command inventory and routing

Retain same-session `available_commands_update` in the ACP controls owner. Expose
name, description and input hint through neutral command discovery; do not return
an unconditional empty list. Each update refreshes the currently advertised
inventory; stale completions cannot outlive their session or controls revision.

Separate application commands from Agent commands in completion presentation.
Preserve `/new`, `/clear` and `/abort` as documented application aliases; reserve
`/app:<name>` as an explicit, unambiguous application spelling. An advertised
colliding Agent command gets an “Agent command” completion with typed target
metadata, allowing its exact text to reach the Agent without the local parser
stealing it. Editing the selected command prefix invalidates that routing token;
arbitrary stale metadata cannot reroute a new draft. Typed ambiguous aliases
follow the documented application precedence and expose the explicit Agent choice.

`/compact` is capability-resolved rather than always an application alias:
use typed Compaction when the adapter implements it; otherwise use an advertised
Agent `/compact` as an ordinary prompt; otherwise show unsupported and retain
input. Agent commands keep their exact text/arguments and normal content rules.
Selecting a suggestion edits the draft; it does not execute. Do not mark a
chat-based `/compact` path as native Compaction capability or infer completion
from text.

Discovering commands on an unconnected session offers the same explicit Connect
path as settings. This replaces the existing completion-triggered implicit
runtime start with an intentional command, not a side-effecting catalog read.

### 8.2 Permission requests

An approval-requiring task must not silently fail because the UI has no answer
path. Replace immediate driver rejection only after a typed decision path exists:

1. Retain a bounded pending request under exact ACP session/lease and an opaque
   request token; keep the SDK responder in the driver, not a serialized snapshot.
2. Project tool/action context and the actual advertised option IDs, labels and
   kinds. Render a focused inline permission surface above the composer without
   discarding the draft; announce its relation to the waiting tool.
3. Present Reject/Cancel safely; approval is never a preselected/default Enter
   action. An “always” option is distinguished from one-shot consent and never
   fabricated if the agent did not offer it.
4. Decision admission revalidates request/session/option once, then responds to
   that exact SDK callback. Duplicate, expired or foreign decisions cannot approve.
5. Cancel/Stop, session close, requester disappearance or deadline responds with
   the ACP cancelled outcome and clears pending UI exactly once. Fail closed on
   output pressure or detached observers; do not leave a responder hanging.

Use a proposed maximum of 16 concurrent pending permission requests and a
five-minute decision deadline, cancelled on expiry with visible feedback. These
are Octarium policy, not protocol requirements; test them with a controllable clock.
Bound payload bytes within the connection event budget and queue concurrent
requests visibly; don't pretend every request can share one generic dialog ID.

The retained editor is editable while approval waits, but Enter from that editor
still means draft submission/follow-up, not implicit permission. Only explicit
focus/activation in the permission surface answers it. Stop remains available.

Full ACP custom elicitation forms, terminal authentication and client terminal/FS
services are separate negotiations, not implied by permission support. Existing
external authentication may remain the prerequisite; authentication failures
must name the Agent and preserve the draft with a recovery action.

## 9. Context, errors and recovery

Map usage only when the pinned peer sends a supported, attributable fact. Show
used/capacity or a percentage only when numerator, denominator, model and session
provenance are compatible. Usage without known capacity can show tokens without
a ring percentage; no usage shows “Usage not provided”. Never derive usage from
character count, unknown=0, or a Pi context table.

Prefer local, persistent composer feedback over transient toasts for actionable
failures. Explain the object, failure and next step: image too large, unsupported
content, model setter rejected, connection lost, or result not confirmed.

- Refused before acceptance: keep draft and let the user explicitly retry.
- Accepted settings with uncertain result: preserve confirmed state and uncertainty;
  block new/unsent affected prompts until an authoritative refresh resolves it.
- Accepted prompt with uncertain result: do not automatically replay; distinguish
  it from a definitely unsent recoverable draft.
- Closed process: no timer resurrection. Offer explicit new session/reconnect
  according to actual supported lifecycle; do not silently resume into a fresh
  ACP session while claiming historical continuity.
- Model/option changes or new generation invalidate old popup selections, pending
  completion results and obsolete capacity/usage facts, not the user's text.

## 10. Implementation owners and contract amendments

| Owner | Work |
| --- | --- |
| `crates/acp/src/driver.rs`, `connection.rs` | Startup state, bounded command/result envelopes, nonblocking setters, permissions, receive ordering |
| New `crates/acp/src/agent/controls.rs` beside `mod controls;` | Canonical session controls, normalization, config/command/usage updates and exact option mapping |
| `crates/acp/src/agent/runtime.rs`, `agent.rs` | Intent adaptation, dynamic facts, real receipts, implemented static capabilities; bounded FIFO/custody with a dedicated module if substantial |
| `crates/acp/src/stream.rs` | Keep controls out of transcript; begin queued turns only at dispatch and settle on explicit evidence |
| `crates/agent-protocol/src/` | Minimum neutral controls/options, permission and queue transaction hold contracts; no ACP imports |
| `crates/backend/src/backend/`, `sessions/` | Reuse settings/request ownership, input revalidation, synchronized queue eligibility, approval lifecycle |
| `crates/api/src/` | Typed commands/snapshot facts, immutable shared versions and original outcomes |
| `crates/ui-sessions/src/controller/`, `resource/`, `panel/` | One delivery policy, slot migration, dynamic settings, completion targets, import validation, approval and draft recovery |
| `crates/ui-composer/src/composer.rs` | Borrowed slots only; optional settings/feedback presentation, no runtime/protocol ownership |
| `crates/i18n/` | Typed IDs, natural Chinese/English and Agent-neutral copy |

Amend only the relevant contracts as implementations land:

- `session-settings-contract.md`: session-discovered catalogs versus offline
  catalogs, generic option source/confirmation, opaque reasoning values and
  connected-model-less initialization; retain live policy and unknown outcomes.
- `session-composer-transitions-contract.md`: capability-aware slot binding,
  image budget state, explicit discovery connection and command target custody.
- `queue-control-contract.md`: local-dispatch transaction hold, follow-up priority
  semantics, custody/drain and stop races; preserve existing clear/replay rules.
- `first-prompt-delivery-contract.md`: early session configuration connection
  still gates native identity, reads, uncertainty and first prompt.
- A scoped approval contract once the neutral typed approval channel is designed.

Do not rewrite historical PASS records to imply this proposal is accepted.

## 11. Alternatives deliberately rejected

- Hardcoded Codex model/reasoning lists: stale, account-dependent and wrong for
  another ACP implementation.
- Pi catalog fallback: violates immutable Agent identity and capability honesty.
- UI-only queue: loses accepted work on view disposal and bypasses custody/Stop.
- Treating new text as steering: ACP v1 does not guarantee it; custom extensions
  require a separately negotiated implementation.
- Making every selector clickable before discovery: a misleading interaction
  promise rather than feature readiness.
- Raising payload buffers without resource evidence: hides the import mismatch
  and changes memory/backpressure contracts incidentally.
- A duplicate generic settings engine: spreads correlation and unknown-outcome
  policy across modules; extend the existing deep module instead.
- Broad page redesign: unrelated to functional gaps shown by the screenshot.

## 12. Evidence consulted

Local source and installed schema are the version-pinned implementation basis.
Official pages were read during design, but may evolve after SDK 3.6.0; verify
actual installed declarations before writing code:

- [ACP v1 initialization](https://agentclientprotocol.com/protocol/v1/initialization)
- [ACP v1 session config options](https://agentclientprotocol.com/protocol/v1/session-config-options)
- [ACP v1 prompt turn and cancellation](https://agentclientprotocol.com/protocol/v1/prompt-turn)
- [ACP v1 slash commands](https://agentclientprotocol.com/protocol/v1/slash-commands)
- [Codex ACP upstream](https://github.com/agentclientprotocol/codex-acp)
  (main describes newer/unreleased features too; not evidence that local 2.2.2
  exposes them). No v2 or custom extension is required by this design.
