# Design: Unified Session Stream information bodies

Status: R4 and R21–R26 passed their historical acceptance. R27–R29 are implemented and independently reviewed. Current R30–R36 verification continues through Rust production tests without actual desktop windows or Python. Complete rich Markdown traversal and earlier parent gaps remain open. Earlier design/history remains in `research/baseline-stream-design.md` and `research/baseline-stream-implementation.md`.

## Current acceptance boundary

Use `#[gpui_kit::test]`, `TestAppContext` and `VisualTestContext` with the installed test platform. Mount production SessionPanel or AppView inside stock Root using ordinary initialization. Render frames, send simulated pointer/wheel/keyboard input, dispatch ordinary typed actions and assert full source bytes, current geometry, focus, retained identities and isolated persistence. The test platform owns the virtual window and clipboard. Keep domain/protocol/lifecycle tests under Rust's built-in `#[test]` where rendering is unnecessary.

The user's Rust-only testing request supersedes earlier actual-window/Python acceptance directions in this design and research. OS accessibility/event bridging and native FPS remain outside the virtual-window evidence scope. Keep historical native receipts, exact protected failures and the pinned dependency boundary. No Cargo or dependency change is needed to adopt the existing harness. A gesture that stalls before its assertions supplies no completed test verdict.

## Current dependency-source amendment

The user's explicit removal request supersedes the recovered local Base patch. Remove only the `gpui-base` Cargo override and `vendor/gpui-base`, then let Cargo restore the registry source and checksum for the same resolved version. Preserve other lock entries, application code and tests. Verify the resolved package's source and manifest path; retain any upstream reference-link or literal-HTML failures without adding another fork or changing the registry cache.

## Current Pi naming amendment

R31 follows the user's Pi-alignment correction in `research/pi-aligned-session-names.md`. Replace the preliminary numbered-name implementation with Pi's first-user-message display fallback and explicit-name precedence. Decode the existing standard `session_info_changed` event as metadata, including clearing a name, with no transcript row or content-provenance invalidation. This narrowly extends the historical decoder/domain boundary below; it introduces no Pi wire fields, JSONL writes, eager runtime start or automatic naming RPC.

## Boundary and data flow

Keep Pi decoding, `ConversationState`, history reconciliation, runtime lifecycle and persistence unchanged. The session UI projects their typed data into display rows; presentation keys and source references never replace domain/session identities.

```text
retained SessionResource / unchanged ConversationState
  -> transient revision and stream-provenance metadata
  -> cached presentation projection / source-to-display mapping
  -> one virtual row per prose block or information body
  -> common information layout
  -> typed summary and detail content renderers
```

User bubbles, assistant prose and the non-interactive Thinking placeholder remain separate row kinds. Keep the shared centered 880 px reading column, user bubble sizing, hidden activity shelf, composer, header, extensions and command handlers.

Private modules under `src/ui/sessions/panel/`:

| Module | Responsibility |
| --- | --- |
| `presentation.rs` | Display models, source identities, operation matching, mapping and reconciliation |
| `information.rs` | Header/disclosure geometry, section placement, interaction and accessibility |
| `information/sections.rs` | Shared selectable payload rendering, section-only surfaces and stamped geometry probes |
| `content.rs` | Typed detail rendering and bounded previews; no outer row padding |
| `tool_summary.rs` | Explicit tool-family adapters, conservative unknown-tool summaries |
| `rows.rs` | User/prose/placeholder adapters and existing small status helpers |
| `transcript.rs` | Retained scroller integration, navigation and viewport reconciliation |
| `scroller.rs` | Session-private compatibility wrapper over the existing GPUI ListState, with precise offset/viewport access |

The narrow non-UI addition is transient invalidation/provenance bookkeeping in `src/sessions/resource/{mod,state,routing}.rs`. It contains counters and source ranges only, never duplicated payloads. No controller or domain refactor is required.

## Evidence and defects to address

