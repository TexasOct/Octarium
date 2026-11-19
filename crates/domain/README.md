# octarium-domain

[Core index](../../docs/code-index/core/README.md)

Neutral session, workspace, file and preference values plus replayable
conversation projection. Read this crate for state transitions, normalized
messages, session display identity or persisted neutral schema. It has no Pi,
Backend, localization or GPUI dependency; decoding and filesystem effects live
with their adapters.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-domain` dependencies on serde, serde_json and ropey |
| [src/lib.rs](src/lib.rs) | Public branches and selected conversation/catalog/identity exports |
| [session facade](src/session.rs) | Session module declarations and prompt value exports |
| [workspace facade](src/workspace.rs) | Selected exports from private workspace modules |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [session/identity](src/session/identity.rs), [catalog](src/session/catalog.rs) | Session identity, runtime summary state, catalog and display-title extraction | [Session titles](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [message](src/session/message.rs), [coverage](src/session/message/coverage.rs), [event](src/session/event.rs), [history](src/session/history.rs) | Normalized content/events, adapter-proved source coverage and history entries independent of RPC envelopes | [Pi/domain boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [conversation](src/session/conversation.rs), [projection](src/session/projection.rs), [projection/read](src/session/projection/read.rs) | Timeline, phase, draft state, reducer/snapshots and shared immutable predicates | [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md), [composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| [projection/streaming](src/session/projection/streaming.rs) | Pure sparse block merge for adapter-normalized `MessageDelta`s; the caller owns envelope scope/sequence and retention of unplaced unknown evidence | [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [projection/stream_blocks](src/session/projection/stream_blocks.rs) | Shared immutable versions of sparse draft blocks and UTF-8 prefixes | [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [projection/admission](src/session/projection/admission.rs) | Opt-in read-only preflight plus atomic admission for total current and suspended sparse preview payloads; non-growth events bypass the budget and legacy `apply` keeps its historical bounded eviction | [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [tool](src/session/tool.rs) | Source-owned tool presentation categories, invocation summaries, targets and exact command/fence presentation facts; no execution authority | [Agent boundary](../agent-protocol/README.md#composition-and-evidence) |
| [usage](src/session/usage.rs), [plan](src/session/plan.rs) | Absolute token snapshots, provider-normalized context occupancy and reported plan steps; no billing or execution authority | [Session settings](../../docs/spec/sessions/session-settings-contract.md) |
| [hook](src/session/hook.rs) | Adapter-reported hook observations, exact opaque run identity and bounded retention metadata; separate from tool outcomes | [Hook research and boundary](../../docs/plans/10-29-agent-adapter/hook-observations.md) |
| [activity](src/session/activity.rs), [subagents](src/session/subagents.rs), [observation](src/session/subagents/observation.rs) | Detached activity and producer-assigned subagent facts/identities without execution authority | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [permission consumer](src/session/permission/consumer.rs) | Explicit responding epochs, shared guards and last-responder external-lease withdrawal; observation is not response authority | [Session decisions](../../docs/spec/sessions/session-composer-transitions-contract.md#capability-aware-input-and-session-decisions) |
| [prompt](src/session/prompt.rs) | Neutral prompt images, client-local UTF-8 `PromptFile` values and draft-slot values; no native command or image encoding | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md), [first-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [presentation](src/session/presentation.rs), [provenance](src/session/provenance.rs) | Neutral composer/close values and transient transcript/stream correspondence | [Retained resource boundary](../../docs/spec/ui/ui-module-guidelines.md), [retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [display](src/display.rs) | Display-only extraction of generated leading skill invocations | [Verbatim/display boundary](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [files](src/files.rs) | Neutral disk fingerprint and line-ending values used by service and draft owners | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [settings facade](src/settings.rs), [appearance](src/settings/appearance.rs), [fonts](src/settings/fonts.rs), [shortcuts](src/settings/shortcuts.rs) | Client appearance-class settings: theme preset identities **and their accent values**, optional font families, and the keymap defaults (command ids, per-platform strokes, contexts, hints) | [Client preferences](../../docs/spec/workspace/client-preference-persistence-contract.md), [ownership](../../docs/spec/architecture/directory-structure.md) |
| [settings/file_tree](src/settings/file_tree.rs) | Client-only tree sort/direction/hidden preferences and composable single-choice changes; no filesystem authority | [Client preferences](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [settings/locale](src/settings/locale.rs), [syntax](src/settings/syntax.rs) | Locale preference/normalization and opaque syntax theme/language IDs | [Typed i18n](../../docs/spec/ui/i18n-key-contract.md), [syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [workspace/identity](src/workspace/identity.rs), [registry](src/workspace/registry.rs) | Lexical project/workspace/file/tab/terminal/agent identity, registration values and backend-owned workspace naming provenance/revision | [Workspace ownership](../../docs/spec/architecture/directory-structure.md), [dock identity](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [workspace/dock](src/workspace/dock.rs), [payload_wire](src/workspace/dock/payload_wire.rs), [layout](src/workspace/layout.rs) | Panel payload validation/compatibility and resource-neutral persisted layout data | [Dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [workspace/restore](src/workspace/restore.rs) | Restore-time resolver port and neutral path classifications/errors | [Restore validation](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [workspace/terminal](src/workspace/terminal.rs) | Versioned managed-terminal intent and bounded opaque locator; native decoding/validation stays in the concrete adapter | [Exact terminal restore](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |

The workspace children are reached publicly through the workspace facade;
`projection/read` and `dock/payload_wire` are internal helpers. Follow the
facades when crossing package boundaries.

`NormalizedMessage`, `EntryMeta` and `ActivityItem` retain their heavy payloads
behind shared immutable versions. Cloning a conversation snapshot shares these
versions; a mutable field access uses copy-on-write so previously published
observations do not change. Reducer semantics, raw payloads and saved wire data
remain intact. This avoids cross-version copies, not content deduplication of
independently decoded equivalent records. The sharing/isolation regression lives
in `src/session/projection/tests/sharing.rs`.

Streaming snapshots also share their sparse block index. Appending copies the
touched block when it is shared, and large text uses Ropey to share unchanged
UTF-8 prefixes. The wire adapter serializes this text as the same JSON string.

Message semantics never come from native JSON keys. `title_eligible` separates
real user content from adapter fallback summaries; typed User constructors are
eligible by default, while native decoders explicitly exclude fallback content.
`HistoryReconciliation::ExactSource` is the default; only adapter-authorized saved
wrappers opt into `NormalizedContent`. Original raw equality remains an opaque
correspondence proof, not a schema decoder. `context_tokens` is normalized by the
adapter, including its provider usage policy; message projection only adopts Some.
`UsageUpdated` and `HistoryBatch::usage` instead carry absolute latest/cumulative
breakdowns and optional occupancy/capacity. They replace, never add, counters.
An adapter observation source/sequence rejects older same-source snapshots;
omitted history metadata does not erase a live observation. Explicit history
reset clears usage. Raw usage remains opaque, and overlapping cache/reasoning
counts are not summed or converted into invented billing costs.

`PlanUpdated` carries reported steps and statuses outside the transcript. A new
turn clears the previous plan; turn completion does not invent completed steps.

`ToolPresentation` arrives from adapters on canonical messages, streaming deltas
and typed activity annotations. Tool names and native argument/result schemas are
not interpreted here. Activity annotations require an existing invocation with
the exact call ID and tool name. Queued and Running invocations accept annotations;
an explicit source state update may advance Queued to Running, and never reopens a
terminal invocation. A
succeeded tool with a retained typed process association also accepts output and
terminal observations after its invocation returns, without reopening its state;
this association is not proof of process liveness. Neither presentation status
nor a final-output flag settles an invocation. Final output cannot be overwritten
by later partial or conflicting output, including for returned processes.
Original `ToolStart` arguments remain in `ActivityData::invocation_args`, separate
from mutable `latest` progress/result evidence. Each start creates a shared
immutable allocation: ordinary updates retain it, while a repeated start has a
fresh identity even when the producer reuses equal IDs, names and arguments.
Shared presentation can expose an
activity-only invocation before canonical call/result entries arrive, without
occupying or replacing the assistant message stream.
Typed output remains separate from retained opaque source evidence. Message states,
`ToolEnd`, `ToolStateUpdated`, retry and compaction outcomes are supplied by the
concrete adapter. Projection applies those facts; it does not promote an error
flag, missing result or turn settlement into a tool outcome. Absent state remains
unspecified, while confirmed host exit retains its distinct lifecycle authority.
See the [reducer identity controls](src/session/projection/tests/tool_facts.rs).

`HookObserved` updates one independent observation by its exact adapter-assigned
identity. Failed, blocked and stopped hook states are not tool states. Hook entries,
reported timing and opaque source evidence remain inspectable. `HistoryBatch`
carries hook observations and source/revision retention metadata outside native
history entries/cursors. A newer live observation cannot be rolled back by saved
metadata; saved Running means last observed, not currently executing. Bounded
retention prunes only explicitly omitted observations and exposes an omission
notice, never a count of failed tools. Hook observations and retention notices do
not interrupt tool-presentation correspondence. See the
[hook replay controls](src/session/projection/tests/hooks.rs).

`RetryInfo`, unknown-delta indices, direct-command activity IDs and unknown event
type labels also arrive as normalized facts. Raw events remain exact inspection
evidence. Missing delta indices append after the current largest slot (starting
at 1); slot exhaustion retains the unplaced source in an Unknown timeline row
instead of overwriting the previous slot. Unknown event/entry labels are generic,
not Pi-specific. [Normalized-fact controls](src/session/projection/tests/normalized.rs)
use contradictory or foreign raw schemas to verify these ownership rules.

[`StreamingMessage::apply_delta`](src/session/projection/streaming.rs) is the
shared pure reducer for `MessageDelta` block merges. Batch children are applied
recursively in source order; text/thinking chunks append to the existing
slot without replacing its text-like variant; end deltas replace; tool arguments
only extend an existing tool-call buffer. Unsequenced token chunks are **not
deduplicated**, and no sequence, offset, scope, canonical or decode decision is
inferred: the caller owns the envelope scope and sequence. The reducer does not
read events, clocks, facades, the filesystem or the timeline. When a missing
unknown-delta slot cannot be represented because the highest slot is
`usize::MAX`, the raw evidence is returned instead of overwriting the last block;
`ConversationState` records it as a live Unknown timeline row. This is only the
reusable delta foundation of P1, not complete P1: `MessageEnd` commit/custody,
canonical handoff, stream identity/lifecycle and transport sequencing remain
outside this reducer; `ConversationState` owns only the limited exact-producer
handoff below.

A visible confirmed history message with a non-empty source entry ID and no
local order may inherit observation/block sequence from exactly one non-closed
visible active or suspended preview with the same non-empty producer and
role/tool identity, provided the timeline has no other same-producer history row
with a different source entry ID. Only order is transferred; the canonical
body, raw JSON, producer identity and native ID remain authoritative, and sparse
block slots are preserved. Ordinary Pi recordings without producer IDs cannot
enter this handoff, so that path remains unresolved.

On a live end, the reducer suppresses the otherwise redundant live render row
only when exactly one confirmed canonical `HistoryMessage` already has the same
non-empty producer and role/tool identity, the same local sequence, and a
non-empty native source entry ID whose installed metadata is exactly one
`CanonicalEntryKind::Message` row with no pending appended entry or pending
history update. The existing `replaces_live_projection` raw or adapter-authorized
normalized fallback must also accept the pair. This is not content deduplication
and does not fabricate a native identity: missing, ambiguous or conflicting
facts keep the normal live row, and the existing end-before-history raw
replacement path is unchanged.

A visible switched-out preview without a non-empty producer ID is retained for
display when it holds actual blocks: the reducer marks it closed and
`Interrupted`, does not claim a completed end, and never resumes it from equal
text, raw data or an anonymous later event. This does not add a custody receipt:
retention still uses the same bounded suspended-preview capacity (128 entries /
8 MiB) and budget eviction remains possible, so B5 is not closed.

`ConversationState::check_preview_admission` is the read-only half of a
separate opt-in foundation, and `ConversationState::try_apply` calls that same
preflight before applying without preview eviction. A `MessageStart` or
`MessageUpdate` (including an entire batch) is admitted only if the resulting
total current plus suspended sparse previews fit an explicit `PreviewBudget`;
other events cannot grow the preview set, so they always bypass the budget and
remain applicable even when existing usage is over it, allowing `MessageEnd` to
release pressure. `PreviewUsage` counts every draft, including empty, hidden and
anonymous ones, and a conservative payload metric over sparse blocks only
(UTF-8 text/thinking, image data plus MIME type, tool id/name/compact argument
JSON plus argument buffer, compact unknown JSON). On excess the read-only check
returns the required usage without mutating; `try_apply` returns the original
event with the same usage and budget. Preflight projects into a private scratch
state cloned from the current and suspended drafts, so a rejected event leaves
bodies, phase, sequences, history cursor and timeline untouched. The scratch
repeats merge/accounting work and may allocate an incoming payload before
rejecting, so this is not zero-copy, preallocated, whole-poll-bounded intake.
Production callers still use legacy `apply`; that path retains its bounded
suspended eviction.

Child observations retain adapter-normalized `ChildMessageEvidence` and explicit
`ChildHistorySource` facts beside raw Source/Copy envelopes. These typed fields
are skipped during producer JSON deserialization. `HistoryBatch::child_ancestry`
selects semantic IDs/parents and rejects duplicates/cycles without re-decoding
raw records; normalized assistant model identity likewise comes from the adapter.
None of these read-only facts grants runtime, filesystem or retention authority.

[Committed append observations](src/session/projection/appended.rs) reuse this
projection while retaining unconfirmed source entries across snapshots. They do
not advance the confirmed history cursor/leaf or settle a stream. Ordered history
responses confirm those IDs without dropping newer observations, duplicating hidden
messages or shifting unrelated live messages. Source entry identity accompanies
normalized messages/unknown items; context-only metadata never deletes transcript
history. The public Pi-to-domain [append regressions](../pi/tests/domain_projection/entry_appended.rs)
cover this boundary without introducing a Pi dependency into domain.

Source-owned retained message replacements use `apply_history_entry_update`, not
append deduplication. Existing entries require the same ID, parent, role, producer
and tool identity. Replacement reuses canonical projection without advancing row
order, cursor or leaf. Bounded pending replacements (4,096 IDs / 8 MiB) can arrive
before bootstrap without creating rows; stale history reads cannot roll them back.
Only the exact confirmed version retires pending evidence. See the
[history-update controls](src/session/projection/tests/history.rs).

Confirmed history entries carry a typed `CanonicalEntryKind`. Batch/reconciliation
paths classify messages, custom messages and branch summaries as `Message`;
compaction, markers, headers and metadata are `Other`; producer-unknown entries
stay `Unknown`. `EntryMeta::new` defaults to `Unknown`, and unconfirmed appends
never upgrade the class or advance the confirmed leaf. `ConversationSnapshot::
canonical_branch_messages` returns root-to-leaf message IDs only when the current
confirmed leaf reaches an explicit `None` parent with no duplicate, cycle,
missing parent, unknown class or pending same-ID ambiguity; side branches and
`Other` entries are not counted. A duplicate native ID within one response stays
ambiguous even when identical; the batch loop retains one extra metadata row for
proof without rendering it twice, and an exact later confirmation is idempotent.
Full authoritative replay resets the ambiguity. No confirmed leaf is returned as
`None`, not an empty history claim. See
[canonical-branch controls](src/session/projection/tests/canonical_branch.rs).

[Compaction projection](src/session/projection/compaction.rs) owns one neutral
`TimelineItem::Compaction` from real start through outcome and committed summary.
Saved source identity/boundary proof links history without textual-similarity
merging. A matched manual RPC can confirm only its observed operation; parent
phase and once-terminal request custody remain separate. Exit/stop interrupts
unfinished items rather than manufacturing success. A `CompactionMarker` can
represent a real native completion without an exposed summary: exact producer
identity reconciles its live/history row and activity, without a fake message
or inference from a deprecated status notification.

## Tests and check entrypoints

| Entry | Coverage route |
| --- | --- |
| [projection tests](src/session/projection/tests.rs) | Pure reducer behavior, including phase preservation and context-token projection |
| [stream handoff tests](src/session/projection/tests/handoff.rs) | Exact-producer preview-to-canonical order transfer, reverse live-row suppression, and identity/confirmation negative controls |
| [streaming reducer tests](src/session/projection/streaming/tests.rs) | Sparse delta merge parity against production `ConversationState`, source-order batches and unknown-evidence retention |
| [preview admission tests](src/session/projection/admission/tests.rs) | Total-preview budget accounting, atomic start/batch rejection and retry, UTF-8 byte boundaries, identified resume and anonymous distinctness, explicit retain budget, live-end release |
| [catalog tests](src/session/catalog/tests.rs), [display tests](src/display/tests.rs) | Display-title and generated-skill presentation rules |
| [identity](src/session/identity/tests.rs), [prompt](src/session/prompt/tests.rs) | Session identity, draft restoration and retained image values |
| [subagent tests](src/session/subagents/tests.rs) | Neutral subagent/observation facts and retention controls |
| [dock tests](src/workspace/dock/tests.rs), [payload](src/workspace/dock/tests/payload.rs), [agent](src/workspace/dock/tests/agent.rs) | Payload compatibility, panel identity and agent restoration values |
| [appearance](src/settings/appearance/tests.rs), [fonts](src/settings/fonts/tests.rs), [locale](src/settings/locale/tests.rs), [syntax](src/settings/syntax/tests.rs) | Neutral preference serialization, defaults and validation |
| [Pi integration target](../pi/tests/domain_projection.rs) | Decode-to-domain replay/stream assertions owned by Pi, preserving the one-way dependency |

The [root README](../../README.md) defines check commands; these forms select
this package explicitly:

```sh
cargo check -p octarium-domain --all-targets --locked --offline
cargo clippy -p octarium-domain --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-domain --all-targets --locked --offline -- --test-threads=1
```

For protocol changes also run the Pi-owned integration route:
`cargo test -p octarium-pi --test domain_projection --locked --offline -- --test-threads=1`.
Formatting and combined workspace gates stay in the root README.

## Related owners and status

[Agent](../agent-protocol/README.md) owns shared session intents/operations and capabilities.
[Pi](../pi/README.md) owns native command classification and prompt/image wire
encoding, and decodes wire records and saved history before domain projection.
[Service](../service/README.md) applies runtime ownership checks and owns real effects;
[Host](../host/README.md) composes the local owner;
[API](../api/README.md) carries typed observations. [i18n](../i18n/README.md) renders application copy
from the locale identities here. Restore ports do not perform live filesystem
resolution, and presentation values do not confer runtime release authority.

These neutral values support Backend state and UI client presentation. Their
availability alone does not establish native acceptance. In particular,
[legacy continuation](../../docs/spec/sessions/legacy-session-continuation-contract.md)
is historical for the current typed seam; follow its successor contracts for
current restoration and lifetime semantics. Backend retention is recorded in
[current B3 status](../../docs/plans/current-status.md#后端当前完成到哪里).
The former GPUI resident/desktop selection sources have been removed; current
client selection is in [NSH selection](../../apps/octarium-client/src/nsh/selection.rs)
and [navigation](../../apps/octarium-client/src/nsh/ui/shell/navigation.rs).
Those entrypoints do not prove complete resident/Dock migration. The
[workspace-switch contract](../../docs/spec/workspace/workspace-switch-contract.md)
retains the older proposal and stop-before-mount/rebind evidence; check current
NSH mounting separately.

`ConversationDrafts` retains per-slot text-file attachments independently of the
caption and images. They are client-local pending values; the session composer
freezes their full, JSON-framed content into prompt text at Send. Generic image/text
restore helpers leave these independent file lists untouched; the composer owns
explicit file occurrence consumption and automatic queue-slot settlement.

`MessageData::supervisor_notice` carries adapter-validated informational request
reason, optional reply-requested fact, agent and exact body. This is not a tool,
live pending state, success/failure outcome or capability to answer. Original
message blocks/details/raw remain source-owned and unchanged.

`MessageData::notice` is optional agent-neutral display metadata: a semantic
notice kind and ordered text/duration/reported-outcome facts. It does not carry
producer-specific control, steering or workflow schemas. Plain messages need no
notice metadata. Reported outcomes are not the notice's execution state, current
observations or control capabilities. Stream previews retain the same facts and
original details as history; adapters own native schema validation.
