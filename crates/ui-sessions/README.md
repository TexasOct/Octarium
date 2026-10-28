# minipi-ui-sessions

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

Owns retained main-session views, client drafts and typed Backend operations.
Read this page for composer behavior, observation adoption, original command
receipts, close presentation, session Dock adapters or inspection dispatch.
Backend owns execution, runtime startup/stop, history workers and release.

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
| Public selected operations | [handle.rs](src/handle.rs), [handle/operations.rs](src/handle/operations.rs): one shared controller owner, mounting, weak callbacks and typed mutations | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Borrowed reads and resource observation | [handle/read.rs](src/handle/read.rs): selected read lease, immutable `SessionObservation`, weak lifetime and compound checks | [Borrowed reader](../../docs/spec/ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader) |
| Retained controller orchestration | [controller.rs](src/controller.rs), [controller/opening.rs](src/controller/opening.rs), [controller/runtime.rs](src/controller/runtime.rs): session/panel registry, retained opening and bounded observation intake | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Typed observation transport | [controller/typed_client.rs](src/controller/typed_client.rs): workspace/service identity, atomic bootstrap, cursor filtering, catalog query and resynchronization | [Observer snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) |
| Original command handles | [controller/typed_client/commands.rs](src/controller/typed_client/commands.rs): retained requests and terminal outcomes across observation replacement | [First-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md), [queue control](../../docs/spec/sessions/queue-control-contract.md) |
| Backend request/receipt adoption | [controller/authority.rs](src/controller/authority.rs): opening/lease correlation, command purposes, prompt payload custody, queue recovery, extension and child-control dispatch | [Composer restoration](../../docs/spec/sessions/session-composer-transitions-contract.md), [extension replies](../../docs/spec/sessions/extension-reply-contract.md) |
| Exact close intent | [controller/authority/close.rs](src/controller/authority/close.rs), [controller/lifecycle.rs](src/controller/lifecycle.rs): preparation, decision, cancellation, commit and original close receipts | [Runtime owner](../../docs/spec/sessions/retained-runtime-owner-contract.md), [Dock closure](../../docs/spec/sessions/session-stream-controls-contract.md#dock-closure) |
| Thin intent adapters | [controller/commands.rs](src/controller/commands.rs), [controller/queue.rs](src/controller/queue.rs), [controller/settings.rs](src/controller/settings.rs), [controller/projection.rs](src/controller/projection.rs): prompt/settings requests, exact queue targets, returned drafts and admission notices | [Queue items](../../docs/spec/sessions/queue-control-contract.md#typed-queue-item-ownership), [settings](../../docs/spec/sessions/session-settings-contract.md) |
| Subagent inspection | [controller/inspection.rs](src/controller/inspection.rs): per-session/request read dispatch, result correlation and withdrawal | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| Retained presentation and adoption | [resource.rs](src/resource.rs), [resource/client.rs](src/resource/client.rs), [resource/observation.rs](src/resource/observation.rs): client state, snapshot fences and selected lease/opening/extension metadata | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md), [composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |

For command bugs, follow handle → thin adapter → `authority.rs` →
`typed_client/commands.rs`, then the [API](../api/README.md) and
[Backend](../backend/README.md) owners. For stale observations, start with
`typed_client.rs` and `resource/client.rs`. Close sequencing has its own large
implementation in `controller/authority/close.rs`.

## Panel and composer branches

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Docked view and subscriptions | [panel.rs](src/panel.rs): retained transcript/composer entities, focus, active state, render composition and sink bindings | [Stream controls](../../docs/spec/sessions/session-stream-controls-contract.md), [UI modules](../../docs/spec/ui/ui-module-guidelines.md) |
| Main transcript host adapter | [panel/transcript.rs](src/panel/transcript.rs), [panel/view_state.rs](src/panel/view_state.rs): shared-message events, frame scheduling, disclosure/scroll probes and exact Copy | [Borrowed reader](../../docs/spec/ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader), [Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Composer and draft binding | [panel/composer.rs](src/panel/composer.rs), [panel/composer/draft_binding.rs](src/panel/composer/draft_binding.rs): textarea rendering, draft-slot transitions and exact editor synchronization | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| Image input | [panel/attachments.rs](src/panel/attachments.rs), [panel/image_viewer.rs](src/panel/image_viewer.rs): import jobs, previews and re-export of the shared viewer; resource retains draft payloads | [Pending images](../../docs/spec/sessions/session-composer-transitions-contract.md#pending-images) |
| Completion and local commands | [panel/completion.rs](src/panel/completion.rs), [panel/native_commands.rs](src/panel/native_commands.rs): backend completion reads, draft insertion and native actions | [Pi GUI boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md), [composer contract](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| Extension widgets | [panel/extensions.rs](src/panel/extensions.rs), [panel/extensions/binding.rs](src/panel/extensions/binding.rs): retained answers and request-scoped cleanup | [Typed extension replies](../../docs/spec/sessions/extension-reply-contract.md) |
| Model/thinking popup | [panel/settings.rs](src/panel/settings.rs), [panel/settings/model_list.rs](src/panel/settings/model_list.rs), [panel/setting_trigger.rs](src/panel/setting_trigger.rs): retained controls, grouped models and keyboard focus | [Session settings](../../docs/spec/sessions/session-settings-contract.md), [component foundations](../../docs/spec/ui/ui-component-foundations-contract.md) |
| Queue/status presentation | [panel/queue.rs](src/panel/queue.rs), [panel/activity.rs](src/panel/activity.rs): queue cards and session status; exact actions return through controller sinks | [Queue control](../../docs/spec/sessions/queue-control-contract.md), [Dock status](../../docs/spec/sessions/session-stream-controls-contract.md#session-status-in-dock-tabs) |
| Generic host registration | [host.rs](src/host.rs): session PanelKey, codec and retained panel registration | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |

The model popup composes the shared `minipi_component::search::PopupSearch`
with a non-searchable stock List. The panel retains query/list entities, filters
through its delegate and preserves the query on locale/catalog refresh. The
search field uses an inset rounded frame rather than List's fixed bottom-divider
input. Its 24rem popup width clamps to the viewport and scales with the interface.
[Search-field tests](src/panel/tests/settings/search_field.rs) cover adoption and
retained-query geometry; the other settings tests keep original commit/focus rules.

Attachment import reads/validation/conversion use a process-wide FIFO admission
pool with two worker slots (`panel/attachments/import.rs`). Each `ImportJob` owns
its cancellable waiter: removal, obsolete retained previews and panel release
cancel queued work and signal running work at stage boundaries. A synchronous
codec keeps its permit until it returns; it is not forcibly interrupted. Slot
transfers and selection-order commits retain the composer contract. Import slots
are separate from Message's display-decoder budget; queued clipboard bytes and
already accepted draft payloads are not a global byte-bounded cache. Coverage:
`panel/attachments/import/tests.rs` and `panel/attachments/tests.rs`.

Session feedback banners stay local to the retained `SessionPanel` and disappear
after five seconds. Every new notice, including a repeated message, restarts the
deadline; an explicit clear or panel drop cancels it. Expiry also runs for inactive
tabs and changes only presentation, never draft payloads, command receipts or
runtime state. Virtual-clock coverage lives in [notice tests](src/panel/tests/notices.rs).

Shared projection, body rendering and scrolling continue in [ui-message](../ui-message/README.md).
Child views and workspace subagent selection continue in [ui-subagents](../ui-subagents/README.md).
The facade aliases `minipi_ui_message::transcript_input`; panel imports alias the
message crate as `stream`, rather than declaring a second local stream tree.

## Tests and scoped verification

| Scope | Read/run entry points |
| --- | --- |
| Controller behavior and authority adoption | [controller/tests.rs](src/controller/tests.rs), especially [typed_client.rs](src/controller/tests/typed_client.rs); child modules cover opening, settings, close, queues, inspection and runtime scenarios |
| Private typed-client and read fences | [controller/typed_client/tests.rs](src/controller/typed_client/tests.rs), [handle/read/tests.rs](src/handle/read/tests.rs), [resource/observation/tests.rs](src/resource/observation/tests.rs) |
| Painted main-session behavior | [panel/tests.rs](src/panel/tests.rs): composer, extensions, images, locale, reading/row/scroll geometry, transcript and lifecycle branches |
| Typed owning presentation and queue UI | [panel/tests/typed_read.rs](src/panel/tests/typed_read.rs), [client_presentation.rs](src/panel/tests/typed_read/client_presentation.rs), [typed_queue.rs](src/panel/tests/typed_read/typed_queue.rs) |
| Public normal-library composition | [tests/retained_sessions.rs](tests/retained_sessions.rs), with [boundary](tests/retained_sessions/boundary.rs), [open](tests/retained_sessions/open.rs) and [owner fixture](tests/retained_sessions/owner.rs) children |
| Host codec | [host/tests.rs](src/host/tests.rs) |

Use the [root README](../../README.md) check shapes, scoped to this package:

```sh
cargo check -p minipi-ui-sessions --all-targets --locked --offline -j1
cargo test -p minipi-ui-sessions --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui-sessions --test retained_sessions --features test-support --locked --offline -j1 -- --test-threads=1
```

The `test-support` feature forwards message probes for dependent feature tests;
it is not a runtime service. Source-owned presentation fixtures live in
[resource/fixture.rs](src/resource/fixture.rs) under test
configuration; they are not production observation reducers.

Some legacy controller tests are explicitly ignored after authority moved to
Backend. Follow each ignore reason to the owner before claiming equivalent
coverage. [Quality](../../docs/spec/engineering/quality-guidelines.md) and
[test organization](../../docs/spec/engineering/testing-guidelines.md) define evidence scope.
The [legacy continuation contract](../../docs/spec/sessions/legacy-session-continuation-contract.md)
is historical; use the current typed contracts linked above. The
[extraction archive](../../.archive/session-ui-split/implementation.md) retains
earlier names and failed receipts. [Current status](../../docs/plans/current-status.md)
records task-level backend acceptance without converting those receipts into new
passes or closing native acceptance. GPUI changes require the
[Kit skill](../../.agents/skills/gpui-kit/SKILL.md); layout/interaction changes also
require the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