- `src/ui/sessions/panel/rows.rs:137` chooses full `content` for the expanded header, and `:245` renders it again in details. Header summary and detail content must be independent values.
- `src/ui/sessions/panel/rows.rs:135` identifies content kinds through localized titles. Replace this with typed kinds and scoped observation IDs.
- `src/ui/sessions/panel/transcript.rs:172` synchronizes counts without middle-change or same-count remeasurement. Display-row reconciliation must detect identity, order and content changes independently of count.
- `src/ui/sessions/panel/transcript.rs:67` only marks a result with `paired_result`. It does not provide a combined operation or a complete source mapping.
- `src/domain/session/message.rs:135` has no stable message identity. History entry identity is not attached to visible message items. Numeric positions cannot safely own disclosure state after regrouping/history replacement.
- `src/domain/session/projection.rs:522` and `:534` change the streaming draft without editing the committed timeline. `:587` clears that draft and projects the final message. These typed event boundaries permit transient stream provenance without changing the reducer.
- Current expansion storage accepts opaque string keys in `src/sessions/resource/mod.rs:194`. Removing an obsolete key through `set_expanded(key, false)` already prunes it; a new bulk-prune API is unnecessary.
- Assistant text remains plain text at `src/ui/sessions/panel/rows.rs:474`. Parsed assistant markdown under R2 is an earlier delivery gap, outside this information-body migration. No markdown-completeness claim is made.

The installed scroller contract is recorded in `research/scroller-anchor-contract.md`. `MessageScrollerState` 0.6.4 keeps its ListState private and exposes no precise offset/viewport getter. The proposal therefore uses a session-private compatibility wrapper over the same public GPUI ListState. It does not patch the dependency, upgrade Cargo versions, or introduce a different virtual-list implementation.

## Display and source contracts

The following are internal presentation contracts; protocol types remain unchanged:

```text
SourceKey        UI-issued monotonically allocated identity in a retained panel
SourceRef        SourceKey + current timeline index / streaming epoch + block position
DisplayKey       one retained display identity, independent of its current list index
DisplayRow       User | Assistant | Information | Placeholder
InformationModel kind + semantic icon + header + ordered sections + source refs
DetailSection    semantic section key + localized optional label + typed content
Content          JsonValue | IncompleteJsonText | PlainText | TerminalText | MessageBlocks
```

Each timeline item is adapted in content-block order. Adjacent assistant Text blocks may share one prose row if their order and separators remain lossless. Thinking, each ToolCall and unknown/image fallback content become separate information rows, so one disclosure cannot hide neighboring prose. A ToolResult is one output-bearing information body containing its blocks in their original order. Unknown image data remains represented by the existing typed fallback; do not invent absent image bytes.

Every visible source location maps to at least one display section. A paired call/result maps two source locations to one operation row. A source item containing prose and several tools maps to several rows. Indexes are navigation locations, never disclosure identities. Hidden messages stay hidden under the existing domain/visibility rules.

Use concrete enums/structs. Tool adapters produce data, never GPUI layout elements. A trait-object registry and one module per tool would add no required behavior.

## Shared layout and surfaces

`information.rs` alone owns outer insets, leading region, text column, header height and detail placement. Content renderers must not add another outer icon, indentation or disclosure.

- Tool and actual Thinking headers use a 16 px disclosure slot and a 16 px semantic-icon slot, separated by `spacing::XS`, then `spacing::SM` before text. Directly visible information kinds have only the semantic-icon slot and `spacing::SM`, removing the former 20 px arrow-slot indentation. The common renderer owns both layouts.
- Interactive-header order is disclosure, semantic icon, meaningful operation/Thinking label, optional target, then muted summary/state. No trailing duplicate expansion arrow. Thinking has a localized heading without a repeated thought preview or structured-data fallback. Other non-tool rows have no disclosure button: plain text is shown directly beside the icon, while meaningful marker/raw titles precede their displayed content.
- Header text uses existing compact typography. With a `BODY_SMALL` 18 px baseline and `spacing::XS` vertical padding, the single-line header is 26 px high. Target and summary shrink with ellipsis rather than wrapping or enlarging the header. Full target text remains in accessible context and details.
- Header content does not change between collapsed and expanded states unless the underlying event changes. Expansion changes only disclosure state and section visibility.
- Section labels and text use the common text column. For JSON/code surfaces, the layout owner may extend the background by `spacing::SM` and apply the same internal inset, keeping the payload's first text position aligned with that column. Measure both the background edge and payload edge explicitly; a renderer adds no competing padding.
- The outer information body and header have no persistent fill, outline or shadow. Expanded JSON, incomplete JSON, source-code and terminal sections use `surface_container_low`, `on_surface`, `shape::ROW` and existing spacing. Ordinary thinking/message/diagnostic text remains unfilled. Do not place a second border or a filled wrapper around sibling sections.
- Hover/focus use existing state tokens only on the interactive header. Severity remains visible through semantic color and accessible warning/error text; execution state is shown only when existing typed data supplies it.
- Input/Output are localized section labels shown only when expanded. They are useful payload labels, not repeated role-title lines.

