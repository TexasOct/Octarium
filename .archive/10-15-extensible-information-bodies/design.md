# Extensible information bodies: technical design

Status: **archived on user request; not whole-plan acceptance**. [Archive disposition](archive-note.md) retains the unfinished scope. The later [Thinking / standalone compact delivery](research/compaction-visual-design.md) supersedes only the older proposal to keep compaction inside action chains; it does not authorize an aggregate outcome header for other groups.

Pre-archive status: native implementation **in progress**, authorized after the documentation/preview stages. Current verified scope and open items are in [native-implementation.md](native-implementation.md). The [2026-10-26 approved decisions](research/2026-10-26-decisions.md) extend this technical design with neutral multi-Agent facts, evidence-based result composition, formatting/highlighting and memory/source guarantees; they supersede conflicting earlier presentation proposals. Native ACs remain open.

## 1. Architecture decision

The parsing and adaptation seam is inside `octarium-pi`. Pi owns concrete wire models, tolerant codecs, entry/event dispatch, custom namespace dispatch, tool-schema recognition and normalization into domain-owned semantic values. Moving these branches to another crate under the name of a registry would violate the user's constraint.

The presentation seam is now `octarium-ui-message`, shared by main and child hosts. It selects layouts and capabilities from neutral semantic families. Shared primitives and theme are `octarium-component`, `octarium-ui-theme` and text/syntax owners; they must not acquire Pi types to support information rendering. Pi is the first adapter, not a canonical transport schema. Future Agent adapters translate directly to domain facts, preserving their distinct capabilities and unknowns.

Dependency arrows point from consumer to dependency:

```text
octarium-pi ---------> octarium-domain <--------- octarium-api
     ^                    ^                      ^
     |                    |                      |
     +------------- octarium-backend ---------------+
                          ^
                          |
             octarium-ui-message ---------> component / text / syntax / theme / i18n
```

This is the required dependency slice, not the entire current Cargo graph. Current host adapters are `ui-sessions` and `ui-subagents`; use their READMEs rather than predecessor package names. Domain/API already lack a Pi Rust dependency, but some semantic interpretation remains in domain/UI. This task removes it from affected information paths. Domain/API must not add a Pi dependency, including dev dependencies to recover old fixtures.

## 2. Responsibility table

| Owner | Owns | Must not own |
| --- | --- | --- |
| `octarium-pi` | JSONL/RPC/history wire types; missing/null/wrong-type rules; Pi roles, stop reasons and custom names; validated tool/custom schemas; source envelope decomposition; source-comparison eligibility | GPUI elements, colors, localized labels, view disclosure, lifecycle command admission |
| `octarium-domain` | Neutral message/information/process facts; replay and deduplication; visibility constraints; lifecycle transitions; semantic activity correlation and source identity | Reading Pi JSON fields, matching raw Pi/custom discriminator strings, Pi imports |
| `octarium-backend` | Real session/workspace/runtime authority; receipt/generation validation; eligible commands; snapshot publication and source retrieval | Private payload-shape codecs, another information reducer, UI layout |
| `octarium-api` | Existing transport-independent snapshots/commands with domain semantic data and typed capability facts | Pi wire records, per-source custom schemas, colors or GPUI values |
| `octarium-ui-message` | Cached source-to-display projection; semantic presentation definitions; common frame/details; dedicated complex layouts; retained interaction and theme/locale rendering | Dispatch by `entry.type`/`customType`, schema-dependent field sniffing, fabricated process/action authority |
| Quiet preview | Samples and presentation review against normalized design cases | Production decoding authority or proof that a simulated phase/action exists |

Opaque source values and source type labels may cross the seam for exact retention and inspection. Their fields must not control downstream business semantics. Generic JSON serialization, structural equality and literal text display are allowed. A blanket ban on `serde_json` or the string `customType` would incorrectly reject legitimate source inspection and fixture text.

## 3. Neutral contract

Extend the existing `NormalizedMessage`, `SessionEvent`, `SessionEntry` and `TimelineItem` owners rather than creating a competing conversation model. The following names describe proposed responsibilities; they are not claims of existing Rust exports:

| Value | Required meaning |
| --- | --- |
| `MessageFacts` | Typed outcome/cancellation, observed context usage, terminal command/exit facts, a validated user-echo payload and title-text eligibility |
| `InformationRecord` | Stable source-backed identity, semantic kind, typed payload, visibility constraint and optional process reference |
| `InformationKind` (domain semantic kind) | Operational meaning such as configuration change, context summary/adjustment, usage, extension state, advisory or unknown; distinct from the UI's current rendering enum |
| `SourceDescriptor` / comparison facts | Origin, existing source identity, preserved raw value, extracted opaque label and explicit reconciliation eligibility |
| `PayloadCoverage` | Proven normalized-to-source correspondence, additional opaque metadata and full-envelope ownership when decomposition is unproven |
| `ProcessObservation` | Correlated process instance and typed observed phase/result; no invented start history, current command permission or completion percentage |

