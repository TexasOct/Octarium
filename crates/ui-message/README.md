# octarium-ui-message

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

Owns shared transcript presentation: borrowed input, cached display rows,
information bodies, virtual scrolling and viewport restoration. Read this page
for rendering or projection changes shared by main sessions and child history.
It has no session host or prompt authority.

Entry points: [Cargo manifest](Cargo.toml) and
[public facade / render and sync orchestration](src/lib.rs).
The facade is also a substantial implementation file: `render_conversation`,
`TranscriptSync`, group toggles and measured frame restoration live there.

## Choose the module group

Module names match their files, so `presentation.rs`, `stream_owner.rs` and
`stream_render.rs` need no `#[path]` redirection. The facade still exposes
`transcript_input` as an alias of `input`; use these source links when
following an import through that alias.

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Borrowed transcript and revision identity | [input.rs](src/input.rs): canonical snapshots, saved previews and child evidence have distinct revision forms | [Borrowed reader](../../docs/spec/ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader) |
| Retained view state and event seam | [stream_owner.rs](src/stream_owner.rs), [stream_render.rs](src/stream_render.rs): scroller/projection/geometry owners, borrowed render input, host event callbacks, and `reclaim_derived`/`restore_cold_anchor` for cold panels that discard rebuildable caches | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md#session-stream-presentation) |
| Source-to-display projection | [presentation.rs](src/presentation.rs): stable source/display identities, cached rows, streaming handoff, tool pairing and deferred updates | [Executable projection](../../docs/spec/ui/ui-module-guidelines.md#executable-projection-contract) |
| Evidence-backed execution display | [presentation/execution.rs](src/presentation/execution.rs), a child of `presentation`: identifies execution fences from neighboring invocation evidence | [Stream presentation](../../docs/spec/ui/ui-module-guidelines.md#session-stream-presentation) |
| Prepared payloads and documents | [content.rs](src/content.rs), [JSON formatter](src/content/json.rs), [reading view](src/content/view.rs), [document.rs](src/document.rs): source-preserving classification, reversible JSON/wrap controls, prepared images and retained documents; protocol correspondence is supplied by Pi | [Expanded bodies](../../docs/spec/sessions/session-stream-controls-contract.md#expanded-information-bodies), [Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Informational rows and sections | [information.rs](src/information.rs), [information/sections.rs](src/information/sections.rs): disclosure geometry, content placement, selection, Copy and image actions | [Expanded bodies](../../docs/spec/sessions/session-stream-controls-contract.md#expanded-information-bodies) |
| Prose and placeholders | [rows.rs](src/rows.rs), [skill.rs](src/skill.rs): ordinary message adapters and user skill projection | [Conversational Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Action-chain disclosure | [groups.rs](src/groups.rs), [groups/summary.rs](src/groups/summary.rs): group rows, nested retained list and factual summaries | [Secondary disclosure](../../docs/spec/sessions/session-stream-controls-contract.md#secondary-action-chain-disclosure) |
| Scrolling and reading column | [scroller.rs](src/scroller.rs), [layout.rs](src/layout.rs): public virtual-list adapter, navigation/following state and shared transcript/composer geometry | [Navigation](../../docs/spec/sessions/session-stream-controls-contract.md#navigation-and-jump-latest) |
| Image presentation | [image_tile.rs](src/image_tile.rs), [image_viewer.rs](src/image_viewer.rs), [image_memory.rs](src/image_memory.rs): mounted raster leases, bounded static thumbnails and host-owned image overlay | [Stream controls](../../docs/spec/sessions/session-stream-controls-contract.md) |
| Labels and small summaries | [locale.rs](src/locale.rs), [tool_summary.rs](src/tool_summary.rs), [work_time.rs](src/work_time.rs): live localized labels, tool headers and elapsed-time view | [Locale changes](../../docs/spec/sessions/session-stream-controls-contract.md#live-language-changes), [work duration](../../docs/spec/sessions/session-stream-controls-contract.md#work-duration) |

Pi expands `/skill:<name>` prompts into a generated `<skill ...>` wrapper. The
user projection keeps the invocation as ordinary message text (`/skill:<name>`,
then the user's own words) and never displays the wrapped skill body; a
command-only message therefore still renders a normal bubble. Session titles use
the user's own text when present and fall back to the invocation marker.

For large-file work, distinguish `presentation.rs` (what rows exist),
`information.rs` (how information rows render) and `lib.rs` (synchronization,
virtual-list changes and anchor restoration). Protocol adaptation belongs in
[Pi](../pi/README.md) and [Codex](../codex/README.md); replayable semantic state
belongs in [domain](../domain/README.md).

Tool headers consume adapter-supplied `ToolPresentation`: category, target,
preview and optional command input. Concrete tool lists, argument extraction,
result decoding and Pi workflow designation stay in the adapters. This crate owns
layout truncation, category-to-icon/localized group mapping and exact presentation
correspondence, not execution authority. Original arguments, typed output and
residual Source payloads remain independently inspectable. Canonical pairing and
live activity updates require the exact invocation ID and tool name. Metadata and
identity-only changes invalidate display caches without reformatting history.
Activity-only invocations with original typed start arguments render through the
same tool rows independently of the assistant stream. Exact call ID and name
retain row/disclosure identity when the canonical invocation arrives; existing
canonical or streamed calls/results with that exact ID and name suppress the
temporary activity row. A conflicting name remains independently inspectable;
ID ambiguity still forbids pairing. Repeated ToolStart evidence retires the old
temporary input/disclosure identity, and passes the host synchronization gate
even if state and arguments are equal. Progress retains the original identity.
Message, tool, retry and compaction outcome states come from the adapter/session
projection. Missing state remains unspecified: this crate does not infer success
from result presence, failure from a raw flag, or interruption from turn phase.
Result-owned output remains authoritative even when its state is unspecified;
activity progress cannot overwrite it. Source states also survive ordinary and
tagged Thinking projection.

Typed hook observations render as standalone information rows with their reported
state, duration, details and Source. They are not tool executions or generic
“other activity” groups. Exact run identity retains disclosure across status-only
updates. Hook annotations do not break an otherwise exact tool call/result pair;
unknown opaque events still retain conservative boundary behavior. Bounded hook
retention has a separate observation-loss notice, not a tool outcome. See
[hook projection controls](src/presentation/tests/hooks.rs).

The private [tagged-thinking projection](src/presentation/thinking.rs) also routes
assistant text containing `<thinking>…</thinking>` or `<think>…</think>` through
the existing Thinking body. It parses assembled text (including split stream
tags), keeps prose in source order, and preserves raw blocks and sparse source
indexes. Markdown code, escaped tags, authored JSON and other message roles stay
literal. Derived rows have independent keys retained through verified completion
and producer-record handoff; token updates never reformat committed history.
Controls are covered by the [main-panel regression](../ui-sessions/src/panel/tests/transcript/tagged_thinking.rs),
and parsing/identity cases by [projection tests](src/presentation/tests/thinking.rs).

Context compaction is a standalone ordinary information row, outside action
chains, with one retained key across running/completed/history confirmation.
Its original summary/error uses existing disclosure, reading and Copy controls;
no compact-specific card or timer is invented. Active Thinking group summaries
omit the redundant second Thinking label. See [archived compaction UI evidence](../../.archive/10-15-extensible-information-bodies/research/compaction-visual-design.md).

## Generic terminal color display

Diagnostic text and terminal/tool payloads keep their original prepared source
and use [ui-text's ANSI projection](../ui-text/README.md#ansi-bearing-payloads),
without adapter/backend name checks. Actual control-bearing leaves render safe
foreground/dim text; unsupported terminal actions are consumed, never executed.
ANSI-free Markdown, JSON and literal bracket/textual escape syntax are unchanged.
`tool_summary::bounded` projects controls before whitespace folding and its
60-character Unicode truncation, so headers never spend their visible budget on
escape bytes. Summaries remain plain text, not a second terminal style owner.

Visible partial selections copy projected text with matching UTF-8 geometry;
SelectAll and explicit Source Copy retain exact original payload bytes. Payload
view controls and summary regressions cover both diagnostic/plain and terminal
paths; they do not establish native compositor/system clipboard acceptance.

## Image memory policy

Chat galleries, tool thumbnails and draft attachments decode on the background
executor into static thumbnails of at most 512 pixels per edge. The viewer alone
requests full-resolution pixels. Both paths preserve the original encoded source.
Encoded input is capped at 32 MiB and raster input at 16 megapixels; animations
use the first frame. Over-limit/corrupt input keeps the existing readable fallback.

Mounted keyed leases bypass GPUI's permanent image asset cache. Unmount releases
CPU pixels and schedules atlas removal. Thumbnail and viewer pixels have separate
128 MiB reservation pools so thumbnails cannot starve the viewer; admission beyond
a pool budget produces the existing fallback. At most two raster decoders run at
once on the display path. Attachment import validation/conversion has a separate
two-worker FIFO pool owned by Sessions, with cancellable job waiters and its own
input limits; it does not share these display permits.
These are CPU-pixel budgets, not a total-process/GPU memory guarantee:
full-size decoding and resizing need bounded temporary allocations, and graphics
drivers may retain atlas capacity after entries are removed.

## Follow the host boundary

[Main-session transcript adapters](../ui-sessions/src/panel/transcript.rs)
borrow the retained client's snapshot or saved preview and keep command dispatch,
frame scheduling and precise Copy at the session host. The
[canonical child owner](../ui-subagents/src/stream/canonical.rs)
supplies child revisions and local disclosure state to the same presentation.
Neither consumer turns shared transcript events into backend execution ownership.
Observed children borrow an absolute producer-keyed `LiveMessage` tail via
`TranscriptRead::with_live_messages`; native sessions retain their single-message
stream input. Both use the same row projection and renderer. Independent history
and live revisions keep token updates out of the committed-source cache. Only
actual record IDs and producer block offsets authorize observed live-to-history
key handoff; equal text is not identity. Regression coverage is in
[presentation/tests/live.rs](src/presentation/tests/live.rs).

The [reader acceptance record](../../docs/spec/engineering/quality-guidelines.md#accepted-reader-and-virtual-tab-verification)
describes its frozen source, including then-legacy production callers. Current
session code uses typed client presentation; that older receipt is not proof of
the later owning integration. See [current task disposition](../../docs/plans/current-status.md)
for the accepted backend split and its preserved historical checkpoints.

The [information-body plan](../../.archive/10-15-extensible-information-bodies/prd.md)
and [implementation plan](../../.archive/10-15-extensible-information-bodies/implement.md)
are [archived on user request](../../.archive/10-15-extensible-information-bodies/archive-note.md),
not accepted as a whole. The [first verified slice](../../.archive/10-15-extensible-information-bodies/native-implementation.md) adds source-owned coverage, direct syntax/JSON reading, result-first settled sections and larger viewports. Original ACs and remaining adaptation/extension acceptance stay open. The
[session UI extraction record](../../.archive/session-ui-split/implementation.md)
is historical and uses earlier crate names; follow current facade links above.

## Tests and scoped verification

| Change | Test entry points |
| --- | --- |
| Payload classification and original bytes | [content/tests.rs](src/content/tests.rs), [neutral coverage](src/content/tests/coverage.rs), [view controls](src/content/view/tests.rs), [tool_summary/tests.rs](src/tool_summary/tests.rs); source-codec tests now live in [Pi coverage](../pi/src/protocol/coverage/tests.rs) |
| Private cache and display identity | [presentation/tests.rs](src/presentation/tests.rs), [tool output observation](src/presentation/tests/tool_outputs.rs): live partial consumers, settled authority and prose/tool token invalidation |
| Timer reconciliation and batched list invalidation | [tests/tool_timers.rs](src/tests/tool_timers.rs), [scroller/tests.rs](src/scroller/tests.rs): stable sync work, active/timing lifetime, one-notify batches and real measured heights |
| Deferred-pair frame convergence | [main pending tests](../ui-sessions/src/panel/tests/transcript/pending.rs), [child pending tests](../ui-subagents/src/stream/canonical/tests/pending.rs), [typography invalidation](src/tests/pairing.rs): stable intent, natural-input wake and restore-budget recovery |
| Image memory, geometry and original click payload | [image_memory/tests.rs](src/image_memory/tests.rs), [image_tile/tests.rs](src/image_tile/tests.rs) |
| Quiet payload commands | [native payload style controls](../ui-sessions/src/panel/tests/transcript/payloads/style.rs): leading disclosures, single reading toolbar, multiblock/empty Copy, mixed formats and native keyboard/pressed semantics |
| Main-host pairing, rows and geometry | [stream_projection.rs](../ui-sessions/src/panel/tests/stream_projection.rs), [stream_adapters.rs](../ui-sessions/src/panel/tests/stream_adapters.rs), [transcript tests](../ui-sessions/src/panel/tests/transcript.rs), [scroll_layout.rs](../ui-sessions/src/panel/tests/scroll_layout.rs) |
| Typed borrowing and child replay | [typed_read.rs](../ui-sessions/src/panel/tests/typed_read.rs), [canonical/tests.rs](../ui-subagents/src/stream/canonical/tests.rs) |

The [root README](../../README.md) is command authority. Its serial locked/offline
test command can be scoped to this package, then the affected host tests:

```sh
cargo test -p octarium-ui-message --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-ui-sessions --lib panel::tests::stream_projection --locked --offline -- --test-threads=1
```

Use the [ui-sessions](../ui-sessions/README.md) and [ui-subagents](../ui-subagents/README.md) pages to
choose additional host checks. Markdown parsing, document selection and text
performance continue in [ui-text source](../ui-text/src/lib.rs).
Virtual-window passes do not establish native clipboard/IME or compositor acceptance.
GPUI implementation requires the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
layout/interaction work also requires the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