Only the header/disclosure owns toggle handlers. Clicking/selecting/copying a detail body does not collapse it. Keyboard activation follows the installed kit's focus/action contracts; accessibility exposes kind, severity, expanded state and section relationships. Scoped test IDs derive from DisplayKey and semantic section kind, never translated strings.

## Composer settings retry follow-up

The user added R24 during execution. `settings.rs::render_settings_status` owns operation/failure priority and the existing `SettingsIntent::Retry` callback. Reuse the project's compact outlined notice action, an existing refresh icon and `MaterialTokens.error`; do not add another composer frame or modify the runtime/settings owners. Current concurrent settings behavior omits a Last Known fallback.

Render the status as one horizontal footer with `spacing::MD` side insets and `spacing::SM` bottom spacing, matching the toolbar. The status text can wrap within a shrinking text region; the retry control keeps its intrinsic width. Failure icon/text use the semantic error color and an alert role. Loading uses the neutral secondary foreground and a status role. A retained failure during pending work keeps Retry disabled; details remain available through the existing tooltip. Tests measure the compact action and inset in both themes and widths, then exercise the originating panel's Retry sink, draft preservation and busy-click prevention.

## Summary and detail content

R25 removes proven duplicate normalized/raw detail representations. R27 changes ModelChange and ThinkingLevelChange to one full readable plain-text value without visible raw JSON. Prefer non-empty normalized detail even when raw fields differ; otherwise derive ModelChange from explicit string `provider`/`modelId` and ThinkingLevelChange from string `thinkingLevel`. If no readable value exists, keep the meaningful heading alone. Background/subagent marker de-duplication and full raw presentation remain unchanged. Do not mutate raw source values or compare translated headings. Plain detail suppresses its repeated heading preview, and activity state stays localized and accessible.

R28 makes `InformationKind::Thinking` expandable alongside Tool/Terminal. Use an explicit disclosure-capability predicate separate from the tool classification, in both projection and layout dispatch. Actual Thinking has only a localized heading and its original full text section; no excerpt repeated above expanded text and no protocol metadata. New keys start collapsed; existing verified keys retain resource-owned disclosure through streaming/completion/remount. The non-interactive waiting placeholder and ThinkingLevelChange markers keep their separate behavior. All other information stays directly visible without an empty arrow slot. Shared `information/sections.rs` continues to own selection/Copy, probes and section surfaces.

R29 keeps empty/whitespace Thinking atoms in cached semantic order but omits their DisplayRows. Add a private cached atom visibility flag computed from original Thinking text; other atoms and the placeholder default to visible. Pair-segment scanning consumes all atoms, including invisible boundaries, and the final row loop skips invisible atoms. Include visibility in streaming topology so mixed-stream empty/nonempty transitions cannot use the same-topology fast path with a missing/stale row. Retain actual source/block positions and raw values. The existing empty-only Streaming placeholder remains the progress indicator; no domain/protocol/resource mutation is needed.

