# octarium-ui-message

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

Owns the production transcript reader, source-to-display projection and prepared
payloads. The NSH client consumes this owner directly; there is no second native
matching algorithm and no GPUI compatibility feature or painter in this crate.
It has no session host, command dispatch or prompt authority.

## Module routes

| Concern | Source |
| --- | --- |
| Borrowed canonical, saved and child inputs | [input.rs](src/input.rs), also exported as `transcript_input` |
| Stable source/display identities, streaming handoff, tool pairing and incremental caches | [presentation.rs](src/presentation.rs) |
| Evidence-backed execution and tagged Thinking | [presentation/execution.rs](src/presentation/execution.rs), [presentation/thinking.rs](src/presentation/thinking.rs) |
| Source-preserving text/JSON/code/image preparation | [content.rs](src/content.rs), [content/json.rs](src/content/json.rs), [content/image.rs](src/content/image.rs) |
| Action-chain grouping and factual summaries | [groups.rs](src/groups.rs), [groups/summary.rs](src/groups/summary.rs) |
| Locale/state labels, bounded tool summaries and user skill text | [locale.rs](src/locale.rs), [tool_summary.rs](src/tool_summary.rs), [skill.rs](src/skill.rs) |
| The one native row DTO and its projection, shared by parent and child readings | [rows.rs](src/rows.rs) |
| Retained per-session parent projector (namespace per service/opening) | [transcripts.rs](src/transcripts.rs) |
| Exact-parent older-page joining and bounded rollover proof | [transcripts/history.rs](src/transcripts/history.rs) |
| Saved-history window admission, custody, viewport and reader continuity | [window.rs](src/window.rs) |
| The one NSH message-row renderer (`RowStyle::Session` / `RowStyle::Child`) | [view.rs](src/view.rs) |
| Retained transcript, follow, viewport and prepend anchoring over injected rows, history status and commands | [view/transcript.rs](src/view/transcript.rs) |
| Single-owner activity disclosure, source revalidation and factual running clock | [view/header.rs](src/view/header.rs) |
| Per-document Modern typography, headings, links and code/quote parts | [view/reading.rs](src/view/reading.rs) |

Parent sessions project through `transcripts::Transcripts` on the client worker;
child conversations project through `octarium_ui_subagents::reading::Reader`.
Both produce `rows::TranscriptRow` and render through the same renderer:
`view::Reading::new(current)` is constructed once outside each reading's keyed
row list; its `message_row(..., copy: ViewCopy)` accepts the application's reactive
i18n signal for both session and child views. It shares one linear reply ownership
projection per reading revision. Row-local presentation and equality-filtered reply
selectors keep unrelated tail updates from reconciling every Copy action region;
activation still revalidates the exact current source. The standalone
`view::message_row` convenience creates its own derived state and is not a shared
list cache. Recursive children use the same locale
and rendering tree. Sections carry `octarium_ui_text::native::ReadingKind`
directly, including code language hints. There is one row DTO,
one projection and one renderer. `TranscriptRow` is a cheap immutable
`Arc<RowRecord>` handle: reading fields through `Deref` is unchanged, while cloning
a row or the Vec passed to NSH `each` no longer recursively copies its section
and child containers. There is no production `DerefMut`; callers create rows
through projection rather than editing a published snapshot. `same_record` reports
shared allocation identity only, never source/native-view authority. The client reading column
only mounts the rows; it owns the scroll, follow/pause and composer layout.
[ui-text](../ui-text/README.md) supplies native rich text, selection and image
reading. Mounted NSH views own focus, disclosure, measurement and scrolling;
source correspondence does not move into those views.

`window::MessageWindow` is the one retained saved-history window state machine:
entries, display custody, observed proofs, reader continuity, viewport selection
and older-page merges. The client supplies fetched pages, entry-count allowances
and logging, and keeps request scheduling and cache policy; the crate decides
whether a candidate may replace the displayed reading. Admission failures are
typed and leave the displayed payload untouched. `window::MessageWindow` does no
I/O and owns no transport cursor. Display retention is entry-count-only; the
window neither serializes wire DTOs nor computes transport-byte telemetry. Wire
round-trip fixtures use a test-only dependency, not a production feature edge.

