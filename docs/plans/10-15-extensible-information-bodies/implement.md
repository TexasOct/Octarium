# Implementation plan

Status: planning. Do not run `task.py start`, dispatch implementation or edit product code until this plan is reviewed for execution.

## Delivery shape

One coherent task with serial stages: the adapter and neutral contract must land before downstream consumers stop parsing their source. Separate child tasks are unnecessary until a later stage becomes an independently scoped product feature. Preserve each stage's compatibility receipts; a passing stage does not close all task acceptance.

## S0. Refresh evidence and coordinate shared ownership

- [ ] Re-read PRD/design, current manifests and applicable specs. Confirm current task, branch, dirty source and retained index without changing them.
- [ ] Compare `research/source-audit.md` with the live tree. Stream is currently under `crates/minipi-workspace-ui`; follow any subsequently accepted extraction.
- [ ] Coordinate overlapping domain/API/backend/Stream files with `10-04-extract-backend-capabilities`. Do not restart, replace or mark that task complete.
- [ ] Pin actual installed Pi source/producer fixtures and version for entries, appended delivery and lifecycle; distinguish these from the earlier 1.1.0 inventory and constructed fixtures. No model/provider request is required.
- [ ] Capture baseline functional failures before modifications. Preserve them separately from later scoped results. Use an isolated worktree and distinct Cargo target when implementation isolation is needed.

Gate: a refreshed owner/consumer inventory and compatible producer fixtures exist. Any product scope change returns to planning; technical source refresh alone must not change visibility defaults.

## S1. Neutral facts and existing Pi adaptation

Expected owners:

- `crates/minipi-domain/src/session/{message,event,history,conversation,projection,catalog}.rs`, and focused `information.rs`/children if needed.
- `crates/minipi-pi/src/protocol/{message,decode,delta,event,content}.rs`, `protocol/event/schema.rs`, `history/{wire,entry}.rs`, `activity.rs` and focused adapter children.
- Existing Pi/domain integration tests in `crates/minipi-pi/tests/domain_projection.rs`.

Checklist:

- [ ] Add the smallest typed semantic facts required by the inventoried consumers, using current domain owners and Pi-to-domain dependency direction.
- [ ] Move usage extraction, stop/outcome strings, title wire-shape eligibility, unknown-delta index, unknown source labels, direct-bash identity, malformed-widget effect selection and wrapped-message equivalence eligibility to Pi.
- [ ] Prepare terminal metadata, validated tool summary facts/targets and conservative payload coverage in Pi. Keep display truncation, syntax choice and GPUI/image preparation downstream.
- [ ] Keep raw values and malformed-field compatibility; ordinary exact reconciliation must not become permissive semantic matching.
- [ ] Adapt both message start/end and history paths through the same helpers. Preserve streaming sparse indexes and actual completion handoff.
- [ ] Move wire fixtures out of pure domain tests when needed. Domain tests should exercise neutral inputs without importing Pi in dev dependencies.

Gate: AC1's domain-side items and source-level neutral model tests pass; Pi integration proves live/history parity and retained raw values. No visual redesign or visibility change is mixed into this stage.

## S2. Backend/API consumption and common presentation

Expected owners:

- `crates/minipi-backend/src/sessions/runtime/host.rs` and affected retained resource/service consumers.
- `crates/minipi-backend/src/backend/session_projection.rs` and corresponding legacy `crates/minipi-workspace-ui/src/ui/sessions/controller/` ingestion paths.
- `crates/minipi-api/src/snapshots.rs` only where necessary to expose existing domain facts/capability observations.
- `crates/minipi-workspace-ui/src/ui/sessions/{resource/read.rs,panel/presentation.rs,panel/content.rs,panel/tool_summary.rs,panel/information.rs,panel/information/sections.rs,panel/rows.rs}`.

Checklist:

- [ ] Consume validated echo/title/metadata facts rather than raw `role`/`content`/`mimeType`/`command`/`exitCode` fields. Retain actual prompt-image ownership and matching order.
- [ ] For touched history/state ingestion, put source request encoding and reply field decoding behind existing/new Pi typed helpers. Backend retains receipt, generation, deadline, quarantine and retry admission. Do not duplicate the active backend task's broader RPC client migration.
- [ ] Introduce focused semantic presentation definitions inside the current workspace UI owner. Keep Pi/custom discriminator values out of their dispatch keys.
- [ ] Separate disclosure capability from tool classification, preserving existing direct/collapsed defaults and keyboard behavior.
- [ ] Migrate schema-dependent `content::metadata`/`block_metadata`, marker raw fallback and tool-family detection (including source-read output classification) to supplied Pi facts; retain generic JSON/text rendering, image decoding and syntax/layout selection.
- [ ] Preserve exact full content and conservative additional-envelope behavior, duplicate-ID operation boundaries and complete model/level text.
- [ ] Retain `TranscriptRead` snapshot/legacy borrowing parity, existing SourceKey/DisplayKey handoff, caches and revision accounting.

Gate: AC1's backend/UI items, AC3 and existing relevant AC7 controls pass. No repeated committed-history formatting on stable/token/state-only updates. Production commands remain owned by the established service/controller path.

## S3. Complete entry ingestion and custom adapters

