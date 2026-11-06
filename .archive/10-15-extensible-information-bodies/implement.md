# Implementation and design-delivery plan

Status: **archived on user request; remaining S0–S5 work and AC1–AC9 are not closed**. See [archive disposition](archive-note.md). The checklists below retain their original evidence/state; the later [Thinking / standalone compact delivery](research/compaction-visual-design.md) supersedes only conflicting earlier compact grouping/display proposals.

Pre-archive authorization: **documentation + existing unified browser preview authorized** on 2026-10-26 after the full design interview. The follow-up explicitly requires a new Quiet shell and removal (not archiving) of replaced previews; the sole entry remains `docs/previews/index.html`. The user subsequently authorized native execution with “开始实现”; the first slice is delivered in [native-implementation.md](native-implementation.md). PRD AC1–AC9 remain open. See [approved decisions](research/2026-10-26-decisions.md), [design](design.md) and [recent evidence](research/recent-session-statistics.md).

## Current stage D: documents, evidence and preview

This completed stage's write scope was the plan directory and `docs/previews/`, without native Rust, dependencies, persisted preferences, JSONL or runtime state changes. Existing dirty native work belongs to other work and must not be reverted.

- [x] Refresh owner paths: `crates/ui-message` owns shared presentation; main/child hosts are `ui-sessions`/`ui-subagents`. Keep older source audit explicitly historical.
- [x] Record Q1–Q23 approvals, the Q8 correction, canonical neutral facts, exact text versus JSON-value guarantees, source reuse and revision-bound enhancement.
- [x] Retain fixed-prefix provenance, aggregate statistics and a replay script without raw session copies. Verify six controls and exact aggregate recomputation.
- [x] Add authored neutral fixtures to the existing workspace, covering ordered short multi-output, source, JSON, diff, long logs, diagnostics, text/images, truncated/full-output/artifact references and known/unknown task correspondence. Label constructed content and separate illustrative tokenizer from native syntax engine.
- [x] Verify JavaScript syntax, browser keyboard/pointer/Copy, source/format toggles, wrap, theme, narrow/wide panels, bounded viewport, source order, safe text rendering, dialogs/focus and hidden defaults. Research controls are in [design-delivery-validation.md](research/design-delivery-validation.md). Active browser evidence is in [quiet-preview-validation.md](research/quiet-preview-validation.md): the old shell was deleted, the new Quiet entry independently checked. Native ACs remain open.

Do not create a type catalogue, second workspace, competing renderer for production, automatic file fetch, real response controls or new action-chain outcome summary. Review sizes are provisional, not production constants. Native Q8 behavior remains unchanged; the new browser's authored action chain demonstrates the collapsed-header rule but is not a native reducer regression proof.

## Native delivery: one coherent task, serial stages

Execution is now approved. Partial stage progress and actual receipts are recorded in `native-implementation.md`; unchecked items below are not implicitly complete. Adapter/model changes precede consumers; keep one writer per checkout and serialize Cargo. Separate child tasks only when there is an independently useful deliverable, not one per file.

### S0. Refresh installed producer, owners and baseline

First-slice evidence: current owners and dirty-tree context refreshed; core/message baselines passed. Managed Pi 1.4.0 published types are pinned for source inspection, but actual application-selected runtime remains unknown. Keep the broader producer/entry/custom gate open; see `native-implementation.md`.

- [ ] Re-read current contracts/manifests/READMEs and dirty-tree ownership. Do not use old `workspace-ui` paths or historical package counts.
- [ ] Refresh protocol leakage inventory against current source; no source hash in the old audit freezes today's baseline.
- [ ] Pin the actual selected Pi producer/version and current entry, appended-delivery, custom/tool and lifecycle fixtures. Prior 1.1.0 cases, header names and recent structural counts do not establish schema compatibility. No model/provider request is needed just to inspect source/fixtures.
- [ ] Identify native baseline failures separately. Coordinate shared domain/API/backend/message files; preserve active work. Use a separate target/worktree only with verified input and writer isolation.

Gate: current owners, source/fixture compatibility and baseline receipts exist. New product scope returns to approval.

### S1. Neutral facts and source-owned adaptation

