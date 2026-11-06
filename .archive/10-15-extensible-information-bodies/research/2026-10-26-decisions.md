# Information bodies: approved design decisions, 2026-10-26

Status: approved for **planning documents and the existing browser preview**. Native implementation, other Agent drivers and production acceptance remain unapproved/open. This supersedes conflicting presentation proposals in the original 2026-10-15 plan, not current production behavior.

## Authority and settled decision tree

The user confirmed Q1–Q7, Q9–Q23 and the final design summary, then authorized “开始”. **Q8 was explicitly withdrawn**: retain the current action-chain collapsed-header policy, with no aggregate outcome/warning, exceptional auto-expansion or pinning. Native source changes are outside this delivery.

| Decisions | Approved outcome |
| --- | --- |
| Q1–Q4 | Default scanning answers what happened and what resulted; inspection preserves evidence. Review old/new messages together. Revisit visibility case by case, never promote parsed hidden state automatically. Prioritize by frequency, volume, structure and misunderstanding/failure risk. |
| Q5–Q7 | Quiet, open prose and restrained local payload surfaces. Results before complete input after completion; important scope remains available. Extract only validated facts, not model-generated interpretations or keyword-inferred outcomes. |
| Q8 correction | Keep current action-chain behavior. Individual tool states remain associated with their children. A failed command is not a failed conversation. |
| Q9–Q12 | One operation/result body with ordered blocks. Readable formatting plus explicit original-source Copy. Promote useful validated details with proven coverage; opaque metadata stays inspectable. Distinguish truncated excerpts, complete output references and independent artifacts; explicit opening, no automatic reads/fetches. |
| Q13–Q16 | Compose eight content units; use bounded long-result reading, natural short height, one shared vertical viewport per result where practical. Technical content preserves lines and offers wrapping. Deduplicate/link task notifications only with verified identity and correspondence. No invented response/control actions. |
| Q17 | Octarium neutral facts are canonical; Pi is the first adapter/capability reference, not the canonical JSON format that future agents must imitate. |
| Q18–Q20 | Typed content, correlation, observations and provenance; no UI policy in domain facts. Retain source once, share references, revision-cache derived rendering. Preserve text bytes versus parsed JSON values honestly. Readable content first, formatting/highlight enhancement later with stale-reply rejection. |
| Q21–Q23 | Generic foundation → high-value source/change/execution adapters → diagnostics/retrieval/batch/notices → generic long tail. Non-Pi constructed controls prove interface independence, not real integration. Deliver documentation, reproducible evidence and the unified preview before native execution approval. |

## Public seam and in-memory representation

```text
Pi wire/history -> octarium-pi adapter ------------------+
                                                     +-> existing domain facts
future Agent -> that source's adapter ----------------+     -> API snapshots
                                                           -> ui-message projection
                                                           -> retained ui-text/ui-syntax
```

An adapter owns concrete discriminators, schema versions, aliases, coercion and outcome decoding. Public facts describe content, explicitly supported operation/parent identities, observed state and source mapping. An absent capability, identifier or outcome is unknown/absent, never a fabricated Pi equivalent. Source namespaces are not tool-call IDs; model providers and subagent observation provider IDs are not generic Agent driver IDs.

Do not create a new conversation store, dynamic plugin framework, universal event bus or `kind + Value` contract that asks consumers to decode again. Extend current owners only for a demonstrated semantic need. Opaque inspection may use JSON generically, but must not recover business state/actions. A new source type fitting an existing family changes its adapter and fixtures, not the common renderer/reducer.

The current code already uses domain types without a Pi crate dependency, but still contains semantic leakage: string stop-reason interpretation, UI tool alias/field interpretation and UI payload coverage/partial-result decoding. Source import independence alone is not the acceptance criterion.

### Preservation and memory

- Existing source text is immutable and exact, including whitespace, escapes as present in the string, fences and trailing newlines. Source Copy uses that string, not a rendered document or reconstructed report.
- `NormalizedMessage.raw/details` and history `EntryMeta.raw` currently retain parsed JSON values, **not original JSONL bytes**. A pretty JSON inspection is labeled as a value view. Do not claim original envelope key order, escape spelling or line whitespace was preserved.
- No additional always-resident full JSONL string per record is required. Keep source ownership and shared handles outside individual payload copies; derived facts carry correspondence/source references. Exact Rust allocation choices require measurement in the later implementation stage.
- Lexeme-preserving JSON formatting must not round large integers, remove duplicate keys, sort members or rewrite escapes. Never parse into lossy numeric values and serialize them as a supposedly lossless view.
- Source adaptation occurs per source revision; formatting, highlighting and image preparation reuse relevant revisions. Palette-only changes recolor scopes; token/state-only changes do not reparse committed source or redecode images.

## Content and presentation

The eight units are composable capabilities, **not eight decorated cards or a closed protocol enum**:

