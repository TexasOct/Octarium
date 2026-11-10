# octarium-ui-sessions

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

Owns retained main-session views, client drafts and typed Backend operations.
Read this page for composer behavior, observation adoption, original command
receipts, close presentation, session Dock adapters or inspection dispatch.
Backend owns execution, runtime startup/stop, history workers and release.

Automatic Dock restoration uses `SessionsHandle::restore_retained` with an explicit
logging scope; ordinary opens remain separate. The logging-only
[restoration tracker](src/controller/restoration.rs) retains origin through Busy /
backpressure retries and counts original correlated Backend-open receipts, never
panel creation or history readiness. App seals membership after its session
restore queue drains. The INFO summary covers attempted opens only; owner removal
records unobserved outcomes as abandoned, not cancelled or successful. See
[daily-output behavior and limits](../../.archive/unified-client-logging/daily-output.md).

Entry points: [Cargo manifest](Cargo.toml) and
[public facade](src/lib.rs). Consumers use
`SessionsHandle`, its selected reads/operations and `SessionPanel`; the internal
`SessionController` and mutable resource entity do not escape through the handle.

## Retained client and typed authority

`SessionResource` is a retained GPUI client resource, not the Backend runtime
resource. Its [client presentation](src/resource/client.rs)
owns adopted `SessionSnapshot` buffers, cursor/editor versions, drafts,
disclosures and an optional read-only saved preview. The transcript reader
borrows that retained data. This is the current source seam; older comments and
historical controller/reader evidence may describe predecessor runtime owners.

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Public selected operations | [handle.rs](src/handle.rs), [handle/operations.rs](src/handle/operations.rs): one shared controller owner, mounting, weak callbacks, typed mutations, a first-prompt handoff that seeds the retained composer and the last observed settings for pre-session pickers | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Borrowed reads and resource observation | [handle/read.rs](src/handle/read.rs): selected read lease, immutable `SessionObservation`, weak lifetime and compound checks | [Borrowed reader](../../.archive/gpui-widget-kit/ui-module-guidelines-retired.md#accepted-borrowed-transcript-reader) |
| Retained controller orchestration | [controller.rs](src/controller.rs), [controller/opening.rs](src/controller/opening.rs), [controller/runtime.rs](src/controller/runtime.rs): session/panel registry, retained opening and bounded observation intake | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Typed observation transport | [controller/typed_client.rs](src/controller/typed_client.rs): workspace/service identity, atomic bootstrap, cursor filtering, catalog query and resynchronization | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) |
| Original command handles | [controller/typed_client/commands.rs](src/controller/typed_client/commands.rs): retained requests and terminal outcomes across observation replacement | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| Backend request/receipt adoption | [controller/authority.rs](src/controller/authority.rs): opening/lease correlation, command purposes, prompt payload custody, recovery claim/import/ACK with bounded retry deadlines, extension and child-control dispatch | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md), [extension replies](../../docs/spec/sessions/extension-reply-contract.md) |
| Client-local draft IO | [controller/drafts.rs](src/controller/drafts.rs): async hydration, immutable revision-fenced transactions, import proof gating, completion wakes and close durability | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) |
| Exact close intent | [controller/authority/close.rs](src/controller/authority/close.rs), [controller/lifecycle.rs](src/controller/lifecycle.rs): preparation, decision, cancellation, commit and original close receipts | [Runtime owner](../../docs/spec/sessions/retained-runtime-owner-contract.md), [Dock closure](../../docs/spec/sessions/session-stream-controls-contract.md#dock-closure) |
| Thin intent adapters | [controller/commands.rs](src/controller/commands.rs), [controller/queue.rs](src/controller/queue.rs), [controller/settings.rs](src/controller/settings.rs), [controller/projection.rs](src/controller/projection.rs): prompt/settings requests, exact queue targets, returned drafts and admission notices | [Queue items](../../docs/spec/sessions/queue-control-contract.md#typed-queue-item-ownership), [settings](../../docs/spec/sessions/session-settings-contract.md) |
| Subagent inspection | [controller/inspection.rs](src/controller/inspection.rs): per-session/request read dispatch, result correlation and withdrawal | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| Retained presentation and adoption | [resource.rs](src/resource.rs), [resource/client.rs](src/resource/client.rs), [resource/observation.rs](src/resource/observation.rs): client state, snapshot fences, draft-local recovery import receipts and selected lease/opening/extension metadata | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| Draft-image validation | [draft_image.rs](src/draft_image.rs): byte/dimension limits, clipboard source expansion and decoded previews shared by the composer and pre-session drafts | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#pending-images) |

For command bugs, follow handle → thin adapter → `authority.rs` →
`typed_client/commands.rs`, then the [API](../api/README.md) and
[Backend](../backend/README.md) owners. Extension dialog controls pass API
`ExtensionAnswer::{Text, Confirm, Cancel}` unchanged through that chain; UI does
not construct or decode native reply JSON. Backend owns method, lease, version
and deadline validation; each agent adapter owns native encoding. The panel sink
reports command admission, not terminal delivery confirmation.
Persistent rename submits one `RenameSession` command; Backend owns startup
continuation and its original outcome. Unattached unsaved title edits use
`SetSessionTitle` without starting a runtime.
For stale observations, start with
`typed_client.rs` and `resource/client.rs`. Close sequencing has its own large
implementation in `controller/authority/close.rs`.

Late queue snapshots discover work; only a correlated claim result authorizes
import. The typed client retains an independent recovery consumer across ordinary
resynchronization and withdraws it on observation failure, close or workspace
release. Adoption flushes the visible editor, appends exact text and every image
occurrence, then records the transfer on the same `SessionResource` as its drafts
before ACK. With shell-injected `SessionDraftPersistence`, hydration precedes
editing and import, and a frozen payload/proof transaction must commit before
ACK. Uncertain writes retry their immutable payload and revision; newer edits
follow them. Rebuilding resources and the IO worker in the same local namespace
hydrates proofs and does not reimport after a lost ACK. Close waits for draft
settlement before commit and after the original terminal receipt; consumer
withdrawal releases unimported/in-flight claims.
Claims and ACKs retain original handles and use capped 100 ms–3.2 s retry backoff;
`DrainResult::next_retry` exposes deadlines without requesting frames while idle.
Without the injected port, a new draft owner has no durable import proof. Claim
alone does not prevent sequential duplication across independent client
namespaces, and the Backend's unimported in-memory ledger does not survive its
own restart. Controlled IO and real-store lost-ACK/rebuild tests are in
[controller/tests/drafts.rs](src/controller/tests/drafts.rs); store process-restart
evidence is separate from whole-desktop or native acceptance.

The typed controller remembers exact records only from its successful scoped
catalog request. Retained opens of those records use
`SessionOpenSource::Discovered(expected_summary)` (with or without cached initial
state); changed summaries are refused, not inferred from a pathless ID. Backend
revalidates the staged candidate before a singleton durable claim. The controller
captures the original source before presentation title normalization and preserves
it across admission retries; adopted snapshots cannot rewrite opening intent.
Pending newer catalog generations, failure, workspace release and a new Backend
binding remove eligibility for new selections. Explicit saved captures and Pathless fresh openings retain their
separate authority. Desktop seed discovery currently has a separate owner and
no unowned global-history row-click route; this does not claim GUI coverage.
See [the actual-controller opaque-candidate regression](src/controller/tests/discovered_opening.rs).

## Panel and composer branches

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Docked view and subscriptions | [panel.rs](src/panel.rs): retained state and subscriptions; [panel/dock.rs](src/panel/dock.rs): activation, title/menu and rename; [panel/view.rs](src/panel/view.rs): frame composition; [panel/notices.rs](src/panel/notices.rs): expiring feedback | [Stream controls](../../docs/spec/sessions/session-stream-controls-contract.md), [UI modules](../../docs/spec/ui/ui-module-guidelines.md) |
| Main transcript host adapter | [panel/transcript.rs](src/panel/transcript.rs), [panel/view_state.rs](src/panel/view_state.rs): shared-message events, frame scheduling, disclosure/scroll probes and exact Copy | [Borrowed reader](../../.archive/gpui-widget-kit/ui-module-guidelines-retired.md#accepted-borrowed-transcript-reader), [Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Composer and draft binding | [panel/composer.rs](src/panel/composer.rs), [panel/composer/view.rs](src/panel/composer/view.rs), [panel/draft_binding.rs](src/panel/draft_binding.rs): draft submission and exact editor synchronization, then the (removed 2026-11-09) `octarium-ui-composer` region, attachment rail, round actions, trigger chrome and model/thinking `Picker`; the NSH composer supersedes this surface | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| Image input | [panel/attachments.rs](src/panel/attachments.rs), [panel/image_viewer.rs](src/panel/image_viewer.rs): import jobs, previews and re-export of the shared viewer; resource retains draft payloads | [Pending images](../../docs/spec/sessions/session-composer-transitions-contract.md#pending-images) |
| Completion and local commands | [panel/completion.rs](src/panel/completion.rs), [panel/native_commands.rs](src/panel/native_commands.rs): original `DiscoverSessionCommands` admission, draft insertion and native actions | [Pi GUI boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [composer contract](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| Extension widgets | [panel/extensions.rs](src/panel/extensions.rs), [panel/extension_binding.rs](src/panel/extension_binding.rs): retained answers and request-scoped cleanup | [Typed extension replies](../../docs/spec/sessions/extension-reply-contract.md) |
| Model/thinking popup | [panel/settings.rs](src/panel/settings.rs): eligibility and admission; [panel/settings/picker.rs](src/panel/settings/picker.rs): retained picker construction; [model.rs](src/panel/settings/model.rs), [thinking.rs](src/panel/settings/thinking.rs), [context_usage.rs](src/panel/settings/context_usage.rs): trigger values and context ring | [Session settings](../../docs/spec/sessions/session-settings-contract.md), [component foundations](../../.archive/gpui-widget-kit/component-foundations-contract.md) |
| Inline settings viewport | [panel/settings/toolbar.rs](src/panel/settings/toolbar.rs): retained horizontal overflow, visible-control indices and keyboard focus reveal without changing trigger chrome | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| Session-only additional settings | [panel/settings/options.rs](src/panel/settings/options.rs), [confirmation.rs](src/panel/settings/confirmation.rs): grouped selects/booleans, explicit session scope, Cancel-first decision and original lease/revision revalidation | [Session settings](../../docs/spec/sessions/session-settings-contract.md#session-discovered-settings-authority) |
| Permission decisions | [panel/permissions.rs](src/panel/permissions.rs): exact advertised decisions, separate from extension dialogs; no editor-Enter approval | [ACP input design](../../docs/plans/11-02-acp-composer-readiness/design.md) |
| Read-only plan | [panel/plan.rs](src/panel/plan.rs): bounded, localized shelf for adapter-reported steps; turn completion never auto-checks unfinished steps | [Neutral plan](../domain/src/session/plan.rs) |
| Queue/status presentation | [panel/queue.rs](src/panel/queue.rs), [panel/activity.rs](src/panel/activity.rs): queue cards and session status; exact actions return through controller sinks | [Queue control](../../docs/spec/sessions/queue-control-contract.md), [Dock status](../../docs/spec/sessions/session-stream-controls-contract.md#session-status-in-dock-tabs) |
| Generic host registration | [host.rs](src/host.rs): session PanelKey, codec and retained panel registration | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |

The agent picker precedes the model and thinking controls. It displays immutable
session ownership, not the mutable project default. Another agent invokes the
host's atomic `CreateSessionWithProjectAgent` sink; no preliminary preference
write runs. Its original successful result permits new-session publication, never
source rebinding or draft consumption. The actual source Dock group is revalidated
after asynchronous Backend session admission. See
[agent selection](src/panel/settings/agent.rs) and the
[settings contract](../../docs/spec/sessions/session-settings-contract.md#project-agent-selection-and-immutable-session-ownership).

Agent, Connect/Model, Thinking, additional options and Retry share one toolbar
row. Live session availability flags supersede static `model_switch` /
`thinking_levels` capability evidence; cached selected values do not manufacture
unsupported controls. Disconnected session-only discovery shows Agent and Connect,
not model/thinking placeholders. Supported controls remain mounted while pending,
with their existing mutation guards. A bounded feature-local horizontal viewport
reveals focused triggers when the available lane cannot fit them, keeping context,
Stop and Send independent and reachable. It does not create a supplemental row or
change the original Agent/context appearance.

The model and thinking triggers use the shared retained
`octarium_component::picker::Picker`: grouped, searchable models and a compact
non-searchable level list. The picker owns the popup, search and list entities,
preserves its query on locale/catalog refresh and restores trigger focus on close.
Its popup width clamps to the viewport and scales with the interface; a short
level list fits its rows instead of reserving the full catalog height. Thinking
choices stay single-line; advertised descriptions appear only on hover, without
reserving a supporting-text row. Empty descriptions do not create tooltips.
[Search-field tests](src/panel/tests/settings/search_field.rs) cover adoption and
retained-query geometry; the other settings tests keep original commit/focus rules.

Slash discovery submits one `DiscoverSessionCommands` command, which may start or
join the session runtime. Its original handle spans attachment and catalog discovery;
the UI never follows an attachment result with a second query. Completion rechecks
service/session/generation and the retained editor target before adoption. Failed
or uncertain outcomes do not replay the command.

Live command metadata updates completion without another editor change. Explicit
application/Agent collision choices retain target custody through draft, queue
and recovery; editing invalidates it. Argument hints are bounded display-only
metadata. Capability-aware delivery is shared by draft binding, Send and submit
through the unchanged local wrapper over `octarium_api::session_delivery`; the
isolated NSH adapter uses the same pure resolver. Backend independently revalidates. Idle input behind a host-owned FollowUp queue
stays FollowUp. A paused queue exposes exact-head Continue, with the existing item
operation and independent Stop; it neither sends nor clears the visible draft.

Session-discovered primary selectors retain advertised labels, descriptions and
groups. Additional options require an inline session-only decision with Cancel
focused by default. Apply retains the captured fence; Escape, stale authority,
deactivation and closing cancel without a setter. This shelf and permission
cards are distinct retained owners. The typed client retains cancellable pending
permission registration after a validated bootstrap without blocking observation
or granting early authority. Closure, workspace release, terminal observation
failure and client Drop withdraw pending interest as well as granted guards;
ordinary resync retains it. Tests live in
[settings confirmation](src/panel/tests/settings/confirmation.rs) and
[permissions](src/panel/tests/permissions.rs).

The context control consumes only neutral occupancy and usage snapshots. An
observed capacity is used only for the same effective model; changing models
cannot reuse the old window. Latest/cumulative input/cache/output/reasoning counts
and context capacity use the same integer-safe lowercase `k`/`m` formatter for Pi
and Codex (for example `1.2k`, `2m`). Internal counters remain exact integers, and
overlapping categories are never summed.
Without a factual matching capacity, the original information glyph can still
expose actually reported totals or session occupancy. With no observed usage—or
only a retired, unreported observation—no new context control is manufactured. Session-only ACP occupancy never
invents model attribution, a model ring or unreported zero consumption. Effective
configuration changes retire its occupancy until a fresh observation. [Painted observation tests](src/panel/tests/settings/observations.rs)
cover that fallback, model isolation and the bounded read-only plan shelf.

Attachment import reads/validation/conversion use a process-wide FIFO admission
pool with two worker slots (`panel/attachments/import.rs`). Each `ImportJob` owns
its cancellable waiter: removal, obsolete retained previews and panel release
cancel queued work and signal running work at stage boundaries. A synchronous
codec keeps its permit until it returns; it is not forcibly interrupted. Slot
transfers and selection-order commits retain the composer contract. Import slots
are separate from Message's display-decoder budget; queued clipboard bytes and
already accepted draft payloads are not a global byte-bounded cache. Coverage:
`panel/attachments/import/tests.rs` and `panel/attachments/tests.rs`.

An inactive panel keeps its projection warm for a grace period
(`COLD_RECLAIM_AFTER`, 30 s), then releases everything it can rebuild from the
retained snapshot: projected rows, prepared payloads, reading documents, detail
scroll handles and list measurements. The shared snapshot, drafts, disclosure
state and runtime survive. Reactivation syncs once and returns to the captured
reading offset, or to the tail when the reader was following it. While cold, the
host skips projection work so the reclaim is not undone by the next render.
Coverage: `panel/tests/transcript/cold.rs`.

Session feedback banners stay local to the retained `SessionPanel` and disappear
after five seconds. Every new notice, including a repeated message, restarts the
deadline; an explicit clear or panel drop cancels it. Expiry also runs for inactive
tabs and changes only presentation, never draft payloads, command receipts or
runtime state. Virtual-clock coverage lives in [notice tests](src/panel/tests/notices.rs).

Shared projection, body rendering and scrolling continue in [ui-message](../ui-message/README.md).
Child views and workspace subagent selection continue in [ui-subagents](../ui-subagents/README.md).
The facade aliases `octarium_ui_message::transcript_input`; panel imports alias the
message crate as `stream`, rather than declaring a second local stream tree.

## Tests and scoped verification

| Scope | Read/run entry points |
| --- | --- |
| Controller behavior and authority adoption | [controller/tests.rs](src/controller/tests.rs), especially [typed_client.rs](src/controller/tests/typed_client.rs); child modules cover opening, settings, close, queues, inspection and runtime scenarios |
| Private typed-client and read fences | [controller/typed_client/tests.rs](src/controller/typed_client/tests.rs), [handle/read/tests.rs](src/handle/read/tests.rs), [resource/observation/tests.rs](src/resource/observation/tests.rs) |
| Painted main-session behavior | [panel/tests.rs](src/panel/tests.rs): composer, extensions, images, locale, reading/row/scroll geometry, transcript and lifecycle branches |
| Typed owning presentation and queue UI | [panel/tests/typed_read.rs](src/panel/tests/typed_read.rs), [client_presentation.rs](src/panel/tests/typed_read/client_presentation.rs), [typed_queue.rs](src/panel/tests/typed_read/typed_queue.rs) |
| Queued compact intent | [queue item tests](src/panel/tests/queue_items.rs): ordinary queue-row presentation and removal; automatic RPC dispatch occurs only after the retained resource is idle |
| Public normal-library composition | [tests/retained_sessions.rs](tests/retained_sessions.rs), with [boundary](tests/retained_sessions/boundary.rs), [open](tests/retained_sessions/open.rs) and [owner fixture](tests/retained_sessions/owner.rs) children |
| Host codec | [host/tests.rs](src/host/tests.rs) |

Use the [root README](../../README.md) check shapes, scoped to this package:

```sh
cargo check -p octarium-ui-sessions --all-targets --locked --offline
cargo test -p octarium-ui-sessions --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-ui-sessions --test retained_sessions --features test-support --locked --offline -- --test-threads=1
```

The `test-support` feature forwards message probes for dependent feature tests;
it is not a runtime service. Source-owned presentation fixtures live in
[resource/fixture.rs](src/resource/fixture.rs) under test
configuration; they are not production observation reducers.

Legacy controller tests are not kept as ignored leftovers: once their authority
moved to Backend, each test was either matched to a backend-owned equivalent and
removed, or removed as a UI-only projection with no remaining owner. Coverage
for that behavior lives in the backend suites; adding a UI-side assertion back
means writing a live test against the current chain, not re-enabling an ignored
one. [Quality](../../docs/spec/engineering/quality-guidelines.md) and
[test organization](../../docs/spec/engineering/testing-guidelines.md) define
evidence scope.
The [legacy continuation contract](../../docs/spec/sessions/legacy-session-continuation-contract.md)
is historical; use the current typed contracts linked above. The
[extraction archive](../../.archive/session-ui-split/implementation.md) retains
earlier names and failed receipts. [Current status](../../docs/plans/current-status.md)
records task-level backend acceptance without converting those receipts into new
passes or closing native acceptance. GPUI changes require the
[Kit skill](../../.agents/skills/gpui-kit/SKILL.md); layout/interaction changes also
require the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
