# Session stream controls, retained bodies and locale changes

[Session contracts](README.md) · [Spec index](../README.md)

Current acceptance uses Rust unit and GPUI production virtual-window tests, with simulated events and the test platform's clipboard. The user requested no Python drivers or actual desktop windows. This supersedes mandatory desktop repetition in older task/research records. Preserve full production assertions and raw failures. Historical OS receipts remain evidence for their original source; OS accessibility/event bridging and native FPS require separate scope. See [Quality Guidelines](../engineering/quality-guidelines.md).

## 1. Scope and triggers

Use this contract when changing session display names, handling Pi session-name metadata, rendering Jump latest, adapting transcript input, exposing workspace-tab closure, retaining long information bodies, switching language, or suppressing metadata presentation. The source owners include `domain/session/catalog.rs`, `pi/protocol`, `pi/history`, `sessions/resource`, `ui/sessions/controller`, `ui/sessions/panel`, `ui/settings/locale.rs`, `apps/octarium-client/src/nsh/app/preferences.rs`, and `ui/workspace/dock/presentation.rs`.

The title contract follows the installed Pi 1.0.2 SDK. A title is display data; it does not authorize starting Pi, issuing `set_session_name`, or writing a session file. Stream navigation changes must preserve pending grouping and anchor cancellation. Dock controls request closure through the existing resource owners.

## 2. Signatures

```rust
PiEvent::SessionInfoChanged { name: Option<String> }
SessionEvent::SessionInfoChanged { name: Option<String> }

pub fn explicit_name(name: Option<&str>) -> Option<String>;
pub fn display_title(text: &str) -> String;
pub fn first_user_text(message: &NormalizedMessage) -> Option<String>;

SessionSummary::display_name_or<'a>(&'a self, empty: &'a str) -> &'a str;
TranscriptScrollerState::navigation(&self) -> u64;
ScrollbarHandle::set_offset(&self, offset: Point<Pixels>);

SessionController::request_close<C: AppContext>(
    &mut self, id: &SessionId, now: Instant, cx: &mut C,
) -> Option<CloseRequest>;
SessionController::cancel_close<C: AppContext>(
    &mut self, id: &SessionId, cx: &mut C,
) -> bool;
SessionController::confirm_stop_and_close<C: AppContext>(
    &mut self, id: &SessionId, now: Instant, cx: &mut C,
) -> Result<StopDirective, CommandFeedback>;
```

The dock adapter uses the public `PanelHandle::from_view` boundary and delegates the wrapped panel's identity, view, serialization, activation and lifecycle methods. Its `closable()` remains false so stock dock removal cannot precede resource confirmation.

The body seam uses `retained_text::render(key: String, source: SharedString)` for selectable leaves and `markdown::render_shared(id, source: SharedString, tokens, mono)` for prepared Markdown. `Content` retains its complete shared text and computed Markdown eligibility. Language selection enters `AppView::select_locale(preference, window, cx)` and updates mounted owners through `AppView::apply_locale_to_retained(window, cx)`.

## 3. Data and ownership contracts

### Display titles

`SessionSummary.name` holds the explicit name. `name_display: Option<Arc<str>>` caches its display form; `first_message: Option<Arc<str>>` caches the first-user fallback. Title reads use explicit display data, then the first-user fallback, then localized unnamed text. The panel caches the corresponding `SharedString`, including its unread variant.

Choose the first user message with nonempty extracted text in append order. String content remains intact. For array content, join only text blocks with one ASCII space. Assistant content and image-only messages do not supply a fallback. Whitespace-only extracted text counts as the first message; it may display as an empty title. Preserve raw message data separately.

Display normalization replaces C0 and DEL characters with spaces and applies JavaScript trim semantics. FEFF is trim whitespace; NEL is not. Preserve interior whitespace and Unicode without normalization. Visual truncation belongs to layout. Do not copy or normalize a large prompt on every title read or scroll redraw.

An explicit name is present when its JavaScript-trimmed source is nonempty. A C0-only or DEL-only name remains explicit even when display normalization produces an empty string. Empty, null or missing name metadata clears explicit precedence and restores the cached first-user fallback. History discovery, retained/live messages, correlated state, inactive tabs and saved reopening use the same rules.

### Name metadata

```json
{"type":"session_info_changed","name":"Named by Pi"}
```

The protocol converts this standard event to typed metadata. Apply ownership and accepted-generation guards before changing the name. Ignore foreign, stale, closed or quarantined owners. A valid update changes cached title data without adding a transcript row, warning, activity, unread badge, or source/stream provenance revision. Future unknown event types retain the existing conservative handling.

Empty tab creation stays dormant. An actual accepted user message supplies its fallback. Rejected prompts and unsent drafts do not change the title. Explicit user/Pi naming remains a separate operation.

### Navigation and Jump latest

Keep the same virtual `ListState` and logical-offset contract. Jump latest is a 32 px absolute overlay inside stable Log bounds, with right/bottom insets and opacity-only fading. Retain its localized accessible label and actual tail action. Showing, hiding or fading it must not change stream height. Only its button region intercepts input.