Keep the existing typed message roles, blocks and activity snapshots where they already express neutral facts. Do not replace them with an untyped `kind + Value` model requiring every consumer to decode again. A new family should carry a typed payload; an unknown source can carry only opaque inspection data.

Pi prepares untruncated summary facts, explicit targets and source-format hints. UI owns whitespace normalization for previews, display truncation, typography, source-code language selection, colors and localized labels. Pi must not emit rendered labels or fixed-width layout strings.

This also covers tool-name aliases currently used by `Content::read_output`: Pi identifies a source-reading operation and its target as semantic facts; UI chooses syntax highlighting from that typed purpose and target. For malformed subagent observations, Pi supplies which neutral observation becomes uncertain instead of having the reducer compare a widget protocol name.

Message outcome normalization preserves explicit cancellation precedence, nonblank failure reasons, original error bytes and unknown stop-reason retention. The domain's `was_failed`/`was_aborted` queries become typed queries rather than comparisons with Pi strings. Zero/absent usage and tolerant numeric fields retain their current semantics.

Validated user-echo data must preserve the current wire-shape eligibility and exact image order/bytes. Backend retains accepted-prompt ownership and Steer-before-Follow-up matching; moving parsing must not broaden when an echo can retire queued attachments. Title extraction uses its own normalized eligibility/text facts, because its joining rule differs from queue echo matching.

## 4. Two extension points

### Source adapters in Pi

Use an explicit, statically compiled registration/dispatch module inside Pi, composed from focused entry/custom/tool adapters. A source adapter returns validated semantic values or a preserved unsupported result. All live and saved paths call the same adaptation functions for the same source shape.

Custom names stay an open set. The 11 observed values are test coverage, not a closed protocol enum. Similar field names do not establish identical schemas; each known adapter validates its own actual shape and returns the generic fallback when validation fails.

### Semantic presentation definitions in ui-message

One definition per neutral family selects the common layout, default display policy, disclosure capability, icon role, localized title, payload layout and state affordances. Use typed functions/definitions, not a runtime plugin framework or executable JSON configuration.

Common layouts cover plain prose, user bubbles, compact information, expandable detail, metrics and structured references. Reuse the existing `information.rs`, `information/sections.rs`, `Content` and retained text/Markdown infrastructure. Dedicated layouts remain available for the existing subagent tree and image gallery.

Separate disclosure capability from tool classification. Replace type-specific eligibility checks in one reviewed migration and preserve initial disclosure for every existing kind. A hidden content constraint remains upstream; UI preferences cannot override it.

Adding a new custom namespace that fits a family changes Pi registration and fixtures only. Changing that family's appearance changes its presentation definition. New genuinely different semantics may extend the domain and add a dedicated layout; that is an explicit contract change, not a promise of configuration-only extensibility.

## 5. Ingestion and replay

```text
RPC events / entry_appended / get_entries / saved JSONL
  -> Pi wire decoding and compatibility normalization
  -> shared Pi entry, message and custom adapters
  -> neutral events/entries + source/comparison/coverage facts
  -> existing domain reducers
  -> backend's current snapshot/provenance publication
  -> borrowed TranscriptRead
  -> cached semantic presentation
  -> retained common/dedicated rendering
```

`entry_appended` is an entry delivery mechanism, not a new display category. Reuse a single entry decoder for its payload and history batches. Add explicit known handling only after the actually installed producer's payload has a pinned fixture. The 1.1.0 inventory is historical evidence and must not be treated as a current producer guarantee.

Persisted entry IDs are the durable history deduplication key. Preserve parent, append order, cursor and response leaf semantics even for hidden records. An event without a durable entry ID retains existing generation/local provenance; do not fabricate a Pi cursor or assume two equal summaries identify the same operation.

Ordinary messages reconcile only by their complete authoritative source value. Pi marks supported wrapper cases eligible for normalized equivalence; the domain applies that policy without reading raw `type`. Preserve current strict field comparison, source-key handoff and ambiguity behavior. Avoid using a collision-prone hash as sole identity proof.

Do not turn the existing append-order projection into a new active-branch algorithm. Saved settings/leaf handling retains its established owner. Full replay resets only the existing history-derived state and preserves drafts, active runtime work and unrelated live data.

## 6. Entry and custom coverage

| Pi entry source | Neutral result | Compatibility default |
| --- | --- | --- |
| `message` | Existing normalized message, role, blocks and message facts | Current message/Thinking/tool/image behavior |
| `model_change` | Configuration/model change | Current complete readable marker and state update |
| `thinking_level_change` | Configuration/reasoning change | Current complete readable marker and state update |
| `usage` | Typed usage record, with optional validated purpose | Hidden in ordinary transcript; no fabricated cache-warming process |
| `compaction` | Context summary plus source/comparison facts | Preserve native summary presentation during compatibility migration |
| `branch_summary` | Branch context summary | Preserve native summary presentation; historical-only when no lifecycle exists |
| `custom` | Validated extension-state family or opaque custom state | Hidden ordinary transcript, including unknown custom namespaces |
| `custom_message` | Existing normalized custom message plus validated semantics | Respect `display`; keep current detached notification handling |
| `context_edit` | Typed context adjustment retaining target/replacement | Initially retain the current visible inspection fallback; a new compact default needs a separate design decision |
| `label` | Bookmark/reference metadata | Hidden; no new bookmarks feature |
| `session_info` | Session-name metadata/effect | Dock title only |
| Session header / unknown future source | Source metadata / opaque fallback | Existing header hiding / existing visible fallback |

