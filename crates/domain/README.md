# minipi-domain

[Core index](../../docs/code-index/core/README.md)

Neutral session, workspace, file and preference values plus replayable
conversation projection. Read this crate for state transitions, normalized
messages, session display identity or persisted neutral schema. It has no Pi,
Backend, localization or GPUI dependency; decoding and filesystem effects live
with their adapters.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `minipi-domain`; serde and serde_json dependencies |
| [src/lib.rs](src/lib.rs) | Public branches and selected conversation/catalog/identity exports |
| [session facade](src/session.rs) | Session module declarations and prompt value exports |
| [workspace facade](src/workspace.rs) | Selected exports from private workspace modules |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [session/identity](src/session/identity.rs), [catalog](src/session/catalog.rs) | Session identity, runtime summary state, catalog and display-title extraction | [Session titles](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [message](src/session/message.rs), [coverage](src/session/message/coverage.rs), [event](src/session/event.rs), [history](src/session/history.rs) | Normalized content/events, adapter-proved source coverage and history entries independent of RPC envelopes | [Pi/domain boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [conversation](src/session/conversation.rs), [projection](src/session/projection.rs), [projection/read](src/session/projection/read.rs) | Timeline, phase, draft state, reducer/snapshots and shared immutable predicates | [Replay and stream](../../docs/spec/architecture/pi-rpc-gui-contract.md), [composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md) |
| [activity](src/session/activity.rs), [subagents](src/session/subagents.rs), [observation](src/session/subagents/observation.rs) | Detached activity and producer-assigned subagent facts/identities without execution authority | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [prompt](src/session/prompt.rs) | Neutral prompt images and draft-slot values; no native command or image encoding | [Composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md), [first-prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| [presentation](src/session/presentation.rs), [provenance](src/session/provenance.rs) | Neutral composer/close values and transient transcript/stream correspondence | [Retained resource boundary](../../docs/spec/ui/ui-module-guidelines.md), [retained ownership](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [display](src/display.rs) | Display-only extraction of generated leading skill invocations | [Verbatim/display boundary](../../docs/spec/sessions/session-stream-controls-contract.md) |
| [files](src/files.rs) | Neutral disk fingerprint and line-ending values used by service and draft owners | [File policy](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [settings facade](src/settings.rs), [appearance](src/settings/appearance.rs), [fonts](src/settings/fonts.rs) | Pure persisted appearance/theme and optional font identities | [Client preferences](../../docs/spec/workspace/client-preference-persistence-contract.md), [ownership](../../docs/spec/architecture/directory-structure.md) |
| [settings/locale](src/settings/locale.rs), [syntax](src/settings/syntax.rs) | Locale preference/normalization and opaque syntax theme/language IDs | [Typed i18n](../../docs/spec/ui/i18n-key-contract.md), [syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| [workspace/identity](src/workspace/identity.rs), [registry](src/workspace/registry.rs) | Lexical project/workspace/file/tab/terminal/agent identity and registration values | [Workspace ownership](../../docs/spec/architecture/directory-structure.md), [dock identity](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [workspace/dock](src/workspace/dock.rs), [payload_wire](src/workspace/dock/payload_wire.rs), [layout](src/workspace/layout.rs) | Panel payload validation/compatibility and resource-neutral persisted layout data | [Dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| [workspace/restore](src/workspace/restore.rs) | Restore-time resolver port and neutral path classifications/errors | [Restore validation](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |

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

Message semantics never come from native JSON keys. `title_eligible` separates
real user content from adapter fallback summaries; typed User constructors are
eligible by default, while native decoders explicitly exclude fallback content.
`HistoryReconciliation::ExactSource` is the default; only adapter-authorized saved
wrappers opt into `NormalizedContent`. Original raw equality remains an opaque
correspondence proof, not a schema decoder. `context_tokens` is normalized by the
adapter, including its provider usage policy; the reducer only adopts Some.

`RetryInfo`, unknown-delta indices, direct-command activity IDs and unknown event
type labels also arrive as normalized facts. Raw events remain exact inspection
evidence. Missing delta indices append after the current largest slot (starting
at 1); slot exhaustion retains the unplaced source in an Unknown timeline row
instead of overwriting the previous slot. Unknown event/entry labels are generic,
not Pi-specific. [Normalized-fact controls](src/session/projection/tests/normalized.rs)
use contradictory or foreign raw schemas to verify these ownership rules.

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

[Compaction projection](src/session/projection/compaction.rs) owns one neutral
`TimelineItem::Compaction` from real start through outcome and committed summary.
Saved source identity/boundary proof links history without textual-similarity
merging. A matched manual RPC can confirm only its observed operation; parent
phase and once-terminal request custody remain separate. Exit/stop interrupts
unfinished items rather than manufacturing success.

## Tests and check entrypoints

| Entry | Coverage route |
| --- | --- |
| [projection tests](src/session/projection/tests.rs) | Pure reducer behavior, including phase preservation and context-token projection |
| [catalog tests](src/session/catalog/tests.rs), [display tests](src/display/tests.rs) | Display-title and generated-skill presentation rules |
| [identity](src/session/identity/tests.rs), [prompt](src/session/prompt/tests.rs) | Session identity, draft restoration and retained image values |
| [subagent tests](src/session/subagents/tests.rs) | Neutral subagent/observation facts and retention controls |
| [dock tests](src/workspace/dock/tests.rs), [payload](src/workspace/dock/tests/payload.rs), [agent](src/workspace/dock/tests/agent.rs) | Payload compatibility, panel identity and agent restoration values |
| [appearance](src/settings/appearance/tests.rs), [fonts](src/settings/fonts/tests.rs), [locale](src/settings/locale/tests.rs), [syntax](src/settings/syntax/tests.rs) | Neutral preference serialization, defaults and validation |
| [Pi integration target](../pi/tests/domain_projection.rs) | Decode-to-domain replay/stream assertions owned by Pi, preserving the one-way dependency |

The [root README](../../README.md) defines check commands; these forms select
this package explicitly:

```sh
cargo check -p minipi-domain --all-targets --locked --offline
cargo clippy -p minipi-domain --all-targets --all-features --locked --offline -- -D warnings
cargo test -p minipi-domain --all-targets --locked --offline -- --test-threads=1
```

For protocol changes also run the Pi-owned integration route:
`cargo test -p minipi-pi --test domain_projection --locked --offline -- --test-threads=1`.
Formatting and combined workspace gates stay in the root README.

## Related owners and status

[Agent](../agent-protocol/README.md) owns shared session intents/operations and capabilities.
[Pi](../pi/README.md) owns native command classification and prompt/image wire
encoding, and decodes wire records and saved history before domain projection.
[Backend](../backend/README.md) applies runtime ownership checks and owns real effects;
[API](../api/README.md) carries typed observations. [i18n](../i18n/README.md) renders application copy
from the locale identities here. Restore ports do not perform live filesystem
resolution, and presentation values do not confer runtime release authority.

These neutral values support Backend state and UI client presentation. Their
availability alone does not establish native acceptance. In particular,
[legacy continuation](../../docs/spec/sessions/legacy-session-continuation-contract.md)
is historical for the current typed seam; follow its successor contracts for
current restoration and lifetime semantics. Implemented workspace retention is
recorded in [current B3 status](../../docs/plans/current-status.md#后端当前完成到哪里), with
[application residents](../ui-app/src/app/navigation.rs) and
[desktop retained selection](../../apps/minipi-desktop/src/composition/startup/navigation.rs)
as source routes. The [workspace-switch contract](../../docs/spec/workspace/workspace-switch-contract.md)
records the older proposal and stop-before-mount/rebind evidence; its pending-policy
wording predates the implemented selection route.