Ordinary descendant redraws reuse retained transcript rendering. The parent scroller observer reconciles pending grouping or restoration only when relevant work exists. The row renderer captures a weak scroller handle to avoid a panel/resource retention cycle.

Wheel input records navigation during capture before the raw `ScrollableMask` consumes it. Count each nonzero vertical packet once and coalesce observer notification. Respect hit testing, occlusion and propagation.

Scrollbar input uses a private handle around the same list. It shares an `Rc<Cell<u64>>` navigation epoch and an `Rc<Cell<bool>>` pending-observer flag with the retained scroller. Every user setter advances the epoch before delegating to raw `ListState`; the notified retained-scroller render consumes the flag and schedules the existing coalesced observer. Delegate viewport, offset, content size and drag lifecycle methods. Keep the wheel mask on the raw list to avoid double counting. Programmatic splice, remeasurement and anchor restoration do not advance the user-navigation epoch.

Hide scrollbar chrome while retaining the same scroll owner, offsets and navigation invalidation. Read current measured geometry after layout. A queued restoration must reject subsequent wheel, keyboard or Jump latest navigation, including a nonzero scroll movement within the same logical row. Pending grouping can apply when affected sources leave the viewport or tail following resumes. Source, width, disclosure and navigation changes must cancel or rebase stale restoration.

### Independent stream activation in split docks

`AppView::open_session_panel(summary, window, cx)` is the common creation and
selection path. With a `WorkspaceDock`, it calls
`SessionController::open_retained` and `focus_docked`. The latter records the
selected identity without changing resource activation. `bind_session_panel` installs sinks and locale,
registers the retained panel, and selects it through the dock. Saved-slot
replacement preserves the saved active index. Each tab group's deferred
`TabPresentation::set_active` callback owns its session's mount state.

Every displayed session in a split layout stays active even when keyboard focus
or catalog selection moves to another pane. Selecting a tab pauses only the
hidden session in that same group. A retained inactive session still applies
runtime events. Creation and selection must not globally deactivate the
controller's previous focused resource or manually activate a dock-managed panel.
The dock caches delivered activation, so an out-of-band resource change can leave
a visible stream suspended until its tab is switched away and back.

For a host without a dock, the same helper uses `open_or_focus` and explicit
panel activation to retain the existing exclusive presentation behavior.
Runtime ownership, command sinks and persisted dock identities keep their
existing session scope.

`ui::app::tests::multi_stream::split_streams_remain_mounted_through_selection_creation_and_live_updates`
restores a left pane with a hidden sibling and two vertically split right panes
inside stock Root. It verifies visible conversation bounds, per-group mounting
through programmatic selection, actual pointer tab clicks and creation,
selected-identity bookkeeping, identity/generation-guarded text updates,
independent active renders, hidden-tab retention, and unchanged panel/scroller
identities. This is virtual-window presentation evidence; it starts no Pi process
and makes no native compositor or provider claim.

### Dock closure

Each session, file and unavailable placeholder exposes the shared close control. Stop click propagation so an inactive tab can be closed without first activating it. Use `PanelStyle::TabBar` to keep the control visible for a single-panel group.

Session closure calls the controller entry points above. An idle tab is dismissed
on close; active work first waits for the existing Cancel or Stop and Close
decision. After approval, dismiss the exact tab on the next hosting pass, with a
UI target below one second, independently of backend cleanup or its outcome.
Cancellation retains the tab, runtime, draft, queues, scroll state and generation.

Runtime reclamation is best-effort asynchronous work with a ten-second stop
deadline. Keep the Session owner and original preparation/commit receipts alive
after dismissing its tab, including across workspace switches. Cleanup refusal
or timeout must neither block tab dismissal nor reopen the tab. Only a matching
generation acknowledgement permits successful backend teardown; stale
acknowledgements and local UI dismissal are insufficient evidence of release.

Tab-close confirmation inspects only the captured session. Another session's
running turn does not require confirmation for an idle target. Read-only history
and model-catalog loading also do not require a stop decision; their original
preparation and cancellation receipts still settle through the Backend. Newly
constructed session panels inherit the controller's current locale immediately,
including the localized unnamed title.

Native shutdown derives an outstanding decision from the retained close intent
as well as its resource phase. A dormant automatic close has no generation to
present as Stopping; its Decision-shaped phase alone must not open a task
confirmation while the intent is Submitting or Admitted.

`CommitSessionClose` retains its original request in queued admission while a
physical runtime capture is contended, bounded by the existing two-second
`PREPARATION_ADMISSION_BUDGET`. Revalidate the token, opening, source and runtime
proof before execution; a successful draft must not acquire the runtime lock a
second time before release admission. Cancellation, expiry, poison and changed
ownership remain terminal for that request. Multiple waiting observers of the
same token share the admitted release. Never replay a completed Busy refusal or
infer physical release merely from an idle agent or an accepted close command.