| Content | Summary | Full detail |
| --- | --- | --- |
| Tool input | Explicit tool adapter chooses target and short scalar values | Format the existing JSON Value once; preserve an incomplete argument buffer as text |
| Tool result | First readable output preview plus existing error state | Original typed blocks, then distinct structured details if present |
| Bash/terminal | Command when explicitly available, otherwise first output preview | Monospace output with original line breaks, tabs and significant spaces |
| Thinking | Localized heading, semantic icon and one disclosure; no thought preview | Complete original thinking text only when expanded, unfilled |
| Notice/diagnostic | No separate preview; severity icon | Full text directly visible, plus distinct details if any |
| Model/level marker | Meaningful action; no repeated value preview or disclosure | Complete readable normalized/explicit-field fallback value, no raw JSON |
| Other marker | Meaningful action and localized state; bounded context only when not repeated as plain body text | Complete normalized/raw data directly visible |
| Unknown/raw | Meaningful event label and bounded scalar context when supplied | Full formatted raw Value directly visible |

Summaries collapse display whitespace and keep at most 60 Unicode characters plus an ellipsis; width-based ellipsis also applies. Full target fields are stored separately. Empty/structured-only values use a localized bounded fallback. JSON summaries select typed scalar values and omit structural delimiters. Plain text and terminal summaries retain meaningful punctuation, quotes and brackets; never apply a global delimiter-strip operation.

File tools use explicit `path`/`filePath` fields, execution tools use command/language/intent, and delegation tools use their supplied task description. Unknown tools keep their exact tool name and bounded scalar values. Do not infer a filename by scanning output prose for slashes. Incomplete JSON is not reparsed on every paint or treated as complete structured data.

Summary generation is independent of `expanded`. Expansion cannot insert full JSON into the header. Each represented payload gets one owning detail section. For tool outputs, exact duplicate `details`/raw payloads are omitted while distinct metadata remains. R27 suppresses envelope/metadata presentation for typed User/Assistant/System messages, including mixed prose/Thinking/tool messages; preserve each normalized block in order and the raw resource value. Literal JSON authored inside a Text/Thinking block remains content. This suppression belongs in `Presentation::item`, after tool-result/Bash handling and before ordinary metadata projection, not in the decoder or renderer. Custom roles and independent unknown/raw blocks retain their existing conservative complete representation.

Retain the original Value/text for copying and source navigation even when a redundant visual representation is omitted. Decomposing a known envelope must preserve every distinct metadata field and its hierarchy. If an adapter cannot establish that coverage, use a single complete raw representation for that envelope; do not render it alongside another full copy of its payload.

No new terminal-output cap is allowed. Full values and text remain available for selection/copy. If an installed text primitive does not preserve whitespace, the implementation must use a whitespace-preserving GPUI text/line layout and verify it; ordinary paragraph wrapping is insufficient proof.

## Exact-ID operation pairing

Flatten visible content in source order, then split it into operation segments. Any prose, user/system message, Thinking, image/raw block, marker, notice, diagnostic or standalone Bash execution is a boundary. This rule applies inside mixed assistant messages as well as between timeline items.

An initial pair requires all of the following:

1. The exact call ID and result ID are non-empty after an emptiness check. Compare the original strings without trimming or case conversion.
2. There is exactly one visible call and one visible result with that ID in the current projection. Duplicate IDs anywhere in that projection make the association ambiguous.
3. The call precedes its result in the same operation segment. Tool name/adjacency are never evidence of identity.

Replace each eligible call with one operation row at its call position, containing Input then Output. Map the consumed result source to Output rather than losing it. Keep unmatched/ambiguous calls and results at their source positions; a missing match does not disable other unambiguous pairs in the segment. Each operation remains its own virtual row.

For `call A, call B, result B, result A`, display operation A then operation B, with their own Input/Output. Result arrival order remains recorded in source references and source navigation. This is the intentional operation-detail regrouping permitted by R6/R23; no non-operation content moves. If a notice separates call and result, both remain standalone. A result preceding its call remains standalone. Late duplicate identities dissolve the affected pair immediately and restore both records with independent keys; viewport deferral must never preserve a known-invalid association.

Build ID indexes once per committed projection revision and update them for the streaming tail; never back-scan the timeline during row paint. A result arriving while its call is still streaming can pair only when the combined visible ordering satisfies the same rules. Do not fabricate a running/completed status merely because one section is absent.

