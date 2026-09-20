# Follow-up internationalization implementation plan

## Purpose

This file is the implementation handoff produced by the design task. The
current task does not modify product code. Use this plan only after creating and
approving a separate Trellis implementation task.

## Preconditions

- The internationalization design task has passed review.
- A separate implementation task exists and the user has approved its latest
  planning summary.
- Run `task.py start` for that implementation task only after its approval.
- Load the curated context in `implement.jsonl` and the task PRD/design before
  editing product code.
- Preserve all unrelated uncommitted files in the current worktree.

## Ordered checklist

### 1. Establish the i18n core

- [ ] Add direct dependencies on `fluent-bundle 0.16.0`, `unic-langid 0.9.6`,
  `sys-locale 0.3.2`, and `jiff 0.2.35` with Jiff's default features.
- [ ] Add `src/i18n.rs` and register it from `src/main.rs`.
- [ ] Define `SupportedLocale`, deterministic locale resolution, `MessageId`,
  `UiText`, `UiValue`, catalog loading, fallback, and diagnostics.
- [ ] Add embedded `locales/en-US.ftl` and `locales/zh-CN.ftl` resources.
- [ ] Add i18n unit tests before migrating UI call sites.
- [ ] Record the release-build size before and after adding Jiff so the timezone
  correctness trade-off remains visible.

Checkpoint: both catalogs parse, every declared message identifier resolves,
fallback tests pass, and no application view has changed yet.

### 2. Add backward-compatible preference persistence

- [ ] Add `locale_override: Option<String>` to top-level `UiMetadata` with a
  serde default.
- [ ] Keep metadata version 1 and ignore unsupported values during resolution.
- [ ] Extend persistence tests for old files, unknown values, round-trip, and
  Pi session isolation.
- [ ] Resolve the startup locale before constructing `AppView` i18n state.

Checkpoint: old metadata keeps every existing preference, an explicit locale
survives restart, and no Pi JSONL fixture changes.

### 3. Separate semantic and verbatim display text

- [ ] Replace application-authored stored strings with delayed `UiText` or
  typed diagnostic variants.
- [ ] Move `RuntimeState::label`, phase labels, activity labels, standard role
  labels, archive errors, timeout diagnostics, and built-in activity names to
  presentation adapters.
- [ ] Keep extension text, Pi text, tool data, paths, file content, stderr, raw
  JSON, and operating-system details in verbatim variants.
- [ ] Preserve source errors as arguments when adding localized wrappers.
- [ ] Localize appearance and theme-preset display labels without changing
  registry names, theme JSON, or persisted identifiers.
- [ ] Keep `NormalizedMessage::plain_text` unused until it formats through the
  same catalog boundary, or migrate it with dedicated preservation tests.

Checkpoint: domain and protocol tests prove external values are unchanged and
application labels are no longer stored as finalized English strings.

### 4. Migrate the application surface by region

- [ ] Compare compiled Rust source hashes with `research/source-snapshot.md`.
  If any hash changed, re-scan before migration, update
  `research/string-inventory.md` and
  `research/string-inventory-addendum.md`, regenerate the totals in
  `research/string-inventory-summary.md`, and record the new baseline in
  `research/source-snapshot.md`.
- [ ] Work through every application-owned or mixed inventory row and record
  its concrete `MessageId`, FTL key, arguments, and test.
- [ ] Migrate setup placeholders and recovery banners.
- [ ] Migrate session sidebar headings, actions, state labels, empty states,
  relative times, and tooltips.
- [ ] Migrate activity status, queue counts, phase labels, and activity states.
- [ ] Migrate extension request chrome while preserving extension-provided
  title, message, options, placeholder, and prefill.
- [ ] Migrate composer controls and cached application placeholders.
- [ ] Migrate message role and content-block chrome while preserving all Pi and
  tool payloads.
- [ ] Migrate workspace controls, preview states, byte sizes, and timestamps.
- [ ] Migrate global banners and notification actions.
- [ ] Add the localized window title and migrate appearance/theme display
  labels while preserving registry identifiers.
- [ ] Migrate built-in background-task and subagent labels while preserving all
  extension-supplied activity and history values.

Checkpoint: a source inventory review accounts for every application-owned
literal and every intentionally verbatim value.

### 5. Add language selection and live switching

- [ ] Add a compact top toolbar with a globe-icon language menu above the
  existing three-panel layout.
- [ ] Add `System default`, `English (United States)`, and `简体中文` menu rows
  with a checkmark on the selected preference.