File closure uses the existing Save, Discard and Cancel coordinator. Cancellation, failed saves and in-flight saves retain the buffer and leaf. Keep overwrite/recreate decisions and failure feedback. Placeholder closure removes its exact entity, clears its pending restoration slot and saves the live layout; late callbacks cannot resurrect it. Dragging and reparenting are visibility changes and do not authorize stopping a resource.

### Session status in Dock tabs

`SessionPanel::title` renders the session name and `tab_status` indicator inside
the existing resource-aware Dock title. The Stream has no inner title/status
row. Keep unread activity in the cached title's bullet suffix; an extension's
`setTitle` value remains available as the title tooltip.

The indicator reads the retained resource's runtime and conversation phase.
A crashed runtime shows a static error dot. Starting uses a blue pulse and
Stopping uses a warning pulse. Otherwise the conversation phase supplies the
status, with runtime as the fallback for settled or aborted phases. Queued and
running work use the semantic blue `MaterialTokens.tertiary`; waiting uses a
static warning dot, retrying/compacting use a warning pulse, and failed work
uses a static error dot. Settled dormant/idle sessions have no indicator.

Give the 7/16 rem dot a localized accessible label and tooltip (7 px at the
16 px base rem). Shared `octarium_component::activity::dot` uses the pinned
`AnimationExt::with_animation` with `repeat_synced()` for opacity, so reduced
motion keeps the dot visible without scheduling animation frames. Session owns
the status interpretation; the shared recipe owns dot presentation and is also
used by terminal-agent icon-corner badges. The shared Dock retains selection,
dragging, close controls and snapshot behavior.

`crates/ui-component/src/activity/tests.rs` checks accessible labels, reduced
motion and stopped animation for steady states. Terminal title regressions live
in `crates/ui/ui-terminal/src/panel/tests/title.rs` and check status refresh without
PTY output plus icon-corner placement, appearances, rem scaling and narrow/wide
windows. These are helper/real-title GPUI TestPlatform controls, not evidence of
an inactive production Session Dock tab or native compositor pixels.

Copy fixtures must click currently visible document content. Removing a header
changes the viewport center, which may fall outside the Markdown document after
scrolling. The long Skill regression chooses an observed Markdown block inside
the current viewport, then keeps the original full-source Copy, reflow, wheel
navigation and cache-reuse assertions.

### Work duration

The retained Backend session owns a monotonic work start. Semantic Running,
Retrying and Compacting share that start across tool calls, message updates,
turns and retry/compaction cycles. Starting a transport alone does not start work.
Waiting for user input and authoritative settlement end a span; an accepted
extension reply starts a new span. Stopping retains the start until its matching
stop acknowledgement or process exit. Apply the existing session and generation
guards before observing work boundaries. Repeated settlement does not append a
second duration.

Starting a clock does not advance a transcript content revision. The panel's
synchronized phase input also includes the work start, so replacing a legacy
empty-stream placeholder still updates correctly without inventing token work.

An active panel shows a localized elapsed label at the left above the composer,
including while prose, Thinking or tools stream. A separate retained child view
ticks once per second without reformatting or rebuilding transcript content.
Hidden panels stop ticking; their Backend work start continues, so reactivation
shows the full elapsed time. Read live timing from the canonical snapshot rather
than a saved-history preview.

Each completed span adds a `TimelineItem::WorkDuration` outside action chains.
Its annotation does not interrupt tool-call/result correlation across user input.
Keep its position after an unfinished stream without synthesizing a completed
message. Preserve measured boundaries when live messages reconcile into saved
history; switching to unrelated history drops unmatched boundaries. These local
measurements live with the retained session, are not written to Pi JSONL, and are
not reconstructed after restarting the application. Old saved history supplies
no invented durations.

### Independent context-compaction item

Actual compaction start creates a neutral Stream information item with its own
source and outcome identity, not a five-second notice. It is the one
informational group boundary: it renders as a first-level item and may split
the surrounding process chain before and after it. End updates that same
operation to its real outcome; success does not settle the whole agent turn.
Committed compaction history supplies a completed item without inventing a
running process. Saved entry IDs and adapter-proved boundary correspondence
reconcile live/append/history, preserve disclosure identity and keep different
known entry IDs distinct even with equal summary text. Unidentified custom
producer events cannot be globally deduplicated by prose.

Use the ordinary information geometry, status/typography and disclosure/Copy.
No summary means no empty disclosure. Preserve complete summary/error source;
terminal failure belongs to this item, not a second duplicate diagnostic.
Cancelled/retrying/interrupted work must not become completed. Compaction never
joins a chain or its operation count; its summary/error stays on the first-level
row. A saved compaction-summary message uses the same boundary and first-level
rendering. A queued
compact intent is not a running operation. The original RPC lease/owner,
request deadline and once-terminal outcome remain independent.

### Secondary action-chain disclosure

