# Extensible information bodies with source-owned protocol adaptation

Status: **archived on user request; whole-plan acceptance remains open**. See [archive disposition](archive-note.md) for delivered slices, remaining scope and evidence limits. Original AC1–AC9 remain unchecked; archiving is not acceptance.

Pre-archive status: **native implementation in progress**, explicitly authorized by the user's subsequent “开始实现”. The [first verified native slice](native-implementation.md) implements source-owned coverage, generic result reading/highlighting and larger group/detail viewports; it does not close AC1–AC9. The [approved decisions](research/2026-10-26-decisions.md) supersede conflicting earlier presentation proposals.

## Goal

Make existing information bodies easy to redesign and new information kinds easy to add. A change that fits an existing semantic family should not require editing the common renderer, lifecycle reducer, or protocol discriminator tables in several packages.

Concrete Pi protocol parsing and adaptation remain confined to `octarium-pi`. Octarium neutral facts, not Pi JSON, are the canonical in-memory seam. Future Agent adapters translate their own protocols into those facts without inventing Pi roles, state, identities or capabilities. No other Agent driver is implemented in this delivery.

## Background and evidence

- The original preview cataloged 11 entry types and 11 observed custom types, with source inspection, presentation choices and simulated lifecycle states. The maintained [design reference](../../docs/previews/README.md) now uses fictional samples for that same design coverage; original research counts and browser receipts are not current protocol acceptance.
- The original eight-member/workspace-ui inventory is historical. Current shared Stream ownership is `octarium-ui-message`; main and child hosts are `octarium-ui-sessions` and `octarium-ui-subagents`. API snapshots already carry domain conversation/provenance; use current crate READMEs for live paths.
- Pi already owns history decoding and live adaptation: `crates/pi/src/history/entry.rs:30`, `crates/pi/src/protocol/event.rs:142`. However, some downstream code still interprets source fields and protocol-specific strings. The bounded inventory is in `research/source-audit.md`.
- Backend/API extraction has since moved owners; the [current code index](../../docs/code-index/README.md) and crate READMEs replace predecessor `.trellis` paths. This task must not introduce competing session authority.
- [Recent structural evidence](research/recent-session-statistics.md) covers 62 top-level project session files and 42 crew child files separately. Main-session identity, live streaming and actual producer-schema compatibility are not established by those counts.

## Requirements

### R1. Exclusive Pi adaptation ownership

Pi event/entry discriminators, `customType` dispatch, tool-specific wire aliases, malformed-field coercion, protocol outcome interpretation and schema-dependent payload decomposition belong to `octarium-pi`. Domain, backend/API and UI consume typed neutral facts. They may retain, compare, serialize and display original payloads generically, but must not recover semantics by interpreting Pi JSON fields.

### R2. Local changes for ordinary additions

Separate protocol adaptation from semantic presentation. An additional Pi custom type that maps to an existing semantic family requires an adapter registration and fixtures, without a new UI protocol branch. Redesigning one existing semantic family uses its presentation definition. A genuinely new semantic structure may deliberately extend the neutral contract and add a dedicated renderer.

### R3. Preserve existing product behavior during migration

Keep ordinary user/assistant content, tool Input/Output pairing, Thinking disclosure, complete readable model/level values, title updates, hidden system/custom records, diagnostics, images and source inspection. Retain existing display defaults; the prototype's localStorage choices and simulated controls are not automatically promoted to native policy. Protocol-mandated hidden content cannot be made visible by a generic presentation setting.

### R4. Complete classification and tolerant fallback

The coverage matrix must account for all 11 cataloged entry types and all 11 cataloged custom types. Each case has either validated semantics or an explicit preserved fallback. A custom namespace alone does not prove its data schema or action support. Future entries/events remain inspectable; unknown custom state keeps the existing hidden-state default. Malformed records do not block later valid records. No Pi-owned JSONL is rewritten.

### R5. Live/history consistency and source identity

Live events, appended entries, runtime history and saved history converge through shared Pi adapters and existing domain projection owners. Preserve entry identity, parent relation, append cursor, leaf replacement, generation checks, exact ordinary-message reconciliation and bounded summary/custom equivalence. A repeated delivery must not duplicate a message, activity or summary, or lose disclosure and source mapping.

### R6. Evidence-backed lifecycle and actions

Separate a persisted record from an active process and its available commands. Show only statuses supported by actual typed events or validated extension snapshots. Do not infer an earlier process from its final entry, fabricate a progress percentage, show a stale previous result as the new result, or offer Retry/Cancel/Continue without an existing eligible command path. Runtime settlement remains authoritative for command admission.

### R7. Retention, performance and accessibility

Preserve full-source Copy, selection, sparse block identity, retained panel/scroller entities, per-session disclosure, paused scrolling and width reflow. Token/state-only updates must reuse committed history formatting and prepared images. Common information structures share theme, locale, accessibility and reduced-motion behavior.

### R8. Enforced and documented extension contract

Provide a behavior-focused architecture guard against new protocol interpretation outside Pi and an extension recipe that names the two owners. Include a test fixture demonstrating a new source type mapping to an existing family without changes to the common UI renderer or reducer. Refresh affected specs only after implementation evidence supports the new contract.