- [ ] Clear `locale_override` and re-resolve current OS preferences when the
  user chooses `System default`.
- [ ] Update only `AppView` locale state and top-level UI metadata.
- [ ] Refresh cached application placeholders through input setter APIs.
- [ ] Store one `ScrollHandle` in `AppView`, bind it to the conversation pane
  with `track_scroll` and `vertical_scrollbar`, and keep it across locale
  changes.
- [ ] Call `cx.notify()` without reconstructing `AppView` or touching
  `RuntimeSupervisor`.
- [ ] Add a transition test that verifies session, draft, selection, workspace,
  expanded state, runtime identity, and legal scroll offset survive the switch.

Checkpoint: switching language updates the full open window while active Pi
work and transient GUI state continue unchanged.

### 6. Complete formatting and resilience checks

- [ ] Route relative time, absolute timestamps, plural counts, byte sizes, and
  durations through `I18n`.
- [ ] Add boundary fixtures at 9/10/59/60 seconds, 59/60 minutes, 23/24 hours,
  6/7 days, and equivalent future values.
- [ ] Add byte fixtures at 1,023/1,024 bytes, 1 MiB, 1 GiB, rounding boundaries,
  1,279/1,280 half-up behavior, trailing-zero removal, and `u64::MAX`.
- [ ] Verify `%m/%d/%Y, %-I:%M %p` and `%Y/%m/%d %H:%M` output, including
  `09/21/2026, 4:30 PM (UTC)` and `2026/09/21 16:30（UTC）` fallback examples.
- [ ] Verify countdown rounding never displays zero before expiry.
- [ ] Verify English plural selection and natural Chinese output.
- [ ] Test malformed active resources, missing keys, unsupported locales, and
  persistence failures.
- [ ] Confirm diagnostics do not include conversation or file content.
- [ ] Manually inspect both locales at narrow and normal window widths for
  overlap, clipping, and inappropriate truncation.

## Validation commands

Run from the repository root:

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets -- -D warnings
```

Also run a focused inventory search during implementation:

```bash
rg -n '"[^"\\n]*[A-Za-z][^"\\n]*"' src/app.rs src/domain.rs src/persistence.rs src/pi src/workspace.rs
```

Review each match rather than treating the search as an automatic failure.
Identifiers, protocol tokens, commands, tests, and external fallback values are
expected to remain in English or verbatim form.

## Manual verification

1. Start with no locale preference under English, Simplified Chinese,
   Traditional Chinese, and unsupported operating-system locales.
2. Switch locale while an assistant response is streaming and confirm the Pi
   process and stream continue.
3. Switch locale with a draft, scrolled conversation, expanded tool block,
   selected file, and pending extension request; confirm all state remains.
   Confirm the conversation keeps its pixel offset or legally clamps when the
   translated layout is shorter.
4. Restart after each explicit selection and confirm it overrides the operating
   system locale. Then choose `System default`, restart, and confirm the current
   operating-system locale is resolved again.
5. Trigger missing workspace, unreadable file, failed metadata save, crashed Pi
   runtime, unknown event, and extension timeout paths in both locales.
6. Confirm external titles, messages, tool output, paths, file contents, and raw
   payloads are byte-for-byte unchanged.
7. Inspect long Chinese labels at narrow width for wrapping, truncation, and
   overlap.

## Risky files and rollback points

- `src/app.rs`: highest migration volume. Commit or checkpoint migration by UI
  region so regressions can be isolated.
- GPUI scroll testing: enable `gpui-kit/test-support` only for test builds and
  verify `ScrollHandle::offset()` across rendered frames. Do not claim semantic
  message anchoring.
- `src/domain.rs`: changing text ownership can affect activity and error paths.
  Keep semantic state and external values intact.
- `src/persistence.rs`: do not bump metadata version or deserialize locale as a
  strict enum.
- `src/pi/protocol.rs`, `src/pi/runtime.rs`, `src/pi/session_index.rs`: do not
  translate or normalize raw Pi data.

The primary rollback point is after step 2. At that point the i18n core and
optional metadata field exist without broad UI migration. The optional field is
safe for older builds to ignore.

## Completion gate

- [ ] All acceptance criteria in `prd.md` have evidence.
- [ ] Both catalogs pass contract tests.
- [ ] External data remains verbatim.
- [ ] Locale switching preserves runtime and transient UI state.
- [ ] All four validation commands pass.
- [ ] Manual layout checks cover both locales and narrow width.
- [ ] `trellis-check` completes before commit or archive.
