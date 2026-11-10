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

The native integration is
[the client transcript adapter](../../apps/octarium-client/src/nsh/controller/transcript.rs),
[reading view](../../apps/octarium-client/src/nsh/ui/transcript_panel.rs) and
[payload view](../../apps/octarium-client/src/nsh/ui/payload_panel.rs).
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

Original Source Copy is distinct from native visible-text selection. Selection,
clipboard, cross-cell reading, keyboard/focus, native resource reclamation,
variable-height scroll anchors and prepend behavior need native acceptance;
a successful projection check is not evidence for those platform interactions.

## Scoped verification

Source controls remain registered in [presentation/tests.rs](src/presentation/tests.rs),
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
