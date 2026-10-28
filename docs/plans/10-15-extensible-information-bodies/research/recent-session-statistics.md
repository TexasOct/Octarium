# Recent session evidence: 2026-10-26

Read-only structural analysis for information-body design, not a usage vote, UI acceptance or producer-schema certification. No raw conversation, tool arguments, image bytes or external-output contents are published here. [Approved decisions](2026-10-26-decisions.md) separate facts from product choices.

## Reproducibility and corpus boundary

Frozen derived inputs live in [statistics-20261026](statistics-20261026/):

- `snapshot-manifest.json`: selected relative paths, source header identities, timestamps, fixed prefix byte lengths and SHA-256; no message bodies. Paths/identities are research provenance, not anonymized public telemetry.
- `basic-counts.json`, `statistics.json`, `deduplication.json`, `supplementary-structures.json`: full tool frequencies, sizes, structural keys, counts and limited status scalars. Tool aliases remain distinct, including case.
- `analyze.py`, `test_analyze.py`: Python 3.11+ standard-library replay and six synthetic/independent-count controls. The retained analyzer removes the original snapshot capture entrypoint, normalizes/validates Python style and separates immutable input from output. Recomputed statistics, duplicate findings and supplementary structures match the frozen JSON exactly.

Snapshot completed **2026-10-26T20:09:15.055123Z**. Each file was opened and read only to its captured size; this is not a cross-file atomic snapshot. All 104 included prefixes were hash-verified again. A changed/deleted prefix must fail recomputation rather than silently refresh the sample. Raw source data stays in the user's existing local files; the repository cannot reproduce private inputs from hashes alone.

Selection first used filenames dated October 20–26, then entry timestamps in `[2026-10-20T00:00:00Z, 2026-10-27T00:00:00Z)`. Every included header cwd matched this repository. This **misses sessions created before the window but active during it** and captures only part of October 26. The current research root was excluded; nested research runs were outside the top-level glob.

| Stratum | Files / records | Input bytes | Actual earliest / latest UTC |
| --- | --- | --- | --- |
| U: project session directory, top-level files | 62 / 10,754 | 110,721,410 | Oct 20 03:07:49.232 / Oct 26 20:09:06.484 |
| C: `.crew/artifacts/team_*/sessions/**/*.jsonl` | 42 / 2,345 | 18,852,206 | Oct 25 11:23:28.336 / Oct 26 11:16:42.435 |

U was selected from 655 filenames; 63 matched the naming window and one research root was excluded. All 42 crew files matched. There were no malformed JSON lines, non-object lines or truncated JSONL tails in this sample. This is distinct from tool-output truncation.

**U is not a proven main-session stratum.** Headers lack parent/source classification; directory placement and `minipi-*` IDs do not establish main identity. C is known crew child evidence. Do not combine them into a main/child share or overall distribution. Transcripts were not counted as a second corpus.

## Calls, content blocks and sizes

| Metric | U | C |
| --- | --- | --- |
| Tool calls / result records | 5,408 / 5,396 | 1,316 / 1,316 |
| Calls with a saved matching result | 5,396 / 5,408 (99.78%) | 1,316 / 1,316 (100%) |
| Results with >=2 content blocks | 415 / 5,396 (7.69%) | 207 / 1,316 (15.73%) |
| Results with >=2 text blocks | 401 / 5,396 (7.43%) | 201 / 1,316 (15.27%) |
| Text + image results | 14 | 6 |
| Result text bytes p50 / p90 / p95 / max | 1,676 / 8,656 / 13,150 / 57,125 | 3,651 / 25,529 / 42,538 / 51,341 |
| Result text lines p50 / p90 / p95 / max | 20 / 161 / 242 / 1,353 | 62 / 452 / 799 / 1,325 |

Result sizes sum text blocks without inserted separators; images, details and call arguments are excluded. Lines use Python `splitlines`, empty text is zero. Quantiles are nearest-rank `sorted[ceil(n*q)-1]`; bytes mean decoded text encoded as UTF-8, not tokens or envelope bytes. Full per-tool result and single-block distributions are in `statistics.json`.

Matching uses `(file, exact toolCall.id == toolResult.toolCallId)`. Missing/duplicate call or result IDs, orphan results, name mismatches and result-before-call cases were zero. The 12 U calls without results are snapshot gaps, **not inferred failure/cancellation/running status**.

### High-frequency and structurally important tools

| Tool | U calls / results | U multi-block results | C calls / results | Design relevance |
| --- | --- | --- | --- | --- |
| read | 1,752 / 1,752 | 210 (11.99%) | 505 / 505 | Source text, long reads, 14/6 text-image pairs and truncation. Not every read is a code file. |
| ctx_execute | 845 / 842 | 0 | — | Single long text; do not assume structured sub-results. |
| apply_patch | 481 / 477 | 0 | — | 462 `parsed,v` details objects; requires actual schema validation before change extraction. |
| bash | 311 / 310 | 2 | 390 / 390 | Long outputs and saved complete-output references. |
| subagent | 300 / 298 | 0 | — | 14 details key signatures, workflow/receipt/result references; not generic multi-content. |
| ctx_execute_file | 289 / 289 | 0 | — | Single text, plain/Markdown candidates; file path alone is not output semantics. |
| pi-worker | 249 / 248 | 0 | — | Text with execution metadata, not invented live lifecycle. |
| edit | 183 / 183 | 153 (83.61%) | 148 / 148 | Short multi-text receipts plus supplied diff/patch details. C multi-block 126/148. |
| Agent / team / get_subagent_result | 167 / 166; 167 / 167; 109 / 109 | 0 | — | Separate schemas and authority; do not unify by a guessed name family. |
| ctx_batch_execute | 92 / 92 | 0 | — | 71 inputs contain >=2 commands, but every result is one text block. |
| write | 62 / 62 | 50 (80.65%) | 41 / 41 | Often two short text blocks, not two semantic cards. |
| read_symbol / lens_diagnostics | 57 / 57; 54 / 54 | 0 | — | Location/finding details require schema evidence. |
| grep | — | — | 141 / 141 | Single text and limit flags. |

