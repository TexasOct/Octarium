# octarium-ui-subagents

## Current compiled boundary

The current facade compiles the neutral `subagents::model` and `stream` APIs;
retained GPUI surfaces described below are historical reference, not current
exports. The client projects actual `SessionSnapshot` facts into
`SessionRow.subagents` via `nsh/controller/session/subagents.rs`. The current
[`ui/subagents/panel.rs`](../../apps/octarium-client/src/nsh/ui/subagents/panel.rs)
calls shared `inventory_rows` directly inside the current Modern pane, following
actual selected-session changes and exact scoped disclosure. The client also
mounts explicit Inspect/Refresh through its worker-owned
`controller/session/child_inspection.rs`, using the existing Backend factory,
original handle and exact target/epoch correlation. Returned details distinguish
bounded live/source evidence, typed history errors/loss and unavailable facts;
canonical hydration does not suppress readable evidence when no canonical
renderer is mounted. Terminal Busy retains original no-replay custody, not a
fresh admission grant. There is no steering, runtime control or complete
canonical child-conversation renderer. Current acceptance is production source
review/compile evidence; tests are paused and native behavior remains open.

Scoped neutral verification is `cargo ck -p octarium-ui-subagents` and
`cargo nextest run -p octarium-ui-subagents --lib`. Historical renderer tests and
exports below are not an instruction to restore GPUI or run broad validation.

## Historical renderer reference

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

Owns retained subagent trees, inspectors, workspace conversation browsing and
child Dock conversation views. Read this page for exact agent identity, placement,
inspection freshness, child history rendering or independent steer drafts.
The crate presents execution facts; observation and view lifetime do not grant
runtime start, stop or keepalive authority.

Entry points: [Cargo manifest](Cargo.toml) and
[public facade](src/lib.rs). The facade exports
`SubagentsSurface`, `SubagentsBrowser`, `ConversationSource`, Dock panels,
placement/action callbacks and `render_subagent_stream`; `host` is a public
module for generic panel registration.