- [ ] Add missing entry wire types, including `context_edit`, with tolerant known-field parsing and complete raw fallback.
- [ ] Introduce verified appended-entry event handling through the same entry adapter as `get_entries` and saved history. Unsupported producer versions retain unknown handling.
- [ ] Map all 11 entry cases and 11 custom cases from the design matrix, using validated family semantics or an explicitly recorded unsupported-shape fallback.
- [ ] Keep custom namespaces open. Reuse current subagent observation and detached-activity adapters; historical custom records must not create a second current run owner.
- [ ] Preserve current native defaults. Typed `context_edit` keeps an inspectable presentation matching its existing fallback visibility; hidden custom/usage/label/name metadata remains hidden.
- [ ] Exercise repeated appended/history delivery, full reload, cursor recovery, missing IDs, changed leaf and exact/eligible-wrapper reconciliation without duplicate output.
- [ ] Add one synthetic new custom namespace mapped to an existing family through Pi registration alone, proving no common UI/reducer change is required.

Gate: AC2/AC4/AC5 pass with a named case matrix. Real history examples and synthetic protocol/extension fixtures are labeled separately.

## S4. Typed process observation and honest actions

- [ ] Project actual compaction/retry states through existing activity and settlement owners; retain attempt/generation correlation and stale-event rejection.
- [ ] Keep records, process states and current command eligibility separate. Start/retry never reuses a prior summary as a newly completed result.
- [ ] Reuse generic semantic state rendering and reduced-motion behavior for supported information families.
- [ ] Expose only actions whose current backend commands already support the intended operation and identity. Missing capability means no active control and zero dispatch.
- [ ] Keep usage/cache-warming, branch summaries and custom phases passive when no verified lifecycle source exists; preview simulations stay labeled simulations.

Gate: AC6 passes, including cancellation/retry/failure precedence, actual AgentSettled admission, no stale summary, foreign-generation events and no unsupported command dispatch. Do not invent new extension controls to make a preview button work.

## S5. Focused regression, extension documentation and final review

- [ ] Update the existing preview's design definitions/notes only if needed to document the semantic families; do not create a competing page or runtime decoder. Back up ignored preview inputs before editing.
- [ ] Add an extension recipe and deliberate fallback/coverage matrix next to the owning contracts. Update accepted specs only to claims established by actual receipts.
- [ ] Add an architecture regression with a rejecting negative control for source-field interpretation outside Pi; distinguish generic JSON inspection, source labels, comments, fixture strings and test code.
- [ ] Run appropriate full package/workspace gates once after the final product change. Broaden/repeat only when new changes/failures justify it.
- [ ] Review every PRD AC against original logs/source revision and record native/SDK/provider/remote limitations honestly.

Gate: AC1-AC8 are verified or explicitly left open; do not archive the task based only on planning validation, focused compilation or browser screenshots.

## Validation commands for execution

These commands are planned, not executed as part of this planning delivery. Run Cargo serially with one checkout/target owner and retain complete logs/exits. Check current test target names after S0; do not report a zero-test filter as coverage.

```sh
cargo metadata --locked --offline --no-deps --format-version 1
cargo tree -p minipi-domain -e normal,build,dev --locked --offline
cargo tree -p minipi-api -e normal,build,dev --locked --offline
cargo check -p minipi-domain -p minipi-pi -p minipi-api -p minipi-backend --all-targets --locked --offline -j1
cargo test -p minipi-domain -p minipi-pi -p minipi-api -p minipi-backend --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-workspace-ui --lib --locked --offline -j1 -- --test-threads=1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
```

Probe changed Rust paths with active LSP diagnostics where the analyzer supports the actual Cargo workspace. Report unavailable/stale diagnostics separately from clean results. Rust virtual-window tests use stock Root, actual painted pointer/keyboard/wheel controls and TestPlatform clipboard. Do not launch desktop windows or use Python acceptance drivers by default. Use the existing browser verification only for changed HTML preview behavior.

## Regression priorities

| Concern | Required behavior |
| --- | --- |
| Message outcome | Explicit abort takes precedence; empty/partial provider failures stay visible after settlement and reopening |
| Source handling | Original whitespace/punctuation/JSON and distinct metadata retained; no silent omission or repeated full envelope |
| Live/history | Hidden entries advance cursor; repeated entry/result produces no duplicate; full reload preserves unrelated live state |
| Tool grouping | Exact nonempty IDs, source order, duplicate/boundary rejection, original Input/Output mapping |
| Retention | Real expansion/Copy and wheel pause survive inactive tab updates, locale/theme and width changes |
| Performance | Stable/token/state-only paths do not reformat committed history, rematch all tools or decode existing images |
| Actions | Observation alone authorizes nothing; unavailable/stale/foreign actions dispatch zero commands |
| Extension locality | Existing-family custom adapter addition does not change core reducer or renderer |

## Rollback and scope controls

Keep stages source-compatible with their consumers; land schema/model and adapter migrations together when compilation requires it. A failed gate stops progression. Revert only this stage's changes, not concurrent source/index work. No session JSONL, metadata schema, provider dependency upgrade, broad API rewrite or speculative UI redesign belongs in rollback or opportunistic cleanup.
