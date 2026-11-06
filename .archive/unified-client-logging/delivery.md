# Unified logging: scoped delivery and open acceptance gates

[Logging owner](../../crates/logging/README.md) · [Current instrumentation matrix](instrumentation.md#12-current-r7-branch-reconciliation--review-pending) · [Decision history](implementation.md)

Archived at the user's request. Latest task acceptance is the agreed
[logging-only test scope](daily-output.md#logging-only-acceptance), which passed.
See [archive scope](archive-note.md); the r7 receipts and broader gates below are historical and unchanged.

Subsequent work based on actual daily INFO output is recorded in
[daily-output follow-up](daily-output.md). Its local validation does not rewrite
the reviewed r7 candidate, historical failed receipts or whole-product gates below.

## Delivery decision

The unified logging library and application instrumentation are installed. The
parent accepts the **owned logging implementation and reviewed local/virtual test
scope**, following the r7 correctness/privacy PASS, V1/V2 coverage confirmation,
and final independent PASS for the six corrected V3 receipt mappings.

This is **not whole-product, release, merge, native-platform or original Git-index
gate acceptance**. The failing product targets below remain open. No risk waiver
or assertion that all application behavior is regression-free is implied.

The final review did not re-execute Cargo. It inspected actual source, assertions,
saved command exits, captures, mutation controls and matching source/dependency
hashes. Earlier review findings and unsuccessful runs remain in the evidence
history; process completion alone was never treated as implementation acceptance.

## Installed scope

- Independent headless `octarium-logging`: safe owner-local event schemas, typed
  field admission, severity/target filters, scoped temporary diagnostics, delivery
  health, bounded queues, paired readable text/JSONL storage and retention.
- Desktop explicitly initializes logging before service/UI work, injects handles,
  owns the take-once guard, and runs bounded logging retirement after normal
  business cleanup. Exceptional OS quit/kill/crash can leave incomplete logs.
- Pi/Backend instrumentation separates process facts, command admission and stdin
  writes, resource application, original request outcomes and parent settlement.
  Producer observations correlate stdout, valid EOF, local synthetic and actual
  rejection stages without changing their business admission rules.
- Startup/workspace, physical file save/adoption/drafts, persistence/finalization,
  terminal lifecycle, i18n and paint diagnostics use reviewed safe metadata. The
  old unconditional `octarium.runtime` emitter remains removed; child transcript
  stderr/malformed-record information stays on its original product route.
- `events!`, `event!` and level macros reduce declarations/calls. Explicit
  `LogScope` binds context once; async scopes restore it per poll and require
  explicit capture across task/callback boundaries. They use the same safe facade,
  not unrestricted formatted payloads or automatic function-argument capture.
- Interactive stderr uses tracing-like severity highlighting. All policies require
  a real terminal and honor nonempty `NO_COLOR` and `TERM=dumb`; persistent text,
  JSONL and redirected output remain ANSI-free.
- Diagnostic snapshots are memory-only, scoped and generation-correlated. Backend
  supplements occur at the next owner pump before routing, not synchronously
  across all owners. Explicit end/start produces a new diagnostic operation;
  common operation is required within a generation, not across restarts.

Application logging still uses the safe facade's direct bounded delivery pipeline.
`tracing`/`SafeTracingLayer` provide peripheral adaptation, not the main application
routing core. Macro ergonomics and matching terminal styles do not change that
architecture or imply unrestricted tracing fields are accepted.

## Review closure and candidate binding

The retained evidence directory is
`/tmp/octarium-logging-instrumentation-dispatch/` (local, not a permanent published
artifact store). Key reports are `review-r7-correctness.md`,
`review-r7-coverage.md`, `review-r7-coverage-final.md`,
`rework-r7-implementation.md` and `r7-doc-correction-implementation.md`.

Reviewed r7 task manifest (160 paths):
`8d34c58554609a3c020f6d62394150b7410150169ca28e03c11de81f5d6f118c`.
Rust/manifest dependency manifest (860 paths):
`7d059f50e4eea8ab4b6adce34e0e3eb553c0b51be812b249d96d2b8e061eef32`.
The parent independently rechecked all 860 dependency paths after the final
receipt correction and found zero mismatches.

The docs-only correction changed six current terminal receipt references to the
existing matching r7 `terminal-full.json`. It did not change levels, fields,
evidence grades, Rust source or tests. Its explicit hash supplement is
`477102d9beafd672df01a664862882484a8310492f6780ce57d5248b43a0c846`.
Original test freezes were not rewritten or retagged. This delivery note and
navigation status updates are subsequent documentation-only additions, not a
new Cargo execution or a retroactive modification of those receipts.

The current 91-event matrix distinguishes 51 positive, 17 bounded-positive,
13 source/owner, 8 source/positive-subset and 2 native-not-run evidence grades.
These are not 91 universally verified event branches. Keep the individual row's
coverage and limits when reusing the evidence.

Review repairs include Ensure-runtime versus prompt classification, original
writer identity transfer, stale settings-context TRACE, atomic diagnostic expiry,
hard terminal-only color, terminal request timing custody, coherent per-pass UI
snapshots, complete present-record verification before loss sampling, actual
production synthetic emission tests and concrete Desktop snapshot positives.
The final owned-scope reviewers found no remaining must-fix item in that reviewed
scope. Original approved deferred branches are unchanged: retry exhaustion without
policy proof, unexpected-exit ERROR without cause provenance, preview taxonomy,
and unmeasured UI-performance numbers.

## Validation: passes and failures are separate

Saved source-bound receipts establish the following, not new executions for this
note. Complete commands, exits and dependency closure checks are in the current
matrix and local r7 report.

| Target / check | Recorded result | Acceptance boundary |
| --- | --- | --- |
| Scoped all-target check and all-feature Clippy | Passed | Affected owners; not every workspace target/platform |
| Logging debug and release | 41 tests passed in each profile; 3 Rustdoc tests passed | Includes macros/scopes, privacy, terminal policy and bounded delivery controls |
| Pi | 202 passed, 3 ignored | Retained matching source/dependency receipt; real local subprocess fixtures, not installed-provider acceptance |
| Desktop | 51 passed | Local adapters and virtual tests, not native OS interaction |
| UI terminal | 21 passed | Current r7 receipt and matching 459-path closure |
| Backend | **849 passed, 2 failed** | Current full target remains failed |
| UI App | **96 passed, 3 failed** | Current full target remains failed |
| UI Files | **56 passed, 1 failed** | Retained failed close-visibility checkpoint; not silently promoted to current green |
| Architecture | Dependency checks passed; UI **18 passed, 1 failed** | Retained include-boundary failure remains open |

Backend failures are the cancellation-validation deadline/late-join control and
production initial/rebound policy-identity release control, with Busy admission.
App failures concern child-copy and two retirement composer controls. Files has a
canonical host close-visibility failure; architecture rejects implementation
`include!` use in `ui-syntax/src/bundled.rs`.

Earlier finite App logging-on/off experiments reproduced the same first failures
under those paired conditions. Backend held-poll controls demonstrate a Busy
ownership boundary, not exact causality for every later stochastic failure.
No clean-baseline or universal no-regression claim is supported. These failures
require the corresponding owner/tester and caller to resolve or explicitly dispose
of the risk before whole-product acceptance. They were not fixed by broadening
this logging task, deleting assertions, ignoring tests or rerunning until green.

## Remaining operational limits

- No installed-app/native OS/provider/network, physical TTY, Linux/Windows or
  whole-workspace acceptance was performed. Virtual/local-process evidence is not
  a substitute for those gates.
- Some asynchronous integration tests use explicitly bounded fresh-route sampling
  for observable admission-compatible loss. They validate every present record
  before retry, require a complete positive attempt and never join records across
  attempts. This is probability-bounded evidence, not deterministic delivery.
- `Submitted` means queue acceptance, not durable storage. Logs and snapshots are
  lossy observations, not business receipts; absence does not prove failure/no effect.
- The externally changed staged index was preserved, not reset or synchronized.
  Final staged patch SHA is
  `d280cb43f32c5b70655a202cbfd94795ffa8091cba593b299f18f9c9cf727b0f`
  with 528 staged paths. `noStagedFiles=false`; the original unchanged-index host
  gate remains unsatisfied and is not waived by scoped review PASS.
- No stage, unstage, reset, stash, commit or push was performed by the delegated
  logging workflow or this parent closeout. The mixed tree is not evidence that
  every staged or dirty change belongs to logging.