## Revision, identity and disclosure migration

Keep four separate concerns: committed-source revision, stream-content revision, active-stream lifetime, and completed handoff retention. A revision change is not an instruction to delete completion stamps. Read phase/visibility as lightweight inputs for placeholder selection; this cache does not store activities, drafts, extension surfaces or composer state.

| Accepted mutation | Source revision | Stream revision/lifetime | Completed handoffs |
| --- | --- | --- | --- |
| MessageStart | Unchanged | Increment; retire any unfinished prior epoch and allocate a new epoch | Preserve prior completed sources |
| MessageUpdate | Unchanged | Increment; allocate an implicit epoch if none is active for this generation | Preserve |
| MessageEnd | Increment only if visible source rows append | Increment; complete/retire the active epoch according to the outcome below | Add only a verified visible-message handoff; preserve earlier append-backed handoffs |
| ExtensionNotification, ExtensionError, Diagnostic, Unknown | Increment for appended source records | No block mutation; phase is read separately | Preserve existing source indexes/handoffs |
| AgentStart/AgentEnd/AgentSettled, TurnStart/TurnEnd, ToolStart/ToolUpdate/ToolEnd, BashUpdate, QueueUpdate, RetryStart/RetryEnd, CompactionStart/CompactionEnd, extension request/status/widget/title/editor text | Unchanged for the current reducer | No stream block mutation; phase/other surfaces update independently | Preserve |
| `conversation_mut()` or an unclassified future mutation | Conservatively increment | Conservatively increment and invalidate unverifiable active provenance | Clear handoffs whose source locations can no longer be proved |
| Runtime attach/detach/exit/close-state change | No committed-source change under current behavior | Keep retained partial content; close its provenance for future handoff when its generation ends | Preserve committed handoffs; disposal drops metadata with the resource |
| Draft-only edits, composer mode, disclosure toggles | Unchanged | Unchanged | Preserve |

Classify typed accepted events in `apply_pi_event` after rejection checks. Current `ToolEnd` changes activities, not transcript rows; current `AgentSettled` and TurnEnd do not replace source records. If reducer behavior changes, a new mutation must get an explicit classification or the conservative fallback. `conversation_mut()` covers existing history/recovery/controller writes; no new controller decoding or instrumentation is required. Known direct resource mutations such as `note_exit` must honor the table rather than silently bypass provenance handling.

`MessageEnd -> TurnEnd -> AgentSettled`, even in one drain, therefore retains the completion handoff. Starting another stream and appending notifications also preserve it. Accepted runtime generation is part of stream provenance; a partial draft retained after exit cannot acquire the next generation's completion identity. Hidden epochs allocate no display/disclosure keys.

### Completion outcomes and bounds

Record the source length before/after MessageEnd and inspect what the unchanged reducer actually appended. A range alone never authorizes key transfer:

| Outcome | Handoff and key behavior |
| --- | --- |
| One visible ordinary `TimelineItem::Message` with verified final role/block correspondence | Store a handoff from the completed epoch to that source record and its verified block indexes; transfer only matching keys |
| Marker-only conversion from detached/custom completion | Allocate marker keys independently; retire streaming keys, keep no stream-to-marker handoff and use source-disappearance anchoring |
| No visible record, including hidden/nonterminal detached completion | Retire the epoch/streaming keys immediately; store no empty-range completion entry |
| Unexpected/mixed/ambiguous appended shape | Preserve every projected record but allocate fresh display keys; do not infer a message identity from the range |

Handoffs contain epoch, accepted generation, source location and compact block correspondence metadata only. One verified visible committed message backs at most one handoff, so stored entries are bounded by visible committed messages. Empty/marker-only outcomes add none. Conservative source replacement clears unverifiable entries; panel reconciliation prunes retired disclosure keys. A batched sequence can complete several visible messages before the panel observes it without overwriting the earlier epoch's handoff.

