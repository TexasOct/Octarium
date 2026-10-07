# Implementation plan

## Scope

Implement typed historical entry replay, Pi-compatible transcript visibility, compact state markers, and structured detached activity adapters for background tasks and subagents. Keep Pi session files read-only and preserve unknown payloads.

## Delivery status

Pi projection and focused verification are complete. The latest run passed `cargo fmt --check`, `cargo check`, `cargo test pi` (71 tests), `cargo test domain` (25 tests), `cargo test activity` (10 tests), and `cargo clippy --all-targets -- -D warnings`. The full `cargo test` run passed 402 of 404 tests; two independently reproducible failures remain in unrelated shell UI tests: `ui::tests::chrome_placement_tracks_visible_outer_headers` and `ui::tests::selected_center_mounts_retained_panel_without_recreating_its_scroller`. No native window or screenshot was inspected in this pass.

## Phase 1: Typed history and activity contracts

- [x] Add `src/pi/session_entry.rs` with entry metadata, known entry variants, history-batch decoding, and an unknown fallback.
- [x] Extend normalized messages with explicit visibility, custom type, and structured details.
- [x] Add `src/pi/activity.rs` with validated background-task and subagent snapshot adapters and explicit status mapping.
- [x] Export the new modules through `src/pi.rs` without exposing raw field extraction to `src/ui.rs`.
- [x] Add protocol-level fixtures for every documented session entry type, hidden and visible custom messages, unknown entries, background snapshots, and grouped subagent notifications.

Gate:

```bash
cargo fmt --check
cargo test pi
```

## Phase 2: Replay and detached activity reducer

- [x] Add typed timeline markers, current model/thinking metadata, recognized hidden metadata, and applied history-entry IDs to `ConversationState`.
- [x] Implement full and incremental history application with one deduplication and cursor policy.
- [x] Return session-level effects, including `session_info` name changes, to the app layer.
- [x] Route visible historical messages through the same normalized-message projection used by live messages.
- [x] Add detached activity upsert helpers keyed by namespaced external IDs.
- [x] Convert matching launch-tool activities into running detached items instead of prematurely succeeding them.
- [x] Apply status-list snapshots and terminal custom notifications to existing items; handle notification-before-launch and grouped subagent completion.
- [x] Preserve existing generic tool behavior when no adapter matches.
- [x] Add reducer tests for visibility, replay order, duplicate batches, full reset, background task lifecycle, subagent lifecycle, and unknown recovery.

Gate:

```bash
cargo test domain
cargo test activity
```

## Phase 3: App integration and rendering

- [x] Replace the UI-local raw `get_entries` switch with history-batch decoding and domain replay.
- [x] Use replay effects to update the owning catalog session name.
- [x] Route live completed messages through visibility and activity notification projection before adding transcript content.
- [x] Render model and thinking-level changes as compact timeline markers.
- [x] Render detached terminal notifications as compact purpose-built markers without raw XML content.
- [x] Label unknown fallbacks with their raw `type` when available.
- [x] Expand activity-shelf rows to show detached kind, name, stable ID, state, and collapsible structured details.
- [x] Show latest model and thinking level in the conversation header without changing model controls.

Gate:

```bash
cargo fmt --check
cargo check
```

## Phase 4: Regression and acceptance verification

- [x] Add a realistic `get_entries` response fixture matching the reported startup sequence.
- [x] Verify documented metadata entries do not produce unknown rows.
- [x] Verify system checkpoints and `display: false` custom messages remain hidden while later visible messages stay ordered.
- [x] Verify model and thinking changes produce compact markers and latest header state.
- [x] Verify background-task launch, status refresh, and terminal notification update one item by task ID.
- [x] Verify detached Agent launch and individual/grouped notifications update one item per agent ID.
- [x] Verify malformed adapter payloads fall back without losing later events.
- [ ] Launch the native application against an existing session and inspect the transcript and activity shelf if the environment supports window capture.

