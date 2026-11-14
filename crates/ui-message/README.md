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
| The one NSH message-row renderer (`RowStyle::Session` / `RowStyle::Child`) | [view.rs](src/view.rs) |
| Single-owner activity disclosure, source revalidation and factual running clock | [view/header.rs](src/view/header.rs) |
| Per-document Modern typography, headings, links and code/quote parts | [view/reading.rs](src/view/reading.rs) |

Parent sessions project through `transcripts::Transcripts` on the client worker;
child conversations project through `octarium_ui_subagents::reading::Reader`.
Both produce `rows::TranscriptRow` and render through the same renderer:
`view::message_row(..., copy: ViewCopy)` accepts the application's reactive i18n
signal for both session and child views. Recursive children use the same locale
and rendering tree. Sections carry `octarium_ui_text::native::ReadingKind`
directly, including code language hints. There is one row DTO,
one projection and one renderer. The client reading column
only mounts the rows; it owns the scroll, follow/pause and composer layout.
[ui-text](../ui-text/README.md) supplies native rich text, selection and image
reading. Mounted NSH views own focus, disclosure, measurement and scrolling;
source correspondence does not move into those views.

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
  JSON remains literal. Exact original payloads remain separate from readable
  JSON or other rendered representations.

`ActivityGroups` retains source grouping, original semantic action labels,
operation counts and logical `ReadingAnchor` identity. The NSH adapter consumes
its original headers/children directly: group expansion reveals unchanged
children and does not expand their payloads. Group and child reading state are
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
without reflow; timestamps remain quiet and visible only when authoritative.
`TranscriptRead` borrows canonical `history_entries` from snapshots/previews and
the child reader. Presentation joins only a unique exact `source_entry_id` to
`EntryMeta.id`; absent/ambiguous/invalid metadata and unrelated live previews
carry no time. Typed `SentAt` crosses the shared DTO and formats as user-local
24-hour `HH:mm` at the view boundary, omitting on timezone discovery failure.
No elapsed timer, current time, raw payload or session update substitutes for a
send instant. Assistant prose now has one compact Copy reply at the work footer, rather than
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

Activity/tool rows are quiet
transparent disclosures, not nested cards: their single shared-recipe press root
owns the real expanded accessibility state, fixed icon column and trailing
factual status/count. Collapse hides, rather than disposes, the retained sections
and independently opened children. A queued disclosure revalidates both RowId
and the current disclosure capability before changing state.
Typed `ActivityVisual` preserves Tool, Thinking, Code and Group identities through
projection without inspecting localized labels. Resting disclosures use semantic
icons; hover/open uses the shared chevron. Thinking summaries use UI typography
rather than command monospace; group summaries keep a separate factual count and
an indented, transparent child chain. Open/hover titles gain reading contrast;
errors retain their factual status rather than implying success from an icon.
Tool disclosures use the product Lucide wrench (unrelated terminal UI is unchanged).
Typed activity state and elapsed duration cross the row DTO independently of labels.
Only actual Running tool descendants activate a group's Accent pulse/spinner;
Queued and Waiting remain static with their diagnostics. Native animations are
removed on settlement and live Reduce Motion changes, retaining static Running
text/icon/color. Terminal tool metadata reads elapsed duration, then a semantic
outcome icon; successful status text is omitted visually but remains in the
localized disclosure AX name. Individual tool failure, cancellation and
interruption diagnostics stay visible. Group summaries/counts remain neutral:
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
owner-bound interval recomputes from that original instant and retires with the
run; absent start evidence never fabricates a clock or running state. Projection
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