The panel owns its source/display key allocator and cache. Unchanged source sequences preserve keys. New append slots get new keys. For history/live replacement, exact typed/raw correspondence may transfer keys only where one old and one new occurrence establish an unambiguous match; identical repeated candidates in a changed span receive new collapsed identities. Ignore live/history origin only for equivalent message payloads, not for marker/unknown semantics. Verify typed equality after any hash lookup, so hash collisions cannot transfer state.

Preserve the actual `BTreeMap` content index in streaming SourceRefs; enumeration order is not a substitute for it. Within one verified epoch, Text/Thinking keys survive updates at the same actual index and semantic kind. A ToolCall additionally requires the same exact non-empty unique ID; an ID replacement at the same index retires the old key. On completion, verify the visible final role and map only actual indexes present at the corresponding final Vec positions, with matching kinds and exact unique tool IDs. Sparse/reindexed, changed-kind, hidden, marker-only and ambiguous correspondences receive fresh keys. Arbitrary `conversation_mut()` access invalidates provenance, so use exact correspondence or collapse uncertain replacement details instead of reusing a numeric slot.

Store disclosure with namespaced DisplayKeys through the existing resource API. On the one-time migration, map a valid expanded legacy source row to its information children; a paired operation starts expanded if either of its source sections was expanded. No legacy state transfers to newly replaced content. Thereafter operations expand independently. If a pair splits, its current disclosure is copied to its still-identifiable input/output rows. Retired tracked keys are removed with `set_expanded(key, false)`.

Source navigation uses `SourceRef -> DisplayKey/section -> current list index`. Existing `session-row-{index}` tests/helpers must become source lookups or scoped compatibility observations. Do not create several indistinguishable observed IDs or keep numeric IDs as a second expansion store. Source range coverage and key uniqueness receive pure tests before enabling grouping.

## Viewport reconciliation

### Compatibility wrapper and public APIs

Introduce feature-private `TranscriptScrollerState` and a corresponding view in `scroller.rs`, owning the same GPUI `ListState` retained for the panel lifetime. Adapt only the currently used MessageScroller chrome/API: row style/gap, scroll mask/bar, jump-to-latest control and localized label, overdraw, notifications and tail following. Preserve their existing behavior with direct compatibility tests before switching the panel. Do not copy unused builders or fork the entire component package.

The installed GPUI types are reachable through `gpui_kit::*`. The wrapper adds app-visible access to `logical_scroll_top() -> ListOffset`, `scroll_to(ListOffset)`, `viewport_bounds()` and `bounds_for_item(index)`. The existing list also supplies splice, absolute `remeasure_items`, proportional `remeasure` and following controls. Use these actual public APIs; the stock MessageScrollerState cannot be given those methods by an extension trait because its list field is private.

Keep the wrapper entity/list/cache across selection, suspension, pane moves and resize. Compare old/new DisplayKeys to splice changed ranges, then remeasure same-key content/disclosure/width changes even when count is unchanged. A disclosure handler remeasures its owning display index directly; content revisions alone do not detect expansion changes. Preserve unaffected prefix/suffix ranges. Hidden panels record dirty revisions and reconcile before remount without painting or scanning history for each token.

### Capture, restore and following

R30 supersedes the R29 navigation-row workaround. Render Jump latest in an absolute overlay above the clipped Log viewport so visibility and opacity cannot change the list's available height. Use a compact inset at the viewport edge, away from the scrollbar and the center of the reading column where practical. Preserve the button identity, localized label, callback, disabled state and 200 ms opacity transition. The overlay must intercept only its button's hit region. Public ListState offsets and existing source/geometry reconciliation remain the navigation authority. The complete R30–R33 amendment is specified in `research/scroll-close-and-names.md`.

Before mutation, capture `ListOffset`, active following and the old row's SourceRefs/DisplayKey. An ordinary Top-aligned offset is a mapped row plus nonnegative pixels hidden above it. Sanitize nonfinite/negative values; the library does not generally normalize them. The past-the-end index is an end sentinel, not a source row.