Keep all body prose and all user-sourced messages outside groups, including
unknown, mixed or work-shaped user payloads. Consecutive process, notice,
diagnostic, error, tool and Thinking rows form an action chain, including
singleton and leading/trailing chains during streaming. Model/thinking-level
receipts, hidden messages and other intentionally unrendered records do not
split a chain; neither do reordered completion indices, paired call/result
sources or source-less live previews. Context compaction, including a saved
compaction-summary message, is the only informational boundary.
Each chain starts collapsed and shows its latest action while active using the existing tool
typography and hover surface. Group headers show no outcome indicator or
success/failure/interruption prefix; individual children retain their states. Localize the disclosure and show a separate factual operation count, as in the current Quiet preview. Count canonical displayed operations, with a paired call/result counted once; notices, diagnostics, hooks and compaction contribute zero. Do not count raw envelopes, output lines or example test results. Update the latest action on payload and activity-only events. Keep
headers left-aligned with the information text column. Constrain the inner
button row and both labels; elide long commands/paths without altering their
full accessible labels or underlying payloads while active. After settlement, omit
tool names, targets, arguments and output previews from the header and its accessible
labels; full details remain available in the expanded children. Show a localized
factual summary: the active operation while running, then activity types ranked by
descending frequency after settlement, alongside the separate factual count. Use natural
localized punctuation between activity types. Show up to three types; with three or more types, append the localized
“等操作” suffix. Count paired calls/results once for ranking. This summary
uses operation identities and typed activity states, not a generated narrative.
An active Thinking summary already names its action: do not append another
Thinking label or an empty separator. Localize the group's activity summary
(e.g. 正在思考). Child records use the neutral localized “Thinking”/“思考”
label. For exact Running Tool/Thinking state, use the shared loader icon instead
of redundant running text; reduced motion keeps the loader static, while the
localized state remains available to accessibility. Preserve real detail/preview
values and original child content
instead of deduplicating translated strings. An ACP thought chunk has no supplied
per-message running or completion state. Keep it unspecified while its prompt is
active; another thought, tool result or focus change is not completion evidence.
The exact matching prompt terminal supplies its final outcome and retires all
of that prompt's producer previews, including suspended/interleaved messages.
The expanded chain uses one opaque inset surface and one hairline between child
rows, rather than a stack of filled payload cards. Individual tool states remain
visible in the leading slot even on hover. Preserve original payload disclosure,
selection and Copy. Per-tool elapsed times are not available in the current
information model: show no invented duration or filename to imitate sample data;
the existing work-duration owner remains separate.

The shared `crates/ui/ui-message/src/groups.rs` projects canonical `Presentation.rows`
into the visible list. Group identity comes from the first child, independently
of its latest summary. The approved larger reading region is capped at
`min(616px, 70% of the native window viewport height)`; short chains use their
content height. Children do not become outer transcript items. Each tool's
expanded details retain their own scroll handle and are capped at
`min(504px, 60% of window viewport height)`. Main and child hosts track limit
changes, reinstall retained renderer inputs and invalidate inner/outer measurements
on height-only resize. These current fixed ceiling values do not establish full
application zoom acceptance. Wheel input scrolls the innermost eligible
region and hands off to its parent at an edge. Hide scrollbar chrome while
preserving scrolling and independent offsets across collapse/reopen and appended actions.
Original rows own their payload disclosures, shared documents, exact source bytes,
Copy and file actions. Closing the outer chain does not clear
child disclosure. A recognized Node.js unhandled-error report split over consecutive
diagnostic records is one native disclosure with the exception in its header and
one literal, copyable stack trace. Keep the first record's disclosure identity, map
all contributing source records to this child, and leave counts and history
unchanged. User expansion preserves the outer reading position, including
when the header was at the live edge; Jump latest addresses the outer stream.

Scroller indexes and geometry revisions address visible rows. Canonical source
lookup and tool pairing remain separate. Source navigation opens its group and
positions the group's retained list at the original child. Restore outer anchors
to their group and inner anchors to surviving children. Token/state updates
refresh only the affected inner children and group headers without traversing
or reformatting committed history.

### Expanded information bodies

Settled operations show Output before a secondary complete Input disclosure;
active operations keep input scope available. Adapter-proved additional tool
metadata is inspectable under a closed Source data / JSON value disclosure,
not interpreted as diff/diagnostic semantics by UI. Source-only metadata records
retain their existing hidden-row policy. Additional inspection is not an extra
operation and does not claim output-source mapping. Original section identities
and paired call/result keys remain unchanged.

Input/Source entries are leading, content-width secondary controls on the shared
payload inset, not full-width centered commits. Use the small label tier, bounded
width, explicit hover/active/focus-visible treatment and native disclosure semantics.
Payload format, Original/Formatted, Wrap and Copy form one toolbar; technical leaves
do not add a second command row. The toolbar may wrap in narrow or enlarged-text
contexts. Do not create an empty heading/bottom rule for each later ordinary text
block: its Copy target stays in that payload's reserved trailing slot. A zero-length
block still has a reachable Copy target. Preserve the real group-child hairlines.
Reading commands use native focusable Buttons: pointer activation followed by
Space/Enter operates that command, not a previously focused tool header. Wrap has
persistent selected treatment and toggled accessibility state. Source Copy names
JSON values honestly; multi-block controls identify their section/part through
localized labels. All continue to copy independent exact sources.