The header is separate from the 11-entry catalog. `context_edit` currently falls through as unknown; introducing its typed meaning must not silently remove its current inspection surface.

| Custom family | Observed names | Initial handling |
| --- | --- | --- |
| Goal | `goal-state` | Validated goal facts; null goal is absence, not a running item |
| Subagent/control | `subagents:record`, `subagent_supervisor_reply` | Preserve existing observer authority; historical record/reply is not a command or a second live run owner |
| Retrieval | `web-search-results` | Validated search/fetch/reference facts where shape is known; cache keys remain opaque |
| Planning/interview | `plannotator`, `grill-me-state` | Preserve actual phase/checkpoint; an idle snapshot cannot imply active planning |
| Memory | `om.observations.recorded`, `om.reflections.recorded`, `om.observations.dropped` | Validated records/references; dropped IDs do not supply deleted content |
| Advisory/reference | `pilens:test-runner-findings`, `paseo_rewind` | Advisory or target reference; no invented test failure, rewind effect or action |

Custom state families retain the current hidden native default in the compatibility release. Visible custom messages still obey their source visibility constraint. The approved result-body proposal may promote useful validated result details and provide source-value inspection; this is not blanket promotion of custom state. New visible defaults or persistent customization remain separate product decisions. The historical 11 names are coverage cases, not an exhaustive registry; see recent evidence and approved decisions.

## 7. Lifecycle and command capability

Keep three independent facts: a persisted record, the currently observed process and a backend-validated command capability. A completed summary is neither proof that an earlier running phase was observed nor proof that another active attempt is complete.

Use current compaction/retry/settlement events and existing runtime generation ownership. Preserve cancellation/retry/terminal-failure precedence and message-owned error feedback. Keep conversation-level phase changes and entry source deduplication separate; an appended result cannot itself authorize idle commands.

A new attempt cannot display the previous attempt's summary as its current result. Relate any historical summary separately if the current design retains it. Avoid mutating historical JSON to simulate a phase. Repeated observations update one correlated process; late/stale events cannot alter a replacement runtime's row or action eligibility.

Offer actions only through existing real backend command paths, revalidated on activation. A source without a real Retry/Cancel/Continue command remains observational. Do not add a synthetic prompt to emulate an extension control or equate global Stop with a process-specific cancellation without evidence.

## 8. Compatibility and performance

- First migrate existing interpretation without changing display defaults or source bytes; then add entry completeness and typed process observations.
- Source envelope coverage/decomposition moves into Pi. Preserve conservative full-envelope fallback, independent metadata and ordinary-message metadata suppression. UI renders supplied payload parts; it does not remove wire keys itself.
- Keep tool call/result correlation and boundaries in the cached UI projector. It consumes neutral operation IDs and source references; it does not parse tool envelopes. Retain current action-chain header/grouping behavior (Q8). A result's multiple content blocks do not increase canonical operation counts.
- Pi adaptation runs once per incoming record/source revision; UI formatting/image preparation runs once per relevant content revision. Phase-only updates refresh state without rebuilding committed bodies.
- Preserve borrowed snapshot/legacy reader parity until the owning backend task completes its client migration. No deep clone-to-reducer reconstruction or additional mutable session authority.
- No Pi log, client preferences, dock schema or remote wire format migration is introduced. New derived state remains rebuildable from retained input.
- Roll back a stage through a scoped source revert and replay. Never restore an older whole-worktree snapshot over concurrent changes or rewrite user history.

## 9. Work sharing and deferred items

The live tree contains concurrent native changes. Recheck owners and hashes before native implementation. The original source audit is historical; current static findings and recent corpus statistics are linked from the approved decision record, not a frozen native acceptance baseline. Serialize overlapping domain/API/backend/message writers per checkout. Follow current published facades if ownership moves again.

Deferred: actual other-Agent protocol drivers, native runtime plugin registration, arbitrary custom-data editors, standalone inspector panels, persistent presentation preferences, comprehensive RPC command/API extraction unrelated to information ingestion and new process control commands. The approved in-body source-value disclosure is not a standalone inspector. Non-Pi constructed fixtures are seam controls only. Encountering another Pi parsing site expands the audit first; do not silently leave an in-scope leak or rewrite an unrelated state machine.

Acceptance uses Rust and GPUI TestPlatform virtual windows by default. Browser preview verification remains separate. Neither proves installed provider execution, system clipboard behavior or compositor pixels. See `implement.md` for staged gates.