If already following, reconcile and keep/resume Tail following. Otherwise restore the surviving row's mapped index and absolute offset through `scroll_to`; retain configured Tail mode in its paused state. Calling `set_follow_mode(Tail)` after restoration would overwrite a history anchor with the end, so do not do it. Item remeasurement clamps an offset after shrink; whole-list remeasurement deliberately preserves a fraction instead and is reserved for a scale change that calls for that behavior.

An unchanged suffix survives a targeted splice by an index transform with its offset intact. A splice removing the anchor, even with equal counts, resets it to the replacement start; source-key restoration must override that default. If its source disappears, choose the next surviving source from the old order, then the previous one, and use the neighbor's header at zero. An empty transcript has no surviving header. Never fabricate success or implicitly jump to latest for a paused reader.

### Section targets and deferred formation

Use non-interactive production row/section geometry probes to identify whether the visible anchor belongs to Input or Output before a mandatory split. Installed `canvas`/`Element::prepaint` can report actual bounds. Probes cover the real row/section wrappers, add no layout size or hit target, and store measurements in independent state. They must not borrow ListState during child rendering/prepaint, when the list already holds an internal mutable borrow.

Geometry is valid only for its mounted frame, display/source revision, width and disclosure state. Read it and the list after the frame through `Window::on_next_frame`, checking a positive viewport and unchanged navigation epoch. Use row/section probes from the same frame: `bounds_for_item` alone omits the stock list's top padding when compared to child prepaint positions. No test-only ElementId lookup or guessed text height is a production geometry API.

For valid new pairing while following is paused, defer any group that could absorb a visible standalone Output or insert Input before visible Output. With fresh geometry, unaffected offscreen groups may form. Without it, defer pair formation across the pane. Keep all source rows visible/available and update content meanwhile; pending grouping never withholds data. Apply pending creation after the affected span leaves view, explicit Jump latest, or a mounted frame confirms following has resumed. Revalidate against current sources, and react to scroller notifications as well as resource notifications so a jump actually applies pending groups.

Invalid pairs split immediately, including when detected for dormant panes before remount. With fresh section geometry, retain the section's source as the navigation target; when Output becomes standalone again, restore that result's header at zero. This is a documented source/header fallback and may move within the output; it is not exact subsection pixel retention. With stale/missing section geometry, restore the surviving row's known primary source header or an explicitly recorded navigation target, then use the source-neighbor rule if removed. Never select a target using an ID that has become duplicated.

Exact pixel restoration across a section moving between rows is deferred: it would require both old/new section starts, a second measured-layout transaction and protection against user scrolling/source changes between frames. This revision avoids valid visible merges and uses explicit header fallbacks for mandatory invalidation. Resize/reflow retains the logical source/row anchor where possible; it does not promise the same text line after wrapping.

Restore requests are verified after mounted layout, not immediately after assigning an offset. A queued callback is canceled/rebased if display revision, width, disclosure or user navigation changed. Dormant geometry is never current proof. Tests cover top-padding coordinates, user scroll during a pending restore, shrink/clamp, automatic following re-engagement and mandatory split fallback.

## Migration, risks and rollback

The workspace-confirmation and reaped-reader integration repairs are confined to tests. Await observable dialog dismissal after the actual confirmation click. For the reader regression, retain both real readers and all 300 Stopping assertions, but hold one completion slot behind a test release channel. Join the real reader, wait for release, then forward its original result or panic. Release before polling; dropping the sender on test panic also unblocks the proxy. This verifies rejection while a reader is unfinished without assuming that production readers remain unfinished after reap. Production transport and lifecycle code remain unchanged.

1. Snapshot live sources, task artifacts and both staged/unstaged diffs. Restore the task-owned baseline failures without weakening semantics or modifying unrelated files.
2. Introduce typed content/summary data and one information layout while keeping the existing source-row scroller mapping. Remove header duplication and per-wrapper padding first.
3. Add revision/provenance metadata and projection tests. Migrate source mapping, DisplayKey disclosure and scroller reconciliation together; enable one-operation Input/Output rows only after their invariants pass.
4. Verify collapsed/expanded production components in Rust virtual windows in both themes and at narrow/wide widths. Assert complete Copy, measured geometry and relevant render/style evidence; snapshot labels alone cannot establish glyph or background painting. Report the evidence boundary for visual treatment.

