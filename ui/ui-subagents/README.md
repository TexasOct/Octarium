# octarium-ui-subagents

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

## Current compiled boundary

This crate owns the Subagents feature's state projection, NSH views and drawer
page descriptor. The client registers the page with the selected session's
source, drawer visibility, composition state and locale, and routes Inspect
intents to the `ui-sessions` request owner.

| Module | Responsibility |
| --- | --- |
| [subagents/model.rs](src/subagents/model.rs) | Shared `inventory_rows` ordering, nesting, filtering and identity |
| [stream.rs](src/stream.rs) | Child message projection, coherence, content-loss checks, evidence keys and canonical ancestry replay with its live tail |
| [reading.rs](src/reading.rs) | The retained child `Reader`: `ChildConversation` → shared `Presentation`/`ActivityGroups` → the one `octarium_ui_message::rows` DTO; refresh carries the last good reading |
| [evidence.rs](src/evidence.rs) | Bounded producer evidence for one adopted inspection, labelled as not a conversation |
| [view_model.rs](src/view_model.rs) | `SubagentsView` projected from one snapshot; `InspectionScope`/`InspectionIntent`/`InspectionView` records |
| [view.rs](src/view.rs), [view/](src/view/) | The NSH pane (scoped rows and disclosure), details (Inspect/Refresh, evidence) and child reading via the shared `message_row` in its child style |

The retained child reader still evaluates canonical/live presentation and status
on each adoption. An unchanged presentation reuses the existing rows Arc rather
than rebuilding groups and rows; unavailable recovery and locale/content/tool
changes retain their full invalidation paths. This is projection reuse, not
virtualization or permission to bypass inspection source fences.

`Reader::with_locale` accepts its owner’s shared `SessionLocale`; mutable replay,
namespace and coherent baselines remain reader-local. Each reader records the
locale used for its projected rows separately, so changing a shared formatter
still invalidates every retained projection. An unavailable reading keeps empty
rows across locale changes. New inspection readers and refresh placeholders
inherit the custody owner’s current locale, including before its first request.

The caller supplies `view::Source` (exact request/runtime/service/session/
incarnation scope plus observed facts), a composition freeze and an `Inspect`
callback. Inspect only emits an exact `InspectionIntent`; the original request,
its handle, no-replay custody and the per-request `Reader` live in
[`ui-sessions` inspections](../ui-sessions/src/controller/inspections.rs), inside
the same `SessionController` custody as drafts and queue. `ui-sessions` depends
on this crate, never the reverse.

Returned details distinguish bounded live/source evidence, typed history
errors/loss and unavailable facts. Terminal Busy retains original no-replay
custody, not a fresh admission grant. There is no steering or runtime control.
Native behavior remains open.

### Modern pane and localization

The shell owns the inspector card and heading; this pane only supplies a real
Inspect/Refresh toolbar and one vertically scrolling body. Compact hierarchical
rows show name, state icon + text and selection, using the shared `inventory_rows`
projection and Modern theme tokens. The shared `agent_row` recipe supplies the
preview's Chrome hover/selected fill, including their combined state. Each disclosure is one focusable View with
true accessibility `expanded` state, distinct from the row's `selected` state.
The two-line healthy-empty state uses the shared bot recipe only for a known,
complete, connected empty observation. Owner/snapshot unavailability, disconnect,
staleness, protocol/history failures and partial coverage stay visible outside
the default-collapsed observation disclosure. Recovery removes those summaries
from the same retained pane. Technical coverage, omissions and raw diagnostics
remain available in the disclosure rather than replacing the compact list.

The selected task shows six bilingual facts: role, source, model, provider,
thinking and context. Role is the actual projected node kind; source is the exact
observation producer ID. The current public DTO has no typed child runtime facts,
so unavailable values explicitly say no data; opaque bounded evidence is never
parsed or substituted with parent metadata. Task progress lists only producer
Step/HostStep descendants with real state and accessible status text. No reported
steps has its own empty copy. There is no fake scope selector or Open Agent
conversation action: neither is a capability in the current public callback.