## Choose the module group

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Retained per-session surface | [subagents.rs](src/subagents.rs): observes the session resource, correlates selected inspection/reply, retains child transcript and exposes exact open-agent callbacks | [Observation ownership and admission](../../docs/spec/sessions/subagent-observation-contract.md#owners-and-data-flow) |
| Tree and display model | [subagents/tree.rs](src/subagents/tree.rs), [subagents/model.rs](src/subagents/model.rs): legacy/observed rows, nesting, labels, identity projection and source Copy choices | [Wire identity](../../docs/spec/sessions/subagent-observation-contract.md#wire-identity-and-compatibility), [retained rows](../../.archive/gpui-widget-kit/ui-module-guidelines-retired.md#retained-subagents-rows-and-material-3-preview) |
| Task inspector | [subagents/details.rs](src/subagents/details.rs): fixed child model/provider/thinking/context rows with unavailable values, no prompt preview/expansion, retained refresh facts, freshness-gated step motion, Refresh/original-task Copy and exact Open conversation action | [Simplified inspector](../../docs/spec/sessions/subagent-observation-contract.md#scenario-simplified-inspector-and-child-conversation) |
| Child control and view lifetime | [subagents/control.rs](src/subagents/control.rs): independent editor, exact steering request, producer receipt/uncertainty, read polling, activation and child body/toolbar | [Exact Agent Dock control](../../docs/spec/sessions/subagent-observation-contract.md#scenario-workspace-browser-and-exact-agent-dock-control) |
| Finished presentation window | [subagents.rs](src/subagents.rs), [subagents/control.rs](src/subagents/control.rs): the `FINISHED_LINGER` filter that releases terminal rows and the exact Agent view, keeps the inspected row and any view the Dock still mounts, and states a shown child's outcome | [Finished presentation release](../../docs/spec/sessions/subagent-observation-contract.md#finished-presentation-release) |
| Workspace browser | [browser.rs](src/browser.rs): retained selector/scope/scroll, source observations, aggregate groups and a toolbar shared across placements | [Browser scenario](../../docs/spec/sessions/subagent-observation-contract.md#scenario-workspace-browser-and-exact-agent-dock-control) |
| Dock presentation | [panel.rs](src/panel.rs): `SubagentDockPanel` and `WorkspaceBrowserPanel`, card composition, active/read withdrawal and retained-surface payload validation | [Dock controls](../../docs/spec/sessions/session-stream-controls-contract.md#dock-closure), [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Host keys and registration | [host.rs](src/host.rs): overview/Agent/browser codecs and registrations; Agent keys preserve full identity, browser keys carry workspace scope | [Agent identities](../../docs/spec/sessions/subagent-observation-contract.md#scenario-workspace-browser-and-exact-agent-dock-control), [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Producer evidence fallback | [stream.rs](src/stream.rs): public observed and private legacy adapters, structured messages, literal transcript fallback and separate task/output evidence | [Child conversation](../../docs/spec/sessions/subagent-observation-contract.md#scenario-simplified-inspector-and-child-conversation), [Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Canonical child transcript | [stream/canonical.rs](src/stream/canonical.rs): validated active-ancestry history replay, retained shared transcript state, disclosures, image overlay and viewport restoration | [Complete local child conversations](../../docs/spec/sessions/subagent-observation-contract.md#complete-local-child-conversations), [shared reader](../../.archive/gpui-widget-kit/ui-module-guidelines-retired.md#accepted-borrowed-transcript-reader) |
| Shared local controls/empty state | [controls.rs](src/controls.rs), [empty.rs](src/empty.rs): placement/close controls and quiet empty presentation | [UI modules](../../docs/spec/ui/ui-module-guidelines.md), [browser scenario](../../docs/spec/sessions/subagent-observation-contract.md#scenario-workspace-browser-and-exact-agent-dock-control) |

## Follow the cross-owner seams

The surface reads a `SessionObservation` and holds `WeakSessionsHandle` plus a
typed inspection sink. Dispatch/cancellation enters
[ui-sessions inspection](../ui-sessions/src/controller/inspection.rs)
and [authority](../ui-sessions/src/controller/authority.rs), then
[Backend](../backend/README.md). Protocol validation, complete session-file capture
and worker scheduling do not belong in this view; continue in the captured [AgentCatalog](../agent-protocol/src/catalog.rs) adapter
and [service child history](../service/src/child_history.rs).

Canonical history and bounded inspection evidence are distinct rendering paths.
`ChildTranscript` selects and replays typed active ancestry, deliberately
discards history effects, and supplies `TranscriptRevision::Child` to
[ui-message](../ui-message/README.md). Without a hydrated batch, `stream.rs` presents the
actual returned messages or literal/task/output fallback. It does not fabricate a
parent session or turn final output into a conversation.

Its revision key is a 32-hex-character content digest (`stream.rs::evidence_key`),
not the previous `format!("{batch:?}:{live:?}")` copy of the whole child history.
The same Debug bytes stream into two independent hashers, so equal content keeps
one key, a content change still produces a new key, and the retained key no
longer scales with history size. `ChildEvidenceCache` derives the live
projection, the bounded producer messages and all revision keys once when an
inspection is adopted (`set_observed_reply`/`replace_reply`), so rendering a
frame no longer re-clones live messages or re-hashes the history.

Canonical and live revisions are separate. `ChildTranscript` replays history only
when the canonical revision changes; observed messages enter the shared
`TranscriptRead::with_live_messages` tail instead of canonical timeline entries.
Producer keys retain live disclosure identity; actual commit IDs plus original
block offsets authorize handoff to committed rows. No text/name matching or
runtime ownership is introduced. Legacy bounded messages and literal fallback
retain their existing evidence semantics. Optional original message/tool-event
envelopes are normalized by Pi before snapshot adoption. The UI consumes typed
message/execution facts and never decodes those envelopes; real result metadata
and duration survive while legacy synthesized routing fields do not create extra
Source sections. Bounded Agent Copy exports the complete adapter-normalized
message source envelopes, including all rejoined blocks; evidence without typed
normalization keeps the literal preview fallback. Canonical Copy exports only
records on the selected ancestry. Running output updates the actual invocation activity, not a
second result message. Current child runtime metadata supplements validated
history before hydration; it never inherits the parent's model. The child stream
preserves all visible user messages, including the initial delegated task,
inherited turns and later steering. Prompt omission applies only to the fixed
facts inspector, never to the conversation stream. Finished current-producer
attempts replay through their execution-owned final leaf; a resumed attempt may
reuse the session file without extending the original attempt's conversation.
Projection-loss notices use adopted active-ancestry IDs and disappear after
recovery, independently of execution failures and native history errors.

The browser receives `ConversationSource` values from
[app hosting/subagents.rs](../ui-app/src/hosting/subagents.rs), whose
`sources()` currently combines eligible captures and retained open session IDs.
For workspace/main-tab eligibility changes, follow that assembly and hydration
call chain against the browser scenario contract. The local browser owns selector
presentation and scope retention. Placement and exact Dock reuse continue through
application composition. See [ui-sessions](../ui-sessions/README.md) for the retained
main-session owner and [domain](../domain/README.md) for neutral agent/tab identities.

## Tests and scoped verification

| Scope | Current tests |
| --- | --- |
| Browser retention, source changes and placement | [browser/tests.rs](src/browser/tests.rs), [panel/tests.rs](src/panel/tests.rs) |
| Exact codecs and retained rehosting | [host/tests.rs](src/host/tests.rs) |
| Inspection, freshness, same-name and dormant evidence | [subagents/tests.rs](src/subagents/tests.rs), [tests/observation.rs](src/subagents/tests/observation.rs) |
| Copy classification and literal fallback | [subagents/model/tests.rs](src/subagents/model/tests.rs) |
| Independent steering, uncertainty, close/reopen and toolbar Copy | [subagents/control/tests.rs](src/subagents/control/tests.rs) |
| Complete child replay, stable disclosures and paused viewport | [stream/canonical/tests.rs](src/stream/canonical/tests.rs) |
| Finished row release, inspected-row and running-ancestor retention | [tests/release.rs](src/subagents/tests/release.rs) |
| Public normal-library rendering and source Copy | [tests/subagent_stream.rs](tests/subagent_stream.rs) |
| Actual application Open conversation / Dock composition | [ui-app selected_controls.rs](../ui-app/src/app/tests/selected_controls.rs), including `rework_agent_real_open_event_keeps_label_and_updates_same_surface` |

Scope the [root README](../../README.md) commands to the changed branch:

```sh
cargo check -p octarium-ui-subagents --all-targets --locked --offline
cargo test -p octarium-ui-subagents --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-ui-subagents --test subagent_stream --locked --offline -- --test-threads=1
```

Application integration, backend admission and producer fixtures need their own
scoped checks. The [subagent contract](../../docs/spec/sessions/subagent-observation-contract.md#verification-boundaries)
keeps runner, adverse-lifecycle and native desktop acceptance separate from
virtual-window results. Current observation is routed through the
[public extension companion](../../docs/spec/sessions/subagent-observation-contract.md#public-extension-observation).
Independent session captures are the browser's only entries and count; native
plugin jobs stay internal, including when captures are empty or unavailable.
Session names or first user requests label captures without guessed task links;
legacy execution-owned observation/patch compatibility remains separately scoped.
Changed extensions require a fresh runtime.

The [child Stream plan](../../.archive/10-16-subagent-stream-window/prd.md) is archived at the
user's request. Its [verification record](../../.archive/10-16-subagent-stream-window/research/verification.md)
retains earlier package paths and blocked test-target evidence; current source
and tests must be checked afresh. Real-model and native compositor acceptance
remain open there. [Current task status](../../docs/plans/current-status.md)
is the task-disposition entry point. GPUI implementation requires the
[Kit skill](../../.agents/skills/gpui-kit/SKILL.md); layout/interaction changes also
require the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
