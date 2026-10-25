# minipi-ui-message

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

Public module names do not always match filenames. The facade exposes
`presentation` from `projection.rs`, `stream_owner` from `owner.rs`,
`stream_render` from `render.rs`, and `transcript_input` as an alias of `input`.
Use these source links when following an import through those aliases.

| Concern | Current source and responsibility | Normative routing |
| --- | --- | --- |
| Borrowed transcript and revision identity | [input.rs](src/input.rs): canonical snapshots, saved previews and child evidence have distinct revision forms | [Borrowed reader](../../docs/spec/ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader) |
| Retained view state and event seam | [owner.rs](src/owner.rs), [render.rs](src/render.rs): scroller/projection/geometry owners, borrowed render input and host event callbacks | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md#session-stream-presentation) |
| Source-to-display projection | [projection.rs](src/projection.rs): stable source/display identities, cached rows, streaming handoff, tool pairing and deferred updates | [Executable projection](../../docs/spec/ui/ui-module-guidelines.md#executable-projection-contract) |
| Evidence-backed execution display | [execution.rs](src/execution.rs), a child of `presentation`: identifies execution fences from neighboring invocation evidence | [Stream presentation](../../docs/spec/ui/ui-module-guidelines.md#session-stream-presentation) |
| Prepared payloads and documents | [content.rs](src/content.rs), [document.rs](src/document.rs): source-preserving detail classification, prepared images and retained `TextDocument` slots | [Expanded bodies](../../docs/spec/sessions/session-stream-controls-contract.md#expanded-information-bodies), [Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Informational rows and sections | [information.rs](src/information.rs), [information/sections.rs](src/information/sections.rs): disclosure geometry, content placement, selection, Copy and image actions | [Expanded bodies](../../docs/spec/sessions/session-stream-controls-contract.md#expanded-information-bodies) |
| Prose and placeholders | [rows.rs](src/rows.rs), [skill.rs](src/skill.rs): ordinary message adapters and user skill projection | [Conversational Markdown](../../docs/spec/ui/markdown-rendering-contract.md) |
| Action-chain disclosure | [groups.rs](src/groups.rs), [groups/summary.rs](src/groups/summary.rs): group rows, nested retained list and factual summaries | [Secondary disclosure](../../docs/spec/sessions/session-stream-controls-contract.md#secondary-action-chain-disclosure) |
| Scrolling and reading column | [scroller.rs](src/scroller.rs), [layout.rs](src/layout.rs): public virtual-list adapter, navigation/following state and shared transcript/composer geometry | [Navigation](../../docs/spec/sessions/session-stream-controls-contract.md#navigation-and-jump-latest) |
| Image presentation | [image_tile.rs](src/image_tile.rs), [image_viewer.rs](src/image_viewer.rs): cached thumbnail/gallery frames and host-owned image overlay | [Stream controls](../../docs/spec/sessions/session-stream-controls-contract.md) |
| Labels and small summaries | [locale.rs](src/locale.rs), [tool_summary.rs](src/tool_summary.rs), [work_time.rs](src/work_time.rs): live localized labels, tool headers and elapsed-time view | [Locale changes](../../docs/spec/sessions/session-stream-controls-contract.md#live-language-changes), [work duration](../../docs/spec/sessions/session-stream-controls-contract.md#work-duration) |

For large-file work, distinguish `projection.rs` (what rows exist),
`information.rs` (how information rows render) and `lib.rs` (synchronization,
virtual-list changes and anchor restoration). Protocol adaptation belongs in
[Pi](../pi/README.md); replayable semantic state belongs in [domain](../domain/README.md).

## Follow the host boundary

[Main-session transcript adapters](../ui-sessions/src/panel/transcript.rs)
borrow the retained client's snapshot or saved preview and keep command dispatch,
frame scheduling and precise Copy at the session host. The
[canonical child owner](../ui-subagents/src/stream/canonical.rs)
supplies child revisions and local disclosure state to the same presentation.
Neither consumer turns shared transcript events into backend execution ownership.

The [reader acceptance record](../../docs/spec/engineering/quality-guidelines.md#accepted-reader-and-virtual-tab-verification)
describes its frozen source, including then-legacy production callers. Current
session code uses typed client presentation; that older receipt is not proof of
the later owning integration. See [current task disposition](../../docs/plans/current-status.md)
for the accepted backend split and its preserved historical checkpoints.

The [information-body plan](../../docs/plans/10-15-extensible-information-bodies/prd.md)
and [implementation plan](../../docs/plans/10-15-extensible-information-bodies/implement.md)
remain planning artifacts. Existing content classification is not acceptance of
the proposed Pi-only adaptation or complete extension coverage. The
[session UI extraction record](../../.archive/session-ui-split/implementation.md)
is historical and uses earlier crate names; follow current facade links above.

## Tests and scoped verification

| Change | Test entry points |
| --- | --- |
| Payload classification and original bytes | [content/tests.rs](src/content/tests.rs), [tool_summary/tests.rs](src/tool_summary/tests.rs) |
| Private cache and display identity | [projection/tests.rs](src/projection/tests.rs) |
| Cached image geometry and click payload | [image_tile/tests.rs](src/image_tile/tests.rs) |
| Main-host pairing, rows and geometry | [stream_projection.rs](../ui-sessions/src/panel/tests/stream_projection.rs), [stream_adapters.rs](../ui-sessions/src/panel/tests/stream_adapters.rs), [transcript tests](../ui-sessions/src/panel/tests/transcript.rs), [scroll_layout.rs](../ui-sessions/src/panel/tests/scroll_layout.rs) |
| Typed borrowing and child replay | [typed_read.rs](../ui-sessions/src/panel/tests/typed_read.rs), [canonical/tests.rs](../ui-subagents/src/stream/canonical/tests.rs) |

The [root README](../../README.md) is command authority. Its serial locked/offline
test command can be scoped to this package, then the affected host tests:

```sh
cargo test -p minipi-ui-message --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui-sessions --lib panel::tests::stream_projection --locked --offline -j1 -- --test-threads=1
```

Use the [ui-sessions](../ui-sessions/README.md) and [ui-subagents](../ui-subagents/README.md) pages to
choose additional host checks. Markdown parsing, document selection and text
performance continue in [ui-text source](../ui-text/src/lib.rs).
Virtual-window passes do not establish native clipboard/IME or compositor acceptance.
GPUI implementation requires the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
layout/interaction work also requires the [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
