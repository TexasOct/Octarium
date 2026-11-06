# Subagent attempt stream repair

## Scope and reproduced evidence

The original independent branch `fix/subagent-attempt-stream` was based on
`232b50d` and did not modify the primary checkout's agent/runtime refactor.
The integration section below records its subsequent adaptation to that refactor.

A failed attempt and its successful resume reused one canonical child session
file. The inspector retained the original attempt's failure, duration and context
metadata, while its native history reader followed the resumed file tail. A
capture-global `contentTruncated` flag also kept emitting a transcript error after
canonical history had recovered its projected messages.

## Changes

- The current 0.83.1 observation adapter captures optional
  `history.executionLeafId` from the actual child SessionManager at settlement.
  Backend selects this ancestry, includes the boundary in reader/cache matching,
  and waits for missing final disk commits rather than adopting partial success.
  Resume cannot extend the original attempt's history merely by reusing its file.
- Queued commit identity reconciliation flushes synchronously after settlement.
  Only the last still-pending message can extend the boundary, using its own
  canonical ID; a successor's current cursor or metadata cannot repin the old
  attempt. Source and shipped bundle adapters are hash guarded.
- Optional bounded `stream.contentLoss` records actual committed loss IDs and
  unidentified loss. It survives projection eviction. The UI retires loss only
  against adopted active ancestry, not equal text, advisory cursors or other
  branches. Capacity overflow stays explicitly unknown.
- Optional `executionError` is separate from monitoring/history failures.
  Foreground capture settles after final result validation, not the earlier
  promise exit code. Both inspector/Agent windows and the public stream renderer
  retain execution errors while independently recovering projection loss.
- Existing unpatched/historical producers remain readable. Without an explicit
  execution boundary they keep legacy follow-current behavior; no boundary or
  predecessor is guessed from a filename, label or timestamp.

## Original branch focused verification

- Node stream/current-adapter/startup suites: **39 passed**. Real installed
  package bytes/version remain unchanged; source and bundle adapters are tested
  on controlled copies.
- Backend child-history/inspection nextest filter: **43 passed**.
- UI Subagents library nextest: **98 passed**.
- Public `subagent_stream` integration target: **5 passed**.
- Domain/Pi/i18n library nextest: **229 passed, 3 ignored**. Ignored native
  receipt tests are not acceptance evidence.
- Workspace format, `cargo check --workspace --all-targets --locked --offline`,
  workspace all-features Clippy with `-D warnings`, and `git diff --check`: passed.
- Active LSP probe of five changed core/test files: no error diagnostics.

Commands and logs are retained under `/tmp/subagent-fix-*`; these are local
validation artifacts, not portable production receipts.

## Original branch full-workspace limitations

The requested ordinary workspace test command was attempted and failed at
`octarium-desktop`'s
`startup::navigation::tests::native_menu_controls::navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store`.
Failures included native-menu settlement and file-watcher/test-scheduler thread
checks. A later `--no-fail-fast` log recorded 2,609 standard-harness passes,
2 failures and 3 ignored tests: that desktop test and
`octarium-ui-framework --test ui_architecture`'s
`ui_uses_modules_without_implementation_includes`, which rejects the unchanged
`ui-syntax/src/bundled.rs` include. Those files are not modified here.

The wrapper containing that no-fail-fast run and subsequent scoped checks was
cancelled by the harness timeout; the wrapper is **not** a completed validation.
Its scoped nextest log is incomplete. Focused final commands above were rerun
separately with explicit bounded timeouts and passed. Other broad retries also
encountered intermittent out-of-scope backend logging/rebind tests; an earlier
standalone backend nextest run passed 877/877. No full-workspace test PASS is
claimed, and no unrelated failures were repaired or hidden.

## Adoption and remaining acceptance

No global plugin installation, settings change, existing process restart,
commit or merge was performed. Rebuild Octarium from this branch and start a
**fresh Pi runtime** to adopt the new in-memory observation adapter. Existing
running captures cannot retroactively gain final-leaf or loss-identity evidence.
The existing files survive; this change does not rewrite old sessions or silently
change their run states. Real-model/compositor desktop acceptance remains manual;
scripted SDK and virtual-window tests are separate evidence.

## Integration with the agent-neutral refactor

Incoming commit: `b160edd114487905f3cd435af6702931347ed24a`.
The integration preserves the branch's observer scripts and manifests byte for
byte, while adapting its Rust changes to the new agent boundary:

- `AgentCatalog::read_child_history` carries an optional exact execution leaf.
  Unsupported explicit boundaries are refused; absent boundaries retain legacy
  behavior. Backend capture/cache/withdraw/replacement matching keeps that leaf
  alongside the existing target, generation, epoch and request fences.
- Pi performs strict native-record validation before hydration, using the same
  leaf for ancestry and model/thinking facts. Complete large histories remain
  accepted, malformed captures retain last-good history, and a missing declared
  leaf cannot silently follow a successor.
- Backend/UI fixtures consume typed normalized evidence. Bounded-live Source/Copy
  exports the complete normalized source envelope rather than a first-block
  preview; legacy literal fallback and public Markdown selection Copy remain.
  Regression tests cover two text blocks, thinking followed by an answer,
  canonical handoff, independent diagnostics and exclusion of successor B.

Independent reviews closed the catalog, raw-validation and Copy findings. The
combined candidate passed format, all-targets check, strict all-features Clippy,
2681 workspace tests (3 existing ignored), and 4 doctests. The three Node suites
passed 39/39 when only `PI_SUBAGENT_CHILD` was removed from their test subprocess
environment, matching normal Desktop extension registration. Under the inherited
subagent flag, stock producer intentionally skips registration; the earlier
startup timeout is retained as environment evidence, not relabeled as a pass.

The original full-workspace limitations above are historical receipts; the
combined candidate's result is recorded in
[final verification](10-29-agent-adapter/verification.md). Real-model/compositor
acceptance and fresh-runtime adoption requirements remain unchanged.