Parent `Transcripts::project_message_window` is called by the client's
message-window adapter. Its display identity is independent of native composer
runtime/opening epochs; the legacy `project_paged_window` entry point retains its
existing source semantics for other callers. Fetched records join by exact native
parent IDs, not append-order adjacency. Its proof retains only IDs/parents for one
current window and a bounded recent-boundary bridge. When newer cached pages roll out, verified
older messages can remain with an explicit gap before the canonical recent
suffix; no evicted payloads accumulate in the proof. Missing or exhausted native
ancestry is not silently treated as a complete conversation. This detached
display projection never replaces session authority. The client mounts it in
the main keyed virtual list, not a separate saved-history surface. When recent
boundary metadata is temporarily unprovable, only still-owned verified ancestors
are retained; current canonical/live input is always projected. Source and stream
revisions remain independent. `entry_ids` maps visible rows to exact native
records for the client's bounded viewport owner; `release_history` clears the
projector and allocates a fresh namespace for explicit far navigation. Neither
entry point grants prompt or session authority. `reading_namespace` returns the
projector's namespace for a window identity without projecting rows; the client
publishes it with `SessionRow.reading_namespace`, so an empty reading and its first
message share one identity.

Parent and child retained owners use `rows::project_reusing`: it runs the complete
reference `rows::project` and then shares equal old records by exact `RowId`,
bottom-up. Full value equality includes typed tool facts, timestamps, source keys,
locale strings, Markdown context and image allocation identity. This is not a
delta projector: rebuild/projection and payload comparison remain O(N + payload),
with O(N) transient reconciliation metadata and newly projected records. It avoids
retaining duplicate unchanged records and recursively cloning them at view-list
boundaries, but does not bound mounted rows, native views, text bytes or history.
`ActivityGroups::refresh` is not enabled by this change.

Section text requests are owner-local and retained while displayed source and
complete Markdown context remain equal. Labels, typed state and layout kind have
separate reactive branches; they do not throw away unchanged lazy preparation.
Source/context changes create new immutable requests. When a section only appends
to its cumulative Markdown source, the next request reuses native conversions of
closed top-level blocks that were proven unchanged; the full Markdown AST and
NSH document are still rebuilt each step, changed definitions and footnotes
invalidate retention, and no global cache is introduced. That reuse is only the
AST-to-`Block` conversion: NSH still receives owned `Block` clones. Sections
with context still prepare a whole fragment and do not use streaming retention.
Arc-backed source passes directly into NSH `SharedString`; Source Copy
joins/materializes exact raw text only after activation-time source
revalidation. No process-global text
cache or truncated source is introduced.

## Production projection contract

`Presentation::update_read(TranscriptRead, may_form)` is the existing production
algorithm. `TranscriptRead::from_snapshot` borrows the assembled observation;
callers do not append transport deltas or copy canonical state into another
message state machine. The retained projector contains `Rc` caches and is
created and used on its owning worker; only owned native row data crosses the
client mailbox.

- Source/display keys follow exact producer and source identities, sparse block
  slots, observation order and verified completion evidence. Equal text, labels
  or virtual-cell positions do not identify messages.
- Canonical display coverage begins with unique exact producer, role, tool ID and
  observation correspondence; text never chooses a producer. Given that one
  correspondence, only typed blocks equal at the same sparse slot are hidden.
  Unmatched or newer sparse blocks remain under their preview keys. A
  ToolResult/BashExecution preview stays whole unless its complete ordered payload
  is covered. Display suppression never releases execution custody.
- A producer-less preview receives a tagged local display key
  (`["observation", sequence, role, tool_call_id, tool_name]`) only when it has
  an observation sequence. That key is local to this presentation and is not a
  native/producer ID; it never comes from body text, array position or
  `source_entry_id`, and it makes no global uniqueness or custody claim.
  Switched non-empty visible drafts remain readable with their sparse block
  keys as closed, non-streaming `Interrupted` evidence, while hidden drafts
  never project. An unsequenced producer-less preview keeps the legacy fallback.
  An ordinary live end may replace an anonymous preview only with a matching
  local sequence/role/tool_call_id/tool_name `TimelineItem::Message`; this is
  not a complete P1 handoff or cross-producer custody, and a closed anonymous
  suspended preview is never matched by guess.
- Hidden records are excluded before display projection. Unknown envelopes stay
  opaque. User skill wrappers preserve invocation/user words, not generated body.
- Native reading rows exclude provider Raw records and Source metadata sections;
  the underlying presentation retains them for source fidelity. Tool details show
  explicitly labelled Input and Output, never substitute an opaque provider
  envelope for output. Filtering retains original section keys for Copy.