Direct code/JSON/terminal reading supports horizontal access and a reversible
Wrap control. Complete JSON has a lexeme-preserving readable view and an Original
switch; duplicate keys, member order, numbers and escape spelling are not rewritten.
Source Copy controls and full keyboard selection preserve the complete original
payload. A partial selection of a formatted view copies its visible selected
fragment; exact transformed-to-source range projection is not implemented yet.
Parsed JSON inspection represents values, not original JSONL envelope bytes.
Unknown/partial formatting stays literal. Direct code/JSON and Markdown code use
the same readonly syntax leaf and accepted resource registry; no fabricated fences
or second grammar registry. Pending/unknown/failed highlighting remains readable.
Local reading/disclosure changes notify the original information owner to remeasure
both retained child and outer group; they do not mutate canonical source/operations.
Reading preferences live in the prepared payload's UI-only document slot, with
mounted-key adoption across revisions; outer group unmount/remount does not clear
them. Each mounted technical leaf owns its horizontal scroll handle independently.

An expanded long Output lives in its tool's bounded detail viewport inside the
action-chain viewport. Preserve every source byte, blank line, tab, selection and
Copy result. Prepare shared text and Markdown eligibility when the payload
changes. Stable redraws reuse document state and actual selectable text
instances; retaining only the outer row or parser does not establish body-layout
reuse.

Cache identity includes the source revision and effective typography/rem scale. Width changes must reflow using current measured geometry. Every mounted frame still registers selection and updates its origin. Keep subsection extent probes outside cached content so anchors observe fresh layout. Offscreen retirement, remounts and source/style changes must preserve these contracts.

The private plain-text payload retains complete public `StyledText` geometry and a complete `SelectableText` fallback. A public measured-layout callback shapes the full source on constraint invalidation, retaining separate intrinsic and definite-width answers. It cannot recursively call `compute_layout` while the outer layout engine is taken. After outer measurement, prepaint computes the full StyledText layout, verifies complete extents and registers the full-source selection run. Source byte starts come from `source.split('\n')`, including delimiters and blank lines; Copy never comes from rejoined shaped text.

Read `window.content_mask().bounds` in the payload's current prepaint and paint. Intersect it with complete bounds and index visual glyph rows in body coordinates. Retain public shaped glyph positions, font IDs, fallback/emoji flags and conservative font overhang. `WrappedLine::paint` walks an entire physical paragraph, so skipping physical lines alone does not bound a huge wrapped paragraph. Indexed glyph painting is limited to verified undecorated left-aligned geometry. Active selection, decorations, RTL/nonmonotone geometry or measurement mismatch uses the complete fallback. A fallback must preserve the outer extent already returned and remain visible in work measurements.

Simultaneous mounts require independent mutable elements and valid selection ownership at their separate positions. Returning a leased element must not replace a newer source/style instance with stale state. A duplicate-mount test must exercise selection and source changes, not only absence of a panic. Retained state must release without keeping the panel or session resource alive.

Desktop plain-body selection must run through the production focus/action graph. Each independent slot needs its own persistent focus identity and public `TextSelectionHandle::focus_with` callback. Attach a public command scope around the same leased payload, with no padding, extra clipping, inner scrolling or extent change. Scope desktop SelectAll to the focused participant; clear prior window selection, mark that handle's local complete selection and refresh. Preserve its full fallback source and the panel's exact Copy path. Do not call touch-only `TextSelection::select_all` as a desktop implementation. Markdown's outer full-document capture and composer/editor actions must keep their current behavior. Focus callbacks must not retain the slot, panel or resource in a cycle.

After a body drag, focus belongs to the retained participant inside the panel. Panel ownership checks use public `FocusHandle::contains_focused(window, cx)` and assert that the composer is no longer focused. Preserve exact selection/Copy and disclosure assertions; forcing exact panel focus would remove the participant's desktop command context.

Base 0.7.0's `update_runs` caches an empty projection when the geometry snapshot is absent, even if the participant has local full selection. Install a public source-copy projection for that case. Hold its slot owner weakly, return current original bytes for local full selection, and preserve partial source-range Copy through complete current public geometry. Invalidate copy geometry on source/style/rem/scale changes and renew bounds/origin after prepaint. A frame-local command scope may wrap the concrete lease; do not retain an AnyElement across frames. Use public StyledText highlights and `TextLayout::paint_background` for the full-selection background while keeping stock fallback glyphs/registration. Selected and unsupported paths may retain full work; measure and report it separately from warm unselected viewport gains.