### R9. Approved result readability and neutral-model design

Apply [the approved decision record](research/2026-10-26-decisions.md): ordered composable result units, result-first settled reading, useful validated details with coverage, explicit original/source-value inspection, shared syntax resources, wrap controls and bounded long-result reading. Preserve JSON lexemes and source text; do not claim parsed JSON values are original JSONL bytes. Reuse immutable source handles and revision-bound derived work. Show trustworthy text before asynchronous enhancement; stale formatting/highlighting must not replace newer content. Keep existing action-chain header/grouping policy (Q8), hidden defaults and command authority.

Native execution is now authorized, but compatibility-stage visibility and runtime command authority remain unchanged. Unknown data remains inspectable, task correspondence needs verified scoped identity, and reference opening remains explicit. Generic foundation precedes source/change/execution adapters, then diagnostic/retrieval/batch/task schemas. Constructed non-Pi fixtures prove seam independence only.

## Acceptance Criteria

- [ ] AC1 (R1): Every item in the in-scope protocol-leakage inventory has moved to `octarium-pi` or is demonstrated to be generic source handling. Domain/API dependency graphs remain independent of Pi and GPUI.
- [ ] AC2 (R2, R8): An additional fixture-only custom namespace uses an existing neutral family through Pi registration; common UI rendering and the domain lifecycle reducer are unchanged. A presentation change has one owning semantic definition.
- [ ] AC3 (R3): Existing visibility, complete model/level text, message-error, title, tool pairing, image and plain/Markdown behavior pass their retained functional controls.
- [ ] AC4 (R4): The 11-entry/11-custom matrix records real versus constructed inputs, partial/invalid fields and unknown-schema fallback. Missing/null/wrong-type inputs retain their deliberate compatibility rules.
- [ ] AC5 (R5): Full/incremental/saved/live/appended replay retains exact raw values, cursors and leaf state, with no duplicate displayed result under repeated delivery and no permissive ordinary-message match.
- [ ] AC6 (R6): Compaction/retry cases prove running, queued retry, terminal failure, abort and actual settlement where supported. Historical-only and unsupported custom phases remain passive. Unavailable actions dispatch zero commands.
- [ ] AC7 (R7): Production virtual-window input proves expand/collapse, exact Copy, retained source/display keys, paused scroll and resize behavior. Token/state-only controls prove no committed-history reformatting or repeated image decoding.
- [ ] AC8 (R1, R8): A negative architecture control rejects an injected Pi-field interpretation outside Pi; literal user text and generic JSON inspection remain allowed. Required serial Cargo gates and refreshed changed-path diagnostics have truthful receipts.

- [ ] AC9 (R9, native execution stage): Equivalent Pi and explicitly constructed non-Pi facts reuse presentation without source-field interpretation; absent capabilities remain absent. Production result bodies prove ordered composition, useful-details coverage, exact source Copy versus JSON-value inspection, lexeme-preserving JSON formatting, shared native highlighting, wrap/viewport retention and stale-enhancement rejection. Reference rendering performs no automatic I/O. Existing Q8 policy is unchanged. Browser/static receipts cannot close this criterion.

## Scope limits

- Native execution has begun after the documentation/Quiet-preview stages. Record verified slices in `native-implementation.md`; do not equate first-slice delivery with whole-plan acceptance.
- Do not implement ACP/Codex drivers, remote transport, a dynamic plugin loader, a user-facing schema editor or a second mutable conversation store.
- Do not automatically adopt all preview visibility defaults or add new product settings/persistence formats.
- Do not rewrite the existing subagent observer, composer, queue admission, close/release or runtime-lifetime state machines. Migrate protocol extraction at their affected seams while preserving their current authority and outcomes.
- Do not infer model context from arbitrary custom state, execute historical instructions, fetch external cache keys or introduce provider calls for acceptance.
- Ordinary shell/file syntax highlighting, generic JSON formatting and image-byte decoding remain presentation work; they are not Pi schema adaptation.

## Review status

The approved design is now being implemented natively in verified slices. The prototype remains a review aid, not native acceptance. Per-family visibility changes remain explicit decisions, never automatic promotion of parsed data. Q8 is unchanged. Concrete SDK compatibility is a pre-implementation source/fixture gate, because the earlier inventory was captured against Pi 1.1.0 and is not proof of today's producer behavior.

## Planning artifacts

- `design.md`: ownership, neutral contracts, convergence and compatibility.
- `implement.md`: ordered changes, command plan, gates and shared-file coordination.
- `native-implementation.md`: verified native slice, tests and explicit remaining scope.
- `research/source-audit.md`: historical 2026-10-15 source inventory and limits; refresh before native execution.
- `research/planning-validation.md`: historical planning checks; `research/design-delivery-validation.md`: current documents/preview checks and native evidence limits.
- `research/2026-10-26-decisions.md`: settled design tree and native/preview boundary.
- `research/recent-session-statistics.md` and `research/statistics-20261026/`: evidence, fixed-prefix provenance, aggregate data and recomputation scripts.
- Earlier `implement.jsonl` / `check.jsonl` references were historical and are not present in this retained directory; they are not execution authorization.