- Tool call/result pairing requires exact call ID and name. Ambiguous identities
  remain separate. Adapter-supplied `ToolPresentation` owns category, target,
  preview and command facts; this crate never guesses tool semantics from names.
- Typed activity starts, partial outputs, results, terminal metadata, hook state,
  compaction and timing retain their existing authority and cache invalidation.
  Result-owned output cannot be overwritten by progress, and missing outcome
  remains unspecified rather than inferred as success.
- Tagged Thinking and evidence-designated execution slices preserve the original
  message's Markdown definition context and source correspondence. Neither
  reading a fence nor selecting source executes anything.
- User prose remains plain text. Assistant prose may be rich Markdown; literal
  JSON remains literal. Ordinary code fences, including unfinished cumulative
  stream snapshots, remain in that Markdown document through canonical history:
  syntax alone never creates a CodePreview, Input disclosure or operation count.
  Only adapter-designated `execution_ranges` or exact neighboring invocation
  `execution_sources` promote corresponding slices to ExecutionCode. A unique
  matching real invocation absorbs that designated slice into its own Input
  sections instead of adding a second operation. Intervening authored prose,
  missing facts or ambiguous/reused call identities keep the slices separate;
  revoking designation restores prose. The code display omits fence markers but
  section Copy retains the exact original source. Typed tools, results and Bash
  activities retain their factual disclosures and state.
  Exact original payloads remain separate from readable JSON or other rendered
  representations.

`ActivityGroups` retains source grouping, original semantic action labels,
operation counts and logical `ReadingAnchor` identity. Adjacent process, notice
and error rows share one chain even across intentionally unrendered receipts or
reordered sources; context compaction is the only informational boundary and
stays a first-level item with its summary. Residual envelope metadata stays on
its visible error/tool row instead of reviving a blank empty-message fallback.
The NSH adapter consumes
its original headers/children directly: group expansion reveals children and does not expand their payloads. The native
projection presents a recognized contiguous Node.js unhandled-error report as
one diagnostic child, keyed by its first record and mapped to every original
source. Its one literal, copyable payload preserves line breaks and indentation;
ordinary diagnostics remain separate. This does not change canonical history or
operation counts. Group and child reading state are
independent and inherit only matching source identities within the same scope.
It does not emulate a native list or fabricate measured geometry; the former
nested viewport/anchor/remeasurement behavior still needs NSH equivalence checks.

## Payload and image ownership

`Content` retains exact source, classification, language, optional readable JSON,
Markdown eligibility and optional encoded image. Prepared image bytes are not
proof of raster displayability. Native decoding uses ui-text's original bounded
raster policy: supported sniffed formats, encoded/dimension/pixel admission,
static oriented thumbnails, decoder permits and resident leases. Corrupt,
unsupported or over-budget images keep a readable fallback. No raw remote image
URL or terminal operation is introduced by presentation.

User rows in the session column are right-aligned, content-sized bubbles capped
at 84% of the reading measure; child readings remain full-width. Assistant prose
has no decorative card. Body typography uses the Modern 15pt / 27.75pt reading
role. User bubbles use the exact message surface/border and compact symmetric
inset tokens; child readings retain their existing full-width policy. Both user
styles reserve a fixed-height metadata strip outside/below the bubble. Its single message-level
native Copy control reveals on the whole message area's hover or focus-within,
without reflow; authoritative user timestamps share that same hover/focus-within
visibility, retaining their metadata space while hidden. Tool header timestamps
and execution durations keep their independent technical metadata policy.
`TranscriptRead` borrows canonical `history_entries` from snapshots/previews and
the child reader. Presentation prefers the unique producer-reported
`message.timestamp` across a row's contributing sources. User rows fall back to
a unique exact `source_entry_id` joined to `EntryMeta.id`; tool-result rows show
only the producer instant. Absent/ambiguous/invalid metadata and unrelated live
previews carry no time. Typed `SentAt` crosses the shared DTO and formats as
user-local 24-hour `HH:mm` at the view boundary, omitting on timezone discovery
failure. The user strip places it before the Copy action; the tool header shows
it in its trailing metadata. No elapsed timer, current time, raw payload or
session update substitutes for a send instant. Assistant prose now has one compact Copy reply at the work footer, rather than
one per section. Typed WorkDuration/LiveWorkTimer presentation identifies that
footer; no localized-text parsing or transcript/domain matching change is used.
The readable aggregate preserves source section order with paragraph separators,
excluding user, Thinking and tool payloads; current RowId/SectionKey/raw text
revalidation rejects stale actions. Each user boundary fences the UI aggregate;
only the next footer before another user can own that segment. Without one, a
bottom fallback remains stable even
when later work gains a footer. Available canonical data has no work-start fence
or steering-to-work association, so even possible steering conservatively splits
Copy rather than mixing unrelated replies. Commentary/final within one segment
still share one action. This is not an exact backend TurnId.
Technical section source actions keep their independent original sources below
the payload, not in a width-consuming right column. Native documents and bounded
local code scrolls share the user bubble's outer reading edge. User transcript
images use fixed 64pt square native triggers in a horizontal-first wrapping
flow. Only adjacent real image Sections share rows: full-width selectable prose
interrupts a run, and each message owns its own flow. Original SectionKey order,
duplicate occurrences and per-section exact Source Copy remain unchanged.
Image request equality includes the immutable shared-byte allocation, MIME and
label; resize, removal and run merging retain unaffected native owners, while
replacement retires just that occurrence. Compact loading/errors stay within the
tile and expose full localized diagnostics in AX; the named full-resolution modal
shares Fit/100%, zoom, wheel and drag controls with draft previews, keeps
Close/Escape and returns focus to the exact trigger. The original bounded
ui-text decoder/resident leases remain the only native raster path. Transcript
File tiles are NOT supported: canonical ContentBlock has no File DTO. Composer
pending UTF-8 file tiles are separate; text framing such as `Attached UTF-8 files
(JSON):` stays literal/selectable/copyable and never becomes attachment provenance.