This historical optional shelf inspection was not run in the original pass. The user later requested hiding the shelf under Session Stream R12/AC10. Current presentation and its native acceptance belong to that task; this child's PRD does not impose a separate native completion gate. Preserve the unchecked historical step rather than recording an inspection that did not occur.

Full gate:

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets -- -D warnings
```

The earlier pass reported no changed-file LSP findings. This pass verified the new `src/domain.rs` test with `cargo check`, focused tests, and strict Clippy; LSP diagnostics were not available through this agent's tools.

## Phase 5: Extension notification severity refinement

- [x] Add typed extension notification severity with `Info`, `Warning`, `Error`, and preserved unknown values.
- [x] Preserve severity through `PiEvent::ExtensionNotification` and a dedicated `TimelineItem::Notification` variant.
- [x] Stop projecting extension notifications into `TimelineItem::Diagnostic` strings.
- [x] Remove ordinary extension notifications from the global application-error banner path.
- [x] Add compact info, warning, error, and unknown notification render states.
- [x] Keep malformed records, command failures, extension errors, stderr failures, and explicit diagnostics on the existing error path.
- [x] Add protocol/domain/rendering tests for info, warning, error, missing/default info, and unknown severity.
- [x] Run task-file formatter, `cargo check`, production-path static checks, independent review, and LSP diagnostics. Focused test execution is externally blocked by concurrent file-editor test compilation errors.

Rollback point: the notification variant and renderer can be removed without affecting history replay, detached activities, session persistence, or Pi JSONL.

Verification evidence:

- Independent Trellis review: PASS.
- Task-file `rustfmt --check`: passed.
- `cargo check`: passed.
- LSP diagnostics for protocol, domain, UI, and theme files: zero warnings or errors.
- Production notification path has zero Clippy findings; whole-target Clippy is currently blocked by unrelated file-editor dead-code findings.
- Notification-focused tests are present but cannot link while concurrent file-editor tests fail to compile.

## Follow-up reducer review

An independent pass found three ordering/error cases in `src/domain.rs` and added focused regressions:

- A repeated older incremental page no longer moves `last_entry_id` backward; the response still replaces `leafId`.
- A delayed launch or status snapshot no longer reopens terminal detached work or replaces its terminal details. The launch call ID is still retained as provenance when it arrives later.
- An errored tool result with structured details remains a failed generic tool call instead of creating a running detached activity.

`rustfmt --check --edition 2024 src/domain.rs` and `git diff --check -- src/domain.rs` passed. This pass did not run Cargo commands to avoid contention in the shared checkout. The new tests, full suite, strict Clippy, and native-window inspection remain unverified for these follow-up edits. Earlier validation claims above apply to their respective earlier runs only.

### Completion review, 2026-10-04

The later R27/R28 gate 09 log explicitly passes all three follow-up regressions. Twelve current protocol/domain/activity source and test files match that run's before/after fingerprints and frozen manifest. Its full run passed 613 library and 12 architecture tests; all eleven recorded gates, including format/check/strict Clippy, passed. This closes the automated follow-up gap above. Native inspection was not repeated, and the later Session Stream visual acceptance remains separate. See `research/completion-review.md` for exact records, test identities, fingerprints and the accepted shelf decision.

## Risk controls

- Do not parse background notification XML or human-readable tool-result text.
- Do not key detached work only by tool-call ID.
- Do not mark a detached run completed when only its launch tool completed.
- Do not move session-entry field extraction into render methods.
- Do not silently drop unknown entry types or invalid adapter payloads.
- Do not clear drafts, queues, dialogs, or unrelated live state during a history resync.
- Do not write Pi session JSONL or introduce a persistence migration.

## Rollback points

- History decoding can land with tests before app integration.
- Activity adapters can be disabled independently while retaining generic tool behavior.
- Timeline markers and shelf rendering consume typed state and can revert without changing Pi or GUI data.