Measure full-body preparation, construction and layout work through actual disclosure and wheel input after warm-up. Compare a forced reconstruction control and verify reflow and current-source Copy. Constructor counts do not measure text shaping, remaining Markdown block/line traversal, native latency or frame rate. Preserve full extents and source-byte selection mapping if measurements justify further viewport-aware work. Keep registry Base unchanged; do not truncate or flatten Markdown. The tool detail viewport owns scrolling; the selectable document itself retains complete extents.

Pinned Base 0.7.0 keeps general parsed blocks and its built-in block renderer private. Leaf paint reduction does not bound fit-content Markdown construction or custom-render callbacks. Record those costs separately and keep complete Markdown performance acceptance open while they scale with the full body. The public APIs do not support replaying a painted `AnyElement`, manufacturing private `TextLayout` state, or returning stale cached rich-body height while awaiting reflow.

### Live language changes

`octarium-ui-app::AppView::new` requires a host-supplied callable system-locale
resolver. Desktop supplies fresh OS discovery through its local composition;
App has no direct concrete Backend dependency. `preference_locale` applies the
explicit persisted preference first, calling the injected resolver only for
System or an unsupported override. Keep the resolver callable rather than
capturing a startup locale: clearing an override must discover System afresh.
Tests inject deterministic sources and verify changes between resolutions.

A popup callback receives the active `&mut Window`. Use `weak.update(cx, ...)` and pass that window into `select_locale`; a nested `weak.update_in` may fail to find a window that is already on the event stack. Asynchronous continuations that run after the event may still use `update_in`.

The common propagation hook sets the toolkit locale to `en` or `zh-CN`, updates retained panels/file copy and placeholders, then refreshes the window. Startup uses the same hook. The current single product window permits this toolkit process locale; tests that mutate it restore the prior value with a drop guard.

Preserve resource/entity identity, drafts, dirty buffers, cursor/selection, disclosure, paused anchors, model/thinking selection and composer mode. Registered dialog builders resolve application copy from the current locale when rendered. Store application errors as typed `UiText` where they remain visible across a switch; external reasons remain literal values. Persist the preference through the normal coordinator and prove successful reload and ordinary startup restoration.

Base clears transcript selection in root MouseDown capture before application controls run. Register the locale-specific public `RootPlugin` before constructing production and test Roots; registration affects future Roots only. Its decorator registers protected capture before painting Base, and locale probes collect current clipped bounds/hitboxes during the same paint. Only protected left presses are consumed. A valid release over the same current target invokes its existing callback once; menu entity identity, keyboard input, deactivation and cancellation reject stale presses. Outside input retains normal selection clearing/dismissal. Keep per-window state and weak callback/subscription ownership.

Consuming capture prevents normal pointer click synthesis, so release activation and the normal keyboard/accessibility callback must share the same choice command. The controlled public Popover retains PopupMenu focus and keyboard handling. For custom `PopupMenuItem::element` rows, use a stable row-scoped public `Text::new(id, label)` child. String children have no Label node, and ElementItem has no explicit accessible name; AccessKit cannot derive a native MenuItem name without the named Label. Rust rendered tests verify the production menu/control path and the public Label construction. Effective OS names and AXPress remain separately scoped historical evidence.

The following desktop-helper rules describe historical receipts and any separately authorized OS verification. They are not prerequisites for current Rust acceptance.

Native pointer fixtures set intended CGEventFlags explicitly on move, click, drag and scroll events. Events created with a null source can inherit modifiers; this setup observed `0xa00100`. Ordinary pointer actions use zero flags and clicks use an explicit count of one. Preserve current executable ownership, positive boolean lock checks, active application and current matching AX/Quartz bounds before input. A successful named AXPress does not establish physical click behavior.

An empty successful AXWindows result does not prove a missing application window. An alternative must resolve public AXFocusedWindow and AXMainWindow from the same application, require both AXWindow roles and the same positive window ID, and match current visible owned Quartz geometry through three stable samples. Reject disagreeing aliases, foreign/offscreen windows, mapping failures, mismatched bounds and ambiguous listed windows. Hold and release each returned Core Foundation reference through retries, errors and caller completion. An absent lock key is recorded as absent, not as a positive lock.

### Metadata omission

Information sections expose actual Input, Output and Detail content. Omit secondary metadata headings, envelopes and metadata-only visual gaps, including the Structured details fallback label. Keep authored JSON, complete Skill content and primary unknown/custom payloads. An unproven primary envelope appears once; independent metadata details must not become another visible payload.

This is a presentation rule. Preserve `NormalizedMessage.raw`, `.details`, content blocks, resource history and source mappings. Omitted original messages do not create display rows and therefore do not split information groups; only context compaction is a grouping boundary. Residual envelope metadata attaches to the owning visible error/tool row and never revives an intentionally invisible empty-message fallback. Typed session-name metadata continues to use its guarded domain path without becoming a stream row.

### Capturing stream/abort lifecycle diagnostics