Activity/tool rows are quiet disclosures: collapsed items and group containers
stay transparent. Only expanded technical children inside an activity group join
the existing header and payload in one low-contrast Inset / SoftBorder surface
with the existing code radius; inner code/terminal frames are removed. The header
keeps Inset while content uses Pane, with alternating Chrome payload regions.
Each nonempty block has a compact 8pt horizontal / 4pt vertical inset and a single
SoftBorder separator, not another framed card. This makes body/Input/Output
regions distinct beyond hairlines alone in both themes. The last region follows
the existing bottom radius without clipping focus. Empty blocks and filtered
Source metadata add no phantom divider or action. Their
payloads (plain, ANSI and rich) use TOOL_COMMAND 12pt / 18.6pt, compact 8pt side
insets and 2–4pt gaps; Input/Output labels keep SECONDARY. Ordinary prose,
standalone tools and ordinary Markdown code keep their existing typography.
Group ancestry is private recursive view context, not `RowStyle::Child`.
Typed Notice (including Info/Warning/Error), Diagnostic, MessageError,
Hook/HookRetention and CompactionSummary use the same compact reading recipe
inside the collapsed process group, including singleton groups.
Notice/Diagnostic/MessageError add no child fold or operation count; Hook keeps
its existing independent disclosure. Context compaction is the one boundary:
both its live item and a saved compaction-summary message stay first-level rows
outside the chain, keep their own disclosure and summary, and may split the
work before and after them. Model/thinking-level receipts, hidden messages and
other intentionally unrendered records never split a chain. All body prose and
all user-sourced rows remain outside these groups. These do not classify by title or translated
text, nor turn ordinary system/custom prose, markers or images into execution
cards. Source Copy and diagnostic content remain complete.
Typed Tool/Terminal text, logs and raw text outputs use a literal native code
participant (no Markdown language/AST), preserving headings/list/fence/link/table
characters, original newlines and blank lines. There is no explicit rich-tool
Markdown provenance in the current DTO, so `Content.markdown` heuristics cannot
authorize rich tool output. Typed JSON/code retain syntax hints/highlighting;
terminal/ANSI retains its safe literal projection. Ordinary assistant prose still
uses Markdown and user prose remains Plain. Copy keeps original bytes and source
identity independently of display formatting or syntax.
Their single shared-recipe press root
owns the real expanded accessibility state, fixed icon column and trailing
factual status/count. A never-opened activity group defers constructing its
child row views until first expansion; its projected source remains available.
After first expansion, collapse hides rather than disposes the retained sections
and independently opened children, preserving visited reading owners. A queued disclosure revalidates both RowId
and the current disclosure capability before changing state.
Typed `ActivityVisual` preserves Tool, Thinking, Code and Group identities through
projection without inspecting localized labels. Resting disclosures use semantic
icons; hover/open uses the shared chevron. Thinking summaries use UI typography
rather than command monospace; group summaries keep a separate factual count and
an indented, transparent child chain. Open/hover titles gain reading contrast;
errors retain their factual status rather than implying success from an icon.
Tool disclosures use the product Lucide wrench (unrelated terminal UI is unchanged).
Typed activity state and elapsed duration cross the row DTO independently of labels.
Only actual Running tool descendants activate a group's leading Accent pulse;
the group has no trailing Running label or spinner, retaining its operation count
and localized active state in the disclosure AX name. Child and standalone Tool
and Thinking rows use the shared loader-circle icon for exact Running state,
without a redundant visible Running label. Their localized state remains in the
disclosure AX name. Queued and Waiting remain static with their diagnostics.
Native animation stops on settlement and live Reduce Motion changes; reduced
motion retains the static loader rather than inventing a different state. Terminal tool
metadata reads elapsed duration, then a semantic outcome icon. Tool and Thinking
share typed success/failure outcome icons; redundant Succeeded/Failed state
words are omitted visually but remain in the localized disclosure AX name.
Thinking duration is carried separately rather than embedded in that state
text, so removing the word never removes elapsed evidence. Actual error detail
sections, untyped/custom diagnostics, cancellation and interruption diagnostics
stay readable; Queued/Waiting behavior is unchanged. Thinking titles use the
neutral localized “Thinking”/“思考” label, independently of activity state.
Group summaries/counts remain neutral:
no terminal success/failure/cancellation/interruption text, outcome glyphs or
outcome tint, including their disclosure AX name. Typed aggregate state and
source error facts remain intact; active Running/Queued/Waiting status is retained,
and expanding a group reveals unchanged child diagnostics and outcomes.
Durations use tabular digits, a reserved minimum column and original
reported/completed timing evidence; no running clock or group total is fabricated
from child durations. Standalone tools keep their individual outcome policy.