The original 37/5 panel result and six full-suite failures are historical baselines. R25 passed all 587 tests. Final R26 gates passed 609 all-target tests, panel 96 and the required format/check/strict Clippy/build commands. Its twelve native views passed personal inspection. R27/R28 will refresh those gates and rendered evidence after source changes; R26 evidence proves the prior revision only. Full-turn ownership, parsed assistant markdown and duration metadata remain separate earlier gaps.

Rollback uses the live snapshot and reverses only this revision's edits. The first migration stage has no display-count change and can remain independently reviewable. If wrapper compatibility or mapping/scroll tests fail, keep the common renderer with the stock scroller and one source row per virtual row until the adapter is corrected. Never reset to HEAD or patch domain ordering to make a presentation test pass.

## Expanded-body, locale and metadata follow-ups

R34 keeps one information DisplayRow, the retained outer ListState and source/section probes. A huge expanded Output can occupy one virtual row, so bounded row counts alone cannot establish bounded body work. `research/long-skill-scroll.md` identifies repeated complete-string copies, Markdown eligibility scans and fresh SelectableText layout construction during stable redraws. Prepare shared payload/semantic text and eligibility once per content revision. Retain public selectable leaf elements by payload identity and effective typography, updating their prepaint origin every frame. Retain Markdown parser state; payload changes, width/style changes and remounts must invalidate the appropriate layout without stale selection or geometry. Preserve complete source Copy and original whitespace. If measured/native cost still scales with the full stable body, extend the repair to viewport-aware block/line painting with full measured extents and source-byte selection mapping. Do not cap output, add an inner scroll owner or alter registry sources.

R35 reuses the existing `select_locale` and retained propagation path. The actual PopupMenu item already receives its window; use `WeakEntity::update` with that supplied window instead of recursively retrieving it through `update_in`. The source-confirmed failure closes the menu while discarding the command error. Synchronize installed component copy through its public locale setter at the common propagation hook, including startup. Resolve registered application dialog strings inside their current-locale builder. Preserve retained panels, drafts, selection, snapshots and runtime ownership. Actual-menu rendered tests must cross the event boundary and verify mounted translations plus durable persistence. See `research/live-locale-switch.md` for API and owner details.

R36 removes all `SectionKind::Metadata` presentations and the Structured details fallback heading, including metadata-only visual rows. Primary Input/Output/Detail and independent unknown/custom content remain. The current tool-output `metadata.owns_payload` fallback requires careful handling: an unproven primary payload must remain available without adding a second metadata section. Hidden metadata-only boundaries still prevent accidental exact-ID grouping across original message boundaries. Raw source values, resource/history semantics and source navigation are unchanged. This supersedes the earlier visible tool-metadata contract.

Current R30–R33 source/rendered evidence and binary fingerprint remain a baseline for these additions. Final delivery requires integrated review and applicable Rust production acceptance for R30–R36. Computational work counts must be reported separately from native responsiveness. Actual-window repetition is no longer required.

The desktop plain-body repair uses one persistent public FocusHandle per independent slot and a frame-local command scope around its concrete lease. Public weak source-copy callbacks return the current full source for local selection and project partial source ranges through current complete geometry. Source/style/rem/scale invalidation clears the copy layout; prepaint renews it. Public StyledText selection backgrounds precede stock fallback glyph drawing. Panel focus checks use containment while excluding the composer. Five real-panel tests pass, including reflow/scrolling and Markdown's outer document precedence; the original three bodies remain unchanged.

The post-command ordinary checkpoint completes 17 stable gates on 224 inputs, library 706/3/0, and freezes binary `f8d2afd8b2fddfd5783571714eb55609cfddcad404dc2b4c7a0f34a7930402f9`. A 73-path patch reconstructs exactly from verified original snapshots and has no omitted product changes. Complete rich Markdown still scales through the private Base block traversal. Desktop readiness no longer blocks Rust virtual-window acceptance. The task remains in progress; Goal mode is inactive and historical Goal contracts are not execution instructions.