The unconditional application-stderr `octarium.runtime` JSON emitter has been
retired at the user's request. Its private queue, formatting helpers and Pi/
Backend emit sites are removed, including unchanged-state `message_end` /
`resource_applied` records. Earlier stderr-redirection and `jq` capture recipes
for that envelope are historical and no longer produce lifecycle captures.
Already-running executables retain their compiled behavior until restarted with
a rebuilt executable. This does not silence other libraries' direct stderr.

The independent [logging library](../../../crates/logging/README.md), Desktop
initialization and the replacement [instrumentation catalog](../../../.archive/unified-client-logging/instrumentation.md)
have since been integrated. The [archived task](../../../.archive/unified-client-logging/archive-note.md)
records logging-only acceptance and the separate native/whole-product limits.
Capture configuration and local storage instructions live in the logging owner's
README; old-envelope selectors are not compatible with JSONL v1. Retiring the old
channel or passing logging tests does not establish installed-app/native acceptance.

Child process `RuntimeEventKind::Stderr` and malformed-record diagnostics still
route to the owning conversation. They are a product information channel, not
application logging, and their existing content/visibility semantics are unchanged.
Never forward their raw text into the new safe log sinks.

The evidence rules remain: command admission is not delivery; stdin write success
is not provider HTTP timing; synthetic application is not stdout receipt;
`agent_end` and message errors do not settle a runtime, while `agent_settled` does.
Unknown signal state is unknown, never false. Missing logging is never proof that
a business event did not occur. Future instrumentation must preserve nonblocking
runtime admission, forwarding, settlement, cancellation, stop/reap and shutdown.

## 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| Empty session created or opened | Localized unnamed title; no runtime start or automatic naming RPC |
| First accepted user text | Cache fallback once; preserve source bytes |
| Image-only user message | Continue searching for the first nonempty extracted text |
| Explicit control-only name | Preserve explicit precedence, including an empty displayed string |
| Missing/null/empty name event | Clear the explicit name and restore fallback |
| Foreign/stale/closed metadata | Ignore it without transcript or provenance changes |
| Wheel burst | One epoch per packet; coalesced observer notification |
| Same-row thumb/track movement during restore | Advance epoch immediately; retain the user's new offset |
| Programmatic restoration | Preserve the user epoch |
| Dirty-file Cancel or failed Save | Retain buffer and tab |
| Active-session Cancel | Retain session and runtime; schedule no stop |
| Wrong-generation stop acknowledgement | Keep closing state until the valid lifecycle result |
| Placeholder close followed by a late callback | Keep the placeholder absent from live and saved layout |
| Stable expanded body while wheel offset changes | Reuse preparation and selectable layout state; update selection origin and extent probes |
| Stable undecorated plain body with many lines or one huge paragraph | Paint indexed current-mask rows/glyphs; retain full measured height and source geometry |
| Active selection or unsupported typography/geometry | Use complete behavior-preserving fallback and record full work |
| Width/rem/typography/source change | Correct reflow or invalidation and Copy of the current full source |
| Duplicate mount or older lease return | Correct selection at both positions; no stale cached element |
| Actual Language menu in either direction | Refresh mounted and retained copy without losing user state |
| Protected language press cancelled or menu recreated | Do not activate on later release; preserve ordinary outside behavior |
| Custom language MenuItem | Public named Label child and existing Click/keyboard action; OS bridge evidence has separate scope |
| Native menu fixture with inherited modifiers | Set intended pointer flags explicitly before posting |
| Empty AXWindows with matching focused/main aliases | Require owned visible ID, roles, complete geometry and three stable samples |
| Disagreeing AX aliases or changed native ownership/geometry | Stop preparation before further input; retain failed evidence |
| Registered dialog during language change | Reformat title/actions from the current locale |
| Metadata-only record | No heading or visual gap and no group boundary; preserve raw data |
| Unproven primary envelope with distinct details | Preserve primary payload once and omit secondary metadata |

## 5. Good, base and bad cases

Good: an unnamed dormant session accepts `Build a parser`, displays that fallback, then receives an explicit Pi name. Clearing that name restores `Build a parser`; neither metadata event adds content or unread activity.

Base: an empty session has localized unnamed copy and can close without starting Pi. A single remaining dock leaf still shows its close control.

Bad: a name containing only `\u0000` is treated as absent because its displayed string is empty. Presence must be decided from the trimmed explicit source before display normalization.

Bad: a thumb moves within the same row while a restore is queued, but only the row index is compared. The navigation epoch must invalidate that restore immediately.

Good: a complete expanded Skill reuses its prepared payload during scrolling, reflows after resize and retains current-source Copy and selection. Locale switching refreshes labels while keeping the paused stream and dirty editor in place.

Bad: cached parser state is treated as proof that every text leaf reuses layout, or two leased elements share mutable selection geometry without a duplicate-mount regression.

## 6. Required tests and evidence