U has 37 distinct names, C has 10; the complete long tail is retained, not omitted from analysis. Other candidates include retrieval (`pi-worker-fetch/docs/search`, `ctx_search`), module reports, memory operations and command receipts. Frequency prioritizes coverage; low-frequency multimodal/unknown cases remain necessary controls.

**Four different boundaries:** multiple content blocks; multiple toolCall blocks in one assistant message; multiple commands inside a wrapper; partial/final/repeated delivery. U has 585/3,760 assistant call-bearing messages with >=2 calls; C has 152/695. This does not prove runtime parallel execution. `subagent.details.results` is usually empty (280/283 U records; three length-one); neither arrays nor headings prove independent canonical operations.

## Format, truncation and metadata facts

Whole-text-block heuristic shapes, **not trusted dispatch semantics**:

| Form | U / 5,797 text blocks | C / 1,520 text blocks |
| --- | --- | --- |
| Whole valid JSON object | 62 | 5 |
| Whole valid JSON array/scalar | 0 | 0 |
| Markdown marker candidate | 2,544 | 346 |
| Plain candidate | 3,191 | 1,169 |

Source code, logs and quoted documents can match Markdown markers. Valid JSON read/printed by a tool does not establish a tool-specific schema. Zero array/resource/audio/video observations mean only “not observed”. No image data was decoded for this analysis.

| Result-level fact | U / 5,396 | C / 1,316 |
| --- | --- | --- |
| Explicit truncation metadata | 19 | 39 |
| Complete-output reference metadata | 6 | 31 |
| Artifact/session reference metadata | 150 | 0 |
| `isError=true` | 305 | 64 |
| Nested nonzero exitCode | 5 | 0 |
| Explicit cancel/status cancellation | 0 | 0 |

Do not merge these counters: a nested exit code may be a child outcome; artifact references are not necessarily complete outputs. Words such as error/truncated/cancelled in source text are not reliable facts. Explicit U truncation occurs in read 14, bash 4, session_search 1; C bash 31, read 4, grep 4. Saved output targets were not opened.

Useful structures observed (keys only, not certified schemas): edit `diff,firstChangedLine,patch` (U168/C139); read truncation; diagnostics lists/coverage; symbol location ranges; retrieval verification/count fields; task run/receipt/artifact fields. Existing UI normally suppresses distinct secondary details. Promoting them is approved product scope, but adapter validation/coverage is still required.

## Entry/custom coverage and duplicate investigation

U entries: message 9,941; custom_message 324; custom 213; model_change 64; thinking_level_change 63; context_edit 37; session_info 34; compaction 16; header 62. C: message 2,141; session_info 44; model_change 42; thinking_level_change 42; custom_message 34; header 42.

Recent custom names differ from the historical 11-name inventory:

| Entry / name | U | C |
| --- | --- | --- |
| custom / crew:run-completed | 163 | 0 |
| custom / crew:run-started | 5 | 0 |
| custom / subagent_supervisor_reply | 45 | 0 |
| custom_message / subagent-notify | 116 | 0 |
| custom_message / subagent-incremental-child-notify | 112 | 0 |
| custom_message / subagent_supervisor_request | 48 | 0 |
| custom_message / subagent_control_notice | 24 | 0 |
| custom_message / pi-crew-subagent-notification | 18 | 0 |
| custom_message / subagent_steering_notice | 4 | 0 |
| custom_message / subagent-compaction-resume | 2 | 0 |
| custom_message / crew-steer | 0 | 34 |

Names alone establish no state, visibility or action. Existing `subagent-notification` support is not support for `subagent-notify`. Many old custom families were not observed, so old coverage is not revalidated by this window.

Across 2,604 U/C file pairs, no exact file/message-sequence hash equality or exact message/nonheader-record hash intersection was found. C has **11 repeated header-ID groups / 17 file pairs with different contents**; header ID alone is not a safe corpus dedup key. No cross-file tool-call/result ID repetitions were found. Embedded summaries/results with rewritten envelopes may still be logical duplicates. Consequently U/C remain separate distributions.

## Commands and limits

From repository root, with original local inputs present:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/plans/10-15-extensible-information-bodies/research/statistics-20261026/test_analyze.py
PYTHONDONTWRITEBYTECODE=1 python3 docs/plans/10-15-extensible-information-bodies/research/statistics-20261026/analyze.py analyze
```

Output defaults to a newly created private temporary directory (printed by the CLI), never the frozen evidence directory. Set `IB_STATS_OUTPUT` to a chosen separate directory to retain a predictable location. Optional `IB_STATS_TOP`, `IB_STATS_REPO`, `IB_STATS_INPUT`, `IB_STATS_OUTPUT` relocate roots/output; fixed sizes and hashes remain mandatory. The CLI intentionally cannot capture a replacement manifest. Synthetic tests can be selected individually when private source data is unavailable; the full six-test suite requires all original prefixes and must not be reported passing without them.

Actual checks in this delivery: six tests passed; analyzer exit 0; recomputed `statistics.json`, `deduplication.json`, `supplementary-structures.json` structurally equal to retained values. No raw transcripts or per-result metadata dumps were copied into the repo.

Limits: no live RPC trace, no reliable main-session ground truth, no window-before-start continuation, no actual external artifact reads, no producer execution/schema verification, no malformed real-input controls, no UI performance/accessibility/user-behavior measurements. This evidence supports design and sample selection only.