First-slice progress: `PayloadCoverage` and Pi envelope decomposition moved; live/saved and constructed neutral-source controls pass. Outcome/usage/title/echo, tool-purpose/summary, terminal/partial/execution interpretation still remains and is not implied complete.

Owners: `crates/domain/src/session/{message,event,history,conversation,projection,catalog,provenance}.rs`; `crates/pi/src/{protocol,history,activity}` and Pi integration tests. Use current facades before selecting exact children.

- [ ] Extend existing typed content/correlation/observation/provenance only for demonstrated needs; no second mutable conversation model or `kind + Value` decoder contract.
- [ ] Move stop/outcome, usage, title eligibility, echo shape, unknown-delta index/label, direct execution identity, malformed observation effects and wrapper-equivalence eligibility into Pi as applicable to the refreshed inventory.
- [ ] Prepare tool purpose/target, terminal facts, validated details and payload coverage in the source adapter; no UI tool alias/JSON field sniffing.
- [ ] Separate source-scoped record/call identities from model provider and subagent observer provider identities. Unknown/absent capabilities must remain unknown/absent.
- [ ] Preserve raw JSON values and immutable exact source strings with shared references and correspondence. Do not add an always-resident second full JSONL representation merely to support inspection.
- [ ] Route saved/live/start/end/appended shapes through shared adapters; preserve sparse indexes, strict ordinary-source equality, explicitly eligible wrapper equivalence and authoritative final replacement.
- [ ] Add a constructed non-Pi control reaching equivalent neutral facts without importing Pi. Label it a seam test, not an integrated driver. Source-specific unknown data remains opaque.

Gate: AC1 domain-side, source retention and live/history tests pass. Same-family additions do not change reducer semantics. No visual policy migration is mixed into source normalization.

### S2. Backend/API and existing presentation migration

Owners: current backend runtime/prompt/history facades, API snapshots, `crates/ui-message/src/{input,projection,content,document,information,tool_summary,groups}.rs`, plus main/child host adapters and their tests.

- [ ] Consume normalized echo/title/outcome facts without broadening prompt reconciliation or losing queue/image ownership. Runtime receipts/generations/settlement still own admission.
- [ ] Keep current borrowed transcript, SourceKey/DisplayKey handoff, strict call/result pairing, hidden boundaries, caches and sparse final mapping. No clone-to-reducer rebuild.
- [ ] Create focused semantic presentation definitions independent of source names; keep dedicated child tree/gallery where useful.
- [ ] Separate disclosure capability from tool kind while preserving existing initial defaults in the compatibility step. Preserve current action-chain headers/counts/grouping (Q8).
- [ ] Move schema-dependent metadata/partial-output decomposition upstream. Prove full-envelope ownership and separate details coverage; don't drop unknown metadata or duplicate primary payload.

Gate: existing AC1/AC3/AC7 controls pass without committed-history reformatting/image decoding on state/token-only updates. Current native behavior remains intact before approved presentation changes are enabled.

### S3. Result readability and generic foundation

First-slice progress: settled Output-first/Input disclosure, closed opaque tool-source inspection, lexeme JSON/original/wrap controls, shared readonly syntax and larger 616/504 window-bounded reading regions are implemented. Main/child UI regressions, remeasure/remount/revision/Copy controls passed. Dedicated structured schemas, async formatting budgets and artifact route acceptance remain open; the checklist below retains full-stage scope.

- [ ] One operation/result body, ordered parts, image position and per-part source Copy; result-first settled layout with complete input secondary and important running scope available.
- [ ] Direct code/JSON/incomplete JSON leaves reuse native readonly syntax resources and chosen light/dark themes. Explicit language/validated target selects syntax; unknown/pending/failure remains readable.
- [ ] JSON formatting preserves numeric/string lexemes, duplicate keys, member order and values. Generic parsed-Value inspection is labeled honestly. Test integers beyond JavaScript-safe range, escape spelling, CRLF/tabs/trailing newlines and incomplete input.
- [ ] Code/diff/log/JSON preserve lines with horizontal access and wrap control. No inferred Markdown semantics for logs. Safe terminal handling does not execute escape controls.
- [ ] Short bodies natural height, long bodies bounded; avoid a vertical viewport per content block. Test nested action-chain/result scroll handoff, focus, Copy, anchor restoration and rem/width invalidation before choosing final thresholds.
- [ ] Source reuse, revision-keyed/cancelable formatting/highlight, stale-reply rejection and readable-first enhancement. Final output removes stale temporary content. Degradation reduces enhancement, not retained source.
- [ ] Explicit full-output/artifact opening uses existing authorized resource/file routes. Historical rendering does not read/fetch references. Availability/permission failure remains visible inside the result.