Rich documents receive local NSH `TextViewStyles` and a bounded prepared-document
projection: h2 uses a short centered accent marker; ordinary block quotes retain
roman text in the token-styled inset. Their original inline nodes, anchors,
children, lists, alerts and footnotes are preserved. Nested documents explicitly
keep selectable text, reported safe links, recursive custom rendering and no
second code-copy action. ANSI Code and Terminal fallback sections own one shared
8pt frame; rich Code keeps its native frame without double wrapping. Activity
rows use the shared 31pt minimum and 15pt activity icon. The single disclosure
root's localized accessible name includes actual command/summary/status/count
and duration facts. Native cross-block selection, anchor/link interaction and
exact typography still need the live-window gate; inline-code padding cannot be
inferred from a text-span style alone.
Only `work_started_at: Some(Instant)` mounts the work-footer elapsed clock
and its spinner (separate from the typed tool Running indicators). The
owner-bound 100ms interval recomputes from that original monotonic instant and
retires with the run; late wakes catch up rather than accumulating ticks. The
primary-tinted badge uses tabular digits with a reserved duration width. Its
spinner stays under the active-work owner across content updates and respects
reduced motion. Wire snapshots reconstruct an Instant from elapsed milliseconds;
that sample is not an identity and must not remount the badge. The first adopted
sample remains the local monotonic origin until work ends or its source retires;
absent start evidence never fabricates a clock or running state.
The manual-clock mounted regression also runs NSH's native keyframe state machine
through repeated publications and insertion before the footer to check continuous
linear spin phase, not only unchanged node IDs. Physical display-link behavior
still requires live-window acceptance. Projection
copy lacking typed locale metadata remains an explicit integration limitation,
not English-string guessing inside the view.