- Rust history, discovery, saved-reopen and live-metadata tests consume the shared `crates/pi/tests/fixtures/pi-session-titles.json` corpus. Retain the pinned historical SDK `SessionManager.list`/`listAll` oracle result from `crates/pi/tests/support/pi-session-titles-oracle.mjs`, including expected names/fallbacks and unchanged JSONL bytes. The current acceptance driver is Cargo/Rust.
- Assert dormant creation, first accepted content, rejected drafts, explicit/clear precedence, inactive updates and cached shared storage for large titles. Metadata regressions compare rows, warnings, activity, unread state and source/stream revisions before and after the event.
- Mount real light/dark narrow/wide panels. Measure identical Log bounds before, during and after overlay visibility; use the actual button to resume the tail. Cover fade, literal Thinking, subsection anchors and offscreen grouping.
- Dispatch actual wheel events and mouse thumb/track input. Assert same-row nonzero movement invalidates queued restore, pending grouping applies after leaving the affected span, wheel epochs are not doubled, row work remains bounded and bursts coalesce.
- Click actual dock controls and confirmation actions. Cover dirty-file Cancel/Save/Discard, failed/in-flight saves, active-session Cancel and exact stop acknowledgement, idle/dormant release, inactive-tab selection, sole-tab controls and placeholder persistence. Prove weak panel/resource handles release.
- Run format, all-target check, focused and architecture suites, strict all-target/all-feature Clippy, full all-target tests and the ordinary application build against stable input hashes. Keep the documented registry Base Markdown failures visible; do not restore a local fork or weaken their tests.
- Use the installed Rust GPUI test platform's virtual windows and in-memory clipboard. Mount production components in stock Root and send simulated pointer/wheel/keyboard input. Do not launch or activate actual desktop windows or use Python drivers. Work counts support reduced computation; they do not establish native frame rate or latency.
- Exercise a real complete expanded Skill and larger plain/JSON/code/terminal bodies. Assert preparation reuse, source/style/rem invalidation, measured width reflow, duplicate selection, current Copy, offscreen/remount registration and weak release.
- Mount the actual production SessionPanel in stock Root and use ordinary production initialization. Click visible plain-body glyphs and dispatch desktop SelectAll/Copy keys; compare every offscreen byte, whitespace and Unicode character. Prove composer/editor control behavior. A regression Host that injects its own keybindings or Copy/SelectAll captures verifies only that artificial surface; it cannot establish production command integration. Preserve the failed-before-repair result when fixing this gap.
- Compare long multi-line and single-paragraph bodies at a fixed viewport. Separate cold shaping, intrinsic/definite measurement reuse, binary search, actual row/glyph paint visits, full-layout selection fallback and remaining Base callback/construction work. Compare complete stock extents, positions, Unicode/whitespace and current-source Copy.
- Traverse the actual Language popup both ways with a populated paused stream and dirty file. Verify retained IDs/state, registered-dialog refresh, successful isolated persistence and fresh startup. Restore toolkit globals after each test.
- Select the transcript once, then traverse the production globe/menu with simulated input without reselection. Cover keyboard choice/Escape, different-target release, menu padding/insets, deactivation, outside clearing/focus, independent virtual windows and weak release. Verify public named labels; preserve historical OS name/action evidence separately.
- Compare complete test-platform Copy before and after locale choices using source with leading/trailing blanks, tabs, CRLF and Unicode. Assert exact source bytes, popup dismissal, descendant focus and successful isolated preference reload. Use a distinct test clipboard sentinel to detect a Copy that did not execute, without clearing or manufacturing selection. Keep the system clipboard untouched.
- Verify absence of metadata sections across roles, primary fallback exactly once, raw/source equality and that hidden records do not split action chains.

## 7. Wrong and correct patterns

```rust
// Wrong: display emptiness silently discards an explicit name.
name.filter(|value| !display_title(value).is_empty());

// Correct: decide presence from Pi's trim semantics, then cache display data.
let name = explicit_name(raw_name);
let name_display = name.as_deref().map(display_title).map(Arc::<str>::from);
```

```rust
// Wrong: raw scrollbar writes bypass navigation invalidation.
ScrollbarHandle::set_offset(&raw_list, offset);

// Correct: the private user-input adapter invalidates pending restores first.
navigation.set(navigation.get() + 1);
observer_pending.set(true);
ScrollbarHandle::set_offset(&raw_list, offset);
```

Do not place Jump latest in a height-bearing navigation row. Do not enable stock `closable(true)` for resource tabs or stop a runtime from a panel's removal callback.

```rust
// Wrong after a retained-body drag: demands focus on the ancestor itself.
assert!(panel.read(cx).focus_handle.is_focused(window));

// Correct: the participant owns focus within the panel's action graph.
assert!(panel.read(cx).focus_handle.contains_focused(window, cx));
assert!(!panel.read(cx).composer_focus_handle(cx).is_focused(window));
```

```rust
// Wrong inside the popup's window-bearing callback: nested window lookup.
weak.update_in(cx, |view, window, cx| view.select_locale(choice, window, cx));

// Correct: use the window supplied by that callback.
weak.update(cx, |view, cx| view.select_locale(choice, window, cx));
```