Gate: Q9–Q15 source/format/scroll/theme behaviors pass in production virtual windows. Browser demonstrations do not substitute for these tests.

### S4. Validated structured adapters and complete ingestion

Order: frequent source/change/execution → diagnostics/retrieval/batch/task → generic long tail.

- [ ] Validate current read/edit/apply_patch/execution schemas before extracting ranges/diff/terminal facts. Two content blocks do not automatically mean independent results.
- [ ] Validate diagnostic/location and reference schemas; preserve coverage and distinct metadata. Keys, Markdown headings and error words are not schema evidence.
- [ ] Batch child navigation only for proven child identity/correspondence; single returned text remains one content result when decomposition is unproven.
- [ ] Refresh recent custom matrix (including newer subagent/crew notices) separately from historical 11-name coverage. A namespace is not a closed enum or proof of structure/action support.
- [ ] Task result/notification links require scoped identity and exact/validated coverage. Preserve additional content and uncertain association; no similarity-based deletion or double activity authority.
- [ ] Supervisor requests remain observational unless a real request-response capability is validated. Existing steer cannot silently stand in for reply.
- [ ] Add context_edit/appended entry cases only against pinned fixtures. Hidden records still advance cursor; repeated history/appended/live delivery retains parent/leaf/generation and avoids duplicate results.
- [ ] Demonstrate a fixture-only new source namespace mapping to an existing family with no renderer/reducer edits. Unknown/malformed inputs preserve deliberate compatibility fallback.

Gate: AC2/AC4/AC5 and structured coverage tests pass. Per-family visibility changes, if any, are explicitly recorded; current hidden defaults are not changed by parsing success.

### S5. Lifecycle, regression and extension documentation

- [ ] Keep persisted record, observed process and current backend capability separate. Preserve retry/abort/terminal failure/settlement precedence and replacement-generation rejection.
- [ ] No old summary presented as a new attempt's result, invented progress/duration, synthetic prompts for controls or actions without eligible commands. Unsupported actions dispatch zero commands.
- [ ] Add behavior-focused negative controls rejecting downstream protocol interpretation while allowing literal user text, generic JSON inspection and opaque source labels.
- [ ] Document adapter and presentation extension owners, exact source/value guarantees, cache invalidation and unknown/capability fallbacks. Refresh accepted contracts only after implementation evidence.
- [ ] Review original AC1–AC8, new AC9 and Q17–Q22 controls against actual receipts. Leave native/provider/OS limits open rather than promoting compilation or browser screenshots.

## Validation commands for later execution

These are **planned native commands, not run for this design delivery**. Reconfirm targets at S0, scope packages first, preserve complete exits/logs, serialize with one target owner. Never report zero selected tests as coverage.

```sh
cargo metadata --locked --offline --no-deps --format-version 1
cargo tree -p octarium-domain -e normal,build,dev --locked --offline
cargo tree -p octarium-api -e normal,build,dev --locked --offline
cargo check -p octarium-domain -p octarium-pi -p octarium-api -p octarium-backend --all-targets --locked --offline -j1
cargo test -p octarium-domain -p octarium-pi -p octarium-api -p octarium-backend --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p octarium-ui-message --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p octarium-ui-framework --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
```

Follow `ui-sessions`, `ui-subagents`, `ui-text` and `ui-syntax` READMEs for affected host/leaf filters. Refresh changed-path diagnostics. Default native behavioral acceptance uses Rust/GPUI TestPlatform; no actual provider or desktop launch is implied. Python here analyzes research data only, not native UI acceptance.

## Rollback

Revert only this stage's scoped source changes; never restore a whole dirty checkout or rewrite user history. The user explicitly authorized deleting replaced browser previews without archiving. Do not restore old M3/comparison pages as a compatibility layer; scoped changes remain reviewable in the working diff. There is no preference, Dock, protocol or provider dependency migration in this delivery.