The unobtrusive source-copy icon retains a localized accessibility label. Copy
actions capture the canonical
section key and unformatted text, and revalidate both before submission. User
messages have one Copy for all original section sources in order (paragraph
separators between sections), including image source text; the complete ordered
key/text snapshot is revalidated, so removal/reordering/replacement rejects a
stale action. Image Open/preview controls remain independent. This
never claims that the platform confirmed a clipboard write. Tests in
[view/tests.rs](src/view/tests.rs) cover stale raw text, key/namespace replacement,
removed sections, independently expanded group children, late disclosure presses,
three-state icons, true expanded (not selected) semantics, bilingual new labels
and the configured reading parts, not native clipboard delivery.
[Mounted NSH regressions](src/view/tests/mounted.rs) exercise the production
renderer with short/multiline session/child text, measured symmetric insets,
external metadata bounds, hover/focus stability, exact test-clipboard Copy,
stale-source rejection, timestamp placement and unchanged nonuser actions.
Fixed-zone formatter tests cover cross-midnight and DST without mutating host TZ.
[Grouped-item mounted controls](src/view/tests/compact_items.rs) cover 320/760pt,
light/dark, both reading styles, one header/payload surface, actual computed
plain/ANSI/rich typography, retained disclosure/payload/Copy owners across
collapse and resize, local code scrolling and full raw/stale-source Copy.
Additional typed-row mounts cover informational eligibility, small semantic
labels, block divider counts, empty/source-only payloads, canonical Notice
projection through ActivityGroups, and Tool/Thinking outcome icons, AX state,
duration and retained diagnostic details. These are production DTO/renderer
checks rather than source-string assertions. Canonical ToolResult controls also
compare actual header/Output/Input computed fills, continuous bounded regions,
full literal Markdown-like payloads, JSON/ANSI, ordinary assistant Markdown,
exact/stale Copy and retained nodes/local scrolling across collapse and resize.
These headless approximate-text checks are not native paint or OS clipboard proof.

Original Source Copy is distinct from native visible-text selection. Selection,
clipboard, cross-cell reading, keyboard/focus, native resource reclamation,
variable-height scroll anchors and prepend behavior need native acceptance;
a successful projection check is not evidence for those platform interactions.

## Scoped verification

Source controls remain registered in [presentation/tests.rs](src/presentation/tests.rs),
[row projection tests](src/rows/tests.rs),
[content/tests.rs](src/content/tests.rs), [coverage](src/content/tests/coverage.rs),
[tool summaries](src/tool_summary/tests.rs) and inline skill/JSON controls.
They cover identity/handoff, tool facts/outputs, hooks, Thinking, execution,
source durations, grouping and exact payload bytes without GPUI. The latest production
projection filter passes all 70 controls, including the active-group semantic
label case; the focused group filter also passes all five cases. These runs
overlap and are not additive coverage counts. Official native checks also
exercise group/child disclosure and exact test-clipboard Source Copy plus reading
state retained across resize/workspace navigation; system clipboard and live
provider streaming remain separate acceptance work.

```sh
cargo ck -p octarium-ui-message
cargo ckt -p octarium-ui-message
cargo nextest run -p octarium-ui-message --lib
```

Old GPUI mounted timer/typography fixtures are not executable native coverage.
Their interaction and geometry contracts still require equivalent NSH checks;
removing renderer-specific fixtures does not mark those requirements complete.
The original stream behavior contracts remain in
[UI module guidelines](../../docs/spec/ui/ui-module-guidelines.md),
[stream controls](../../docs/spec/sessions/session-stream-controls-contract.md)
and [Markdown rendering](../../docs/spec/ui/markdown-rendering-contract.md).

Native adapter-typed supervisor notices reuse the compact Inset disclosure with
localized decision/interview/progress titles, bounded agent/body summary and an
optional factual “Reply requested” label (not live Waiting). They start collapsed
and join activity groups, including singleton groups, without adding to operation
counts. Request body, original
message and serialized complete details JSON are separately labelled literal
sources with scoped Copy actions, including Child readings; raw source/key
revalidation rejects stale Copy. No reply/execute button is fabricated. Generic
Custom/System, user text/XML and assistant Markdown retain their existing policy.
The native producer fixture runs through Pi saved/live decoding, domain replay,
owned wire JSON transport, Presentation, ActivityGroups, rows and mounted
320/760 light/dark Session/Child
controls in `view/tests/compact_items/supervisor_notice.rs`. These headless checks
cover semantic Press/focus, not OS keyboard routing, native AX or clipboard receipt.

Optional agent-neutral `MessageNotice` metadata uses the same collapsed
disclosure without producer-specific variants or components. Adapters supply
semantic kinds and text/duration/reported-outcome facts; UI localizes these and
bounds the closed preview to three facts plus a remainder count. Ordinary text
needs no notice schema and retains its existing prose/custom policy. Unknown or
malformed native payloads stay on that generic path. Notices have no activity
state, operation count or command buttons. Original message and complete details
JSON remain separate literal Copy sources with the same stale-source checks.
Adapter-declared residual envelope/block metadata remains inspectable and
copyable as Raw record, including streaming previews; UI never decodes it for
semantics. Producer-independent rendering tests live in
`view/tests/compact_items/message_notice.rs`; native saved/live, localization and
mounted 320/760 light/dark Session/Child controls live in
`view/tests/compact_items/subagent_notice.rs`.