Details, task, transcript, output and raw evidence remain separate segments.
Canonical/live child rows still use the shared `message_row`; changing segments
does not rebuild its disclosure state. Bounded evidence is visibly labelled and
capped at 16,384 characters per displayed field, with a localized truncation
notice. Selection and task-step keys include exact session/observation identity;
ordinary labels, state updates and locale changes retain the same row hosts.

`subagents_panel_localized(source, visible, composing, inspect, copy)` is the
pane entrypoint. The ambient-locale `subagents_panel` wrapper was removed once
its last caller migrated, so every caller supplies the resolved locale instead
of letting the pane guess one at mount.
`SubagentsCopy` is a `ReadSignal<Rc<RefCell<I18n>>>`; update the signal when the
resolved language changes (use `SignalEquals::Never` when reusing an `Rc`).
Locale is presentation state, never an inspection authority. Scope, exact
observation target and inspection generation are revalidated on actions;
composition freezes selection, disclosure, tabs and inspection.

## Follow the cross-owner seams

The client mounts this pane through its
[NSH composition](../../apps/octarium-client/src/nsh/README.md).
Inspection requests go through the `ui-sessions` owner above into the
[Backend API](../../api/README.md) and [service](../../service/README.md).
Protocol normalization and complete child-history capture belong to the
[AgentCatalog](../../agent-protocol/src/catalog.rs) adapter and
[service child history](../../service/src/child_history.rs), not to this view.

Canonical child reading uses the shared [Message](../ui-message/README.md)
projection and keeps live rows separate from committed ancestry. Unchanged
presentation reads reuse the previous outer rows Arc only when a usable reading
exists; unavailable recovery and locale/tool/metadata changes keep their full
invalidation path. Changed projections now reconcile immutable shared row records
against the prior usable rows using the shared message owner, rather than
introducing a child-specific matcher. This does not demand-gate inspections or
make child reading a second non-message scroll consumer. Bounded returned
evidence is not fabricated into a parent session or presented as a complete child
conversation. Observation or view lifetime never grants start/stop authority.
The [subagent contract](../../docs/spec/sessions/subagent-observation-contract.md)
also describes browser, steering and Dock behavior that is not mounted in this
NSH slice; those requirements remain migration gaps, not current exports.

## Tests and scoped verification

```sh
cargo ck -p octarium-ui-subagents
cargo ckt -p octarium-ui-subagents    # when changing tests
cargo nextest run -p octarium-ui-subagents --lib
```

Current headless NSH tests live in [view/panel/tests.rs](src/view/panel/tests.rs):
localized state/kind and six-fact copy, two-line empty state, true expanded and
selected accessibility states, retained row/step identity, real producer steps,
exact inspection custody, composition/disconnection gates and scope/epoch
invalidation. They do not replace native-window acceptance. The root
[verification commands](../../README.md#验证) own the final workspace gate.
The former `subagent_stream` target is not registered; old renderer test commands
are not current regression commands.

## Historical renderer reference

The old GPUI renderers, browser, Dock adapters and their uncompiled reference
sources have been removed; Git history retains their module maps and tests.
The [cleanup record](../../../.archive/nsh-reference-cleanup/README.md) identifies
replacements and remaining gaps. Former client-mounted panel tests depended on
removed client fixtures (`AgentFixture`, `picker::tests::fixture`); historical
results do not establish current acceptance.

The archived [child Stream plan](../../../.archive/10-16-subagent-stream-window/prd.md)
and its [verification record](../../../.archive/10-16-subagent-stream-window/research/verification.md)
retain earlier package paths and blocked test-target evidence. They are not
instructions to restore GPUI or proof that browser, steering, Dock, real-model
or native compositor gates are complete. See
[current task status](../../docs/plans/current-status.md) for task disposition,
[DESIGN.md](../../DESIGN.md) and the [UI contracts](../../docs/spec/ui/README.md)
for current UI guidance.
