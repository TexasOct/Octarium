# Daily INFO output follow-up

[Logging owner](../../crates/logging/README.md) · [Delivery scope](delivery.md) · [Historical instrumentation ledger](instrumentation.md)

Archived at the user's request after the logging-only acceptance recorded below.
See [archive scope](archive-note.md); archiving does not add new test evidence.

This follow-up addresses the supplied daily log: inconsistent aliases for one
logical session, duplicate text identifiers/default success fields, and individual
automatic restoration successes dominating startup INFO. It is separate from the
r7 reviewed candidate and does not retroactively replace its hashes or receipts.

## Logging-only acceptance

The user subsequently set this follow-up's acceptance scope to **all logging-related
tests passing**. That scope is satisfied by the recorded local runs below; unrelated
product-test failures and incomplete whole-product gates are not blockers for this
logging task. Their historical receipts remain unchanged.

A fresh bounded pass ran 26 nonempty Cargo test commands, all exit 0, plus logging's
Rustdoc target (3 passed). The commands cover Logging and Pi all targets, Backend
logging/instrumentation/original receipt assertions, Sessions restoration, App
logging and actual diagnostic composition, Desktop startup/acquisition/file logging,
and UI text, terminal and i18n logging. Deduplicated passing tests in these commands:

| Package / selected scope | Passed |
| --- | --- |
| Logging all targets | 44 |
| Pi all targets | 207 (3 existing ignored outside this acceptance claim) |
| Backend logging scopes | 41 |
| App logging/diagnostic/associated receipt scopes | 25 |
| Desktop logging scopes | 7 |
| Sessions restoration | 3 |
| UI text / UI terminal / i18n logging | 2 / 2 / 2 |

The 333 passing tests include broad Logging/Pi targets; they are not a claim of
333 distinct logging-only scenarios. Every chosen command ran at least one test;
none had a failing test. Exact commands, exits and test summaries are retained in
`/tmp/octarium-log-only-acceptance/results-core-ui.json`, `results-desktop.json` and
`results-pi-backend.json`, with per-command logs beside them and
`logging-rustdoc.log` for the Rustdoc target. This is local/virtual/subprocess
acceptance, not installed-provider or native cross-platform acceptance. No new
commit or push was made.

## Behavior

### Canonical logical session identity

Backend's existing hierarchy is authoritative: service reference from backend
identity plus epoch, workspace reference under that service, and canonical
`SessionId` under the workspace. Backend binds that logging-only projection into
both its retained `SessionResource` and the runtime adapter before actual start.
The supervisor retains a bound sender in each active/stopping runtime handle.

`ObservationProducer` and `RuntimeObservation` share an immutable `Arc<LogContext>`
containing only those logical references. Rebinding does not change earlier
observations. Producer owner/source/sequence, runtime generation and request/
operation identity remain independent. Failed starts consume their one-shot
binding. Wrapper adapters forward it without granting runtime admission or
changing lifecycle rules. The shared value also avoids copying a full context
into every event and inflating routing enums.

Unbound standalone producers still use their owner-scoped fallback. An absent
runtime's command rejection has no captured canonical binding; an already-running
attachment relies on the identity captured when that process was created. This
change does not rewrite foreign/stale observations to match the receiving resource.
References remain run-local opaque values, not raw IDs or cross-run identifiers.

Owners: `backend/src/instrumentation.rs`, `backend/src/backend/session.rs`,
`backend/src/sessions/service.rs`, `backend/src/sessions/service/adapter.rs`, the
host runtime wrappers, `pi/src/instrumentation.rs`, and
`pi/src/process/supervisor.rs` (paths relative to `crates/`).

### Human text, unchanged structured keys

- Context prints `operation_id`; the structured `operation` action prints as
  `action`. If an independent `action` field exists, `operation` keeps its name
  rather than creating another duplicate key.
- Equal request/operation references print once. Independent requests remain
  visible. JSONL retains both references.
- Successful command, delivered prompt and restored-open text omits only the
  reviewed defaults `reason=none`, `kind=command`, `phase=execute`, and
  `effect=confirmed`. Other phases, failures and uncertain effects remain visible.
- JSONL v1 envelope/context/field keys and values are unchanged by presentation.
  Terminal highlighting strips to identical plain text; files, JSONL and
  redirected stderr remain ANSI-free.

Owners: `logging/src/identity.rs`, `logging/src/record.rs` and
`logging/src/record/readability_tests.rs`.

### Explicit automatic restoration origin

The real Dock restore entry in `AppView::drain_eligible` calls
`SessionsHandle::restore_retained`; ordinary/manual opens use their existing
entry. A logging-only `LogScope` with Restore origin stays with the retained
opening through Busy/backpressure retries. Backend captures origin in the original
`CommandCompletion`, before work leaves that scope. No Domain/API logging
dependency or business-command variant was added.

Successful restore opens emit DEBUG `runtime.session.restored`. User-initiated
opens retain INFO `runtime.operation.completed`. Failed restore operations keep
normal failure logging; the generic quiet flag is not used to suppress them.
Original winner-only completion/duration custody remains in place.

INFO `workspace.sessions.restore.summary` reports one batch of **attempted opens**:

| Field | Meaning |
| --- | --- |
| `total` | Registered opening attempts, not all saved Dock slots |
| `opened` | Correlated original `SessionOpened` receipts |
| `failed` | Correlated original errors, or terminal synchronous admission failures |
| `abandoned` | Original outcome unavailable to this observer: owner removed, invalid/unreadable/uncorrelated receipt, or final controller dropped before observation |
| `attempts_observed` | No registered opening was abandoned; does not mean every attempt succeeded |
| `membership_closed` | App exhausted its current session restore queue; false for unfinished-batch owner drop |
| `boundary`, `scope` | Fixed `backend_open_receipt`, `attempted_opens` |
| `duration_ms` | Monotonic time from the batch's first explicit logging scope |

Closing/removing an opening does not assert Backend cancellation or absence of
effects. A late receipt cannot settle a replacement's token or count twice.
Successful panels and `history_loaded` are never substituted for original open
receipts. This summary does **not** assert history hydration, complete Dock
restoration, process attachment, prompt delivery or parent settlement.

Missing discovery seeds and pre-open Dock failures are outside attempted-open
totals. Existing pending placeholders are not changed for logging; a missing seed
can keep membership open, delaying the summary until resolution or final owner
drop. Already-retained sessions do not create another Backend-open attempt.
Deselection retains the controller/batch rather than cancelling it.

Owners: `ui-app/src/app.rs`, `ui-sessions/src/handle/operations.rs`,
`ui-sessions/src/controller/{opening,authority,lifecycle,restoration}.rs`,
`logging/src/scope.rs`, `backend/src/backend/command_completion.rs` and
`backend/src/backend.rs`.

## Verification receipts

Commands use `--locked --offline`, with `--test-threads=1` for tests.
Receipts below are local `/tmp` files, not permanent published artifacts. The
workspace/index contains concurrent changes; these are observations of the tree
at execution, not a clean-baseline or whole-product no-regression proof.

| Check | Result / receipt |
| --- | --- |
| Workspace all-target `cargo check` | Passed; `/tmp/octarium-daily-workspace-check-final.log` |
| Five affected packages, all-target/all-feature Clippy with `-D warnings` | Passed after shared-context size repair; `/tmp/octarium-daily-clippy-receipt-final.log` |
| Logging all targets | 44 passed; `/tmp/octarium-daily-full-octarium-logging.log` |
| Pi all targets | 207 passed, 3 existing ignored; `/tmp/octarium-daily-full-octarium-pi.log` |
| Backend all targets | 888 passed; `/tmp/octarium-daily-full-octarium-backend.log` |
| Sessions controller scope | 199 passed, 28 existing ignored; `/tmp/octarium-daily-sessions-controller-final.log` |
| Sessions public `retained_sessions`, `test-support` | 3 passed; `/tmp/octarium-daily-sessions-public-final.log` |
| Latest restoration controls after uncorrelated-receipt repair | 4 passed; `/tmp/octarium-daily-restore-final.log` |
| Actual App/Dock restoration control after that repair | 1 passed; `/tmp/octarium-daily-app-restore-final.log` |
| App all targets | Failed: 100 passed, 3 failed in the library target; `/tmp/octarium-daily-full-ui-app.log` |
| Sessions all targets | Incomplete: enclosing five-package command timed out at 600 seconds; no terminal result; `/tmp/octarium-daily-full-octarium-ui-sessions.log` |
| Workspace format | Failed on concurrent non-logging source; `/tmp/octarium-daily-format-final.log`; owned logging paths were formatted separately |
| Unstaged whitespace check | `git diff --check` passed |

The five-package test command completed Logging, Pi and Backend before the shared
time budget expired in Sessions. Its partial Sessions output is not counted as a
full pass. The subsequent controller/public-target commands were intentionally
narrower, not retries to turn that full receipt green. Controller-scope execution
preceded the final uncorrelated-receipt classification; the latest focused
restoration/App controls and Clippy verify that repair.

The current App failures retain the prior names:
`legacy_children_open_real_host_streams_and_keep_same_name_siblings`,
`retirement_direct_pending_accepted_keeps_new_instance_after_late_receipt`, and
`retirement_direct_pending_cancelled_retries_exact_owner`. The first lacks observed
`sa-copy`; the others lack an observed child composer input. They were not weakened,
ignored or repaired in this logging task. The new Backend pass does not prove the
cause of its historical failing runs or erase them from [delivery](delivery.md).

Regression source:

- `logging/src/record/readability_tests.rs`: disambiguation, independent request/
  failure evidence, JSONL preservation, ANSI-stripped parity and field-name collision.
- `backend/src/backend/tests/logging/daily.rs`: actual LocalBackend receipts prove
  DEBUG restore/INFO manual/Error failure behavior after scope exit; an actual shell
  process plus Backend prompt proves canonical identity across spawn, local
  starting, original delivery, observed running and parent settlement.
- `backend/src/instrumentation/tests/daily_identity.rs`: service epoch/workspace/
  session separation, independent producers and immutable captured observation.
- `pi/src/process/supervisor/tests/daily_identity.rs`: concurrent runtimes, failed
  start binding consumption, restart and unchanged old stdout observation.
- `ui-sessions/src/controller/tests/restoration.rs`: original receipt authority,
  Busy retry origin, manual-open exclusion, failure/unreadable receipt, same-ID
  replacement/late receipt and final owner abandonment.
- `ui-app/src/app/tests/selected_controls/restore_logging.rs`: actual Dock request,
  deferred discovery seed, restore-only entry and once-only receipt-based summary.

No installed-app/provider/native OS, Linux/Windows or whole-workspace test-suite
acceptance is claimed. No logging-driven change to restoration, runtime authority,
completion, cancellation or settlement business policy is intended. Queue
acceptance is still best-effort and not a durability guarantee. This session did
not stage, unstage, commit or push; externally changed index entries were preserved.