| Unit | Data and presentation |
| --- | --- |
| Text/report | Literal text or validated/authored Markdown intent; readable headings/lists, no forced reinterpretation of logs. |
| Source/structured | Source text plus reliable language/format hint; code/JSON highlighting, incomplete literal fallback. |
| Execution | Ordered stdout/log content and separately supported exit/outcome facts. ANSI controls must not execute; dedicated safe interpretation needs explicit evidence. |
| File change | Validated file/range/patch or diff, preserving original source and distinguishing supplied versus derived coverage. |
| Diagnostic/location | Validated findings, severity and source locations. Error words in prose are not diagnostic facts. |
| Reference/artifact | Source URLs, images, full-output references and independent documents with separate scope and availability. |
| Task/receipt | Correlated result/notification/control observations; provenance and actual capabilities, never commands inferred from persisted status. |
| Context event | Configuration, summary and context-adjustment facts; a historical record is not an observed running process. |

One tool call remains one canonical operation even with multiple output blocks. Preserve input/output identities and source order; keep images at their original position. Only validated independent sub-results gain navigation. Markdown headings, arrays named `results`, multiple commands in arguments and multiple content blocks are different boundaries.

Complete input is a secondary disclosure after results for settled operations, with important command/target scope available while running. Source JSON inspection is separate from user-facing result semantics. A useful `details` extraction requires schema fixtures and a coverage mapping that prevents silent omission or duplicate primary content. Unproven correspondence retains a conservative full-envelope fallback.

### Readability and highlighter contract

- Normal prose and Markdown wrap. Technical code/diff/log/JSON preserve lines by default with horizontal access and a per-reading-surface wrap toggle. The toggle never changes copied source.
- Short results use natural height; long results use a bounded viewport, preferably one shared vertical viewport for ordered parts. Keep keyboard focus, selection, scrollbar access and offsets across collapse, updates, locale/theme and width/rem changes. Existing action-chain grouping is not redesigned here.
- Reuse the accepted native syntax registry and selected light/dark syntax themes. Explicit language/validated target hints select grammars; unknown, pending or failed highlighting stays readable/plain. No second production highlighter registry.
- Direct Code/Json/IncompleteJson/Terminal currently lack the Markdown fence's native highlighting path. Diff grammar files in fixtures do not establish a production built-in language. Wire new direct-leaf support deliberately; don't claim it already exists.
- Incomplete or large data first displays trustworthy received text. Formatting/highlight work must be cancelable/revision-bound. An old result cannot overwrite new text or retain a stale partial after final completion. Rendering budgets may reduce enhancement, not silently discard source.
- No arbitrary percentage, duration or state from a final record. No model calls to generate summaries. Headers summarize validated fields/excerpts only.

### Visibility, duplicate notices and references

Retain current hidden defaults and protocol-mandated hiding. A valid hidden notification may update state without a transcript body. Any new visibility policy is a named per-family product change, not a side effect of adding an adapter.

Task result and notification correspondence requires validated scoped identity and coverage, not text similarity. If the same result is already present, a receipt may locate it; preserve genuinely additional child results/text. Unknown association remains separate. Newer `subagent-notify` and `subagent-incremental-child-notify` names are not covered merely because the older `subagent-notification` adapter exists. Supervisor requests need a real request-response route and complete target identity before controls can appear; steer is not automatically a supervisor response.

An output excerpt, its complete saved output and an independent report are distinct. Explicit user opening may invoke the existing eligible file/resource host in a future native implementation. Historical rendering does not read files or fetch URLs automatically. Unavailable/denied references remain distinguishable; never synthesize missing content.

## Evidence-based priority and acceptance

Use [recent statistics](recent-session-statistics.md) and its provenance, not the old 11/11 inventory as a closed list. [Current source seams](current-source-seams.md) record the bounded implementation findings; [delivery validation](design-delivery-validation.md) separates browser evidence from native open gates. Generic output handles all tools first. Source/change/execution adapters follow by frequency and useful structures; diagnostic/retrieval/batch/task schemas follow after validation. The long tail keeps inspectable fallbacks.

Native acceptance must include:

1. Pi and **explicitly constructed, not real integrated** non-Pi fixtures reach equivalent public facts and reuse presentation. Different source envelopes may remain different for identity and exact replay.
2. Absent state/correlation/capabilities remain absent, not Pi-shaped placeholders. Generic JSON inspection remains permitted while negative guards reject downstream protocol interpretation.
3. Existing-family adapter addition changes no common renderer/reducer. Source text, JSON values and source mappings retain their distinct guarantees.
4. Copy, block order, text/image ordering, JSON lexemes, diff/diagnostics, themes, wrapping, narrow/wide panels, large text, keyboard/focus, scroll restoration and reduced-motion controls are exercised.
5. Live/final/saved/repeated delivery preserves strict pairing and deduplication. Phase-only updates reuse content work. Unsupported actions dispatch zero commands. Q8 remains unchanged.

Follow-up approval replaces the old browser shell with a newly authored Quiet-only workspace at the same entry and deletes replaced M3/comparison files without archiving. See [Quiet validation](quiet-preview-validation.md).

The unified browser preview is authored neutral data, not a decoder, native highlighter, protocol fixture gate or production lifecycle test. Browser tokenizer and fixed review heights illustrate intent only. Current native tests and real producer fixtures remain execution gates.
