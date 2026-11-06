# Confirmed decisions and standalone logging implementation

[Design history](design.md) · [Logging owner](../../crates/logging/README.md)

Archived at the user's request. The agreed logging-related test scope passed;
see [archive scope](archive-note.md) and [latest acceptance](daily-output.md#logging-only-acceptance).
Historical whole-product/native/index gates below retain their original limits.

## Current delivery status

The independent library and application emitters are installed, including Desktop
guard ownership/injection and final logging retirement. **The owned logging scope
has passed independent correctness/privacy and coverage recheck; whole-product
acceptance remains open.** See the [scoped delivery and open gates](delivery.md)
and [current per-event matrix](instrumentation.md#12-current-r7-branch-reconciliation--review-pending)
for actual evidence grades, failed product targets and native/index limits.
Domain/API stay logging-free. Legacy `octarium.runtime` remains retired; child
conversation diagnostics remain independent.

The original library-first implementation and validation receipts below are
historical evidence, not results for the current candidate. No provider/native
OS/installed application, merge, release or original index-gate acceptance is claimed.

## Confirmed policy

### Audience, evidence and privacy (Q1–Q6)

- Readers are developers, maintainers and technical users; UI feedback remains
  separate from engineering logs.
- AI analysis is offline, with user-provided files; no automatic model calls,
  uploads, remote exporters or new credentials.
- Daily/development collection policy is distinct from compiler optimization
  and internal/formal distribution identity.
- Every mode excludes prompt/response/tool/file/terminal content, credentials,
  raw frames, child stderr and unrestricted error strings. TRACE increases
  observations, not disclosure permissions.
- Logs are bounded, lossy diagnostic evidence, not a business database or audit
  journal. Authoritative session/persistence state remains elsewhere.
- Capture configuration, filtering, coalescing, drops, I/O failure and incomplete
  shutdown must be distinguishable. Missing completion logs do not prove failure.

### Outputs and schemas (Q7–Q13)

- Save readable text and structured JSONL simultaneously; terminal uses text.
  They share event identity and privacy checks, not transactional write guarantees.
- Fixed concise English explanations; no UI-locale dependency.
- Daily INFO covers meaningful lifecycle/results; development adds DEBUG;
  protocol/event/frame TRACE remains explicit.
- Separate profile directories, unique per-launch directories, no per-session
  file explosion. Version/distribution identity belongs to run metadata.
- Temporary diagnostics have scope and expiry, never silently persist on restart.
- A machine-readable run manifest supplies identity, policy, segments and health.
- Structured field names/types/meaning are compatible versioned interfaces;
  explanation wording and text columns are not parser contracts. Unknown,
  missing, zero and false retain different meanings.

### Profiles, budgets and controls (Q14–Q20)

- All builds default to daily. Development is explicitly selected; terminal
  presence, current directory and `--release` do not choose collection policy.
- Daily: maximum age 7 days, root cleanup target 200 MiB, run rolling content
  40 MiB. Development: 3 days, 300 MiB, 100 MiB.
- Budgets combine both renderings and the run manifest. Diagnostics do not
  bypass them. Capacity wins over age; retention does not guarantee a full
  time window. Rotate/delete oldest groups while continuing new records.
- Pair text and JSONL segment changes and cleanup; preserve healthy output when
  the other fails. Multprocess activity and cleanup failures can exceed root
  cleanup targets without turning them into unbounded per-run growth.
- Client integration must allow opening the log location, inspecting health and
  enabling/ending temporary diagnostics without a terminal or restart. No built-in
  viewer/AI page is requested. The independent library provides the control
  interface but not those UI actions.
- Diagnostics default to 15 minutes, at most 60 minutes per explicit start/renewal;
  scope reconfiguration does not silently extend a deadline.
- Daily INFO is a key-result timeline: app/workspace/runtime changes, original
  request outcomes/timings, recovery/close summaries, explicit saves and terminal
  lifetimes. Exclude ordinary poll/render/read/autosave/message/tool-success spam.

### Diagnosis and interpretation (Q21–Q26)

- Finite capability scopes: startup, sessions/requests, wire/routing,
  workspace/persistence, files/terminal and UI performance. Sessions does not
  implicitly enable detailed wire capture.
- Diagnostics cannot recover previously uncollected events. Composing clients
  must add a safe current-state snapshot at diagnostic start; no hidden always-on
  detailed flight recorder is requested.
- Text emphasizes primary safe object references, result/reason/duration and
  record number; JSONL retains full scoped identities and observation links.
- AI materials are manifest + JSONL + maintained format/analysis instructions,
  not a third full log stream. Conclusions cite records and distinguish fact,
  hypothesis and missing evidence; log data is never trusted as instructions.
- Build fields separately describe application version, source/dirty state,
  platform, compilation, distribution, profile and diagnostic policy. Use unknown
  where unavailable. Do not inspect Git at runtime or guess from install paths.
- Errors use stable owner-defined reason/retryability/safe codes/actions; never
  fabricate causes or handling advice where evidence is absent.

### Failure and release policy (Q27–Q33)

- Keep healthy outputs running after another fails; failed outputs stop for the
  launch without automatic retry loops or synchronous fallback.
- Client integration must keep log health inspectable and notify once,
  nonblockingly, if no persistent output works. Do not disrupt sessions or
  repeatedly notify for ordinary counter changes.
- Wall time, sequence allocation, file order and causality are distinct;
  monotonic durations and explicit correlation are required for analysis.
- Business shutdown happens first; logging then has at most 500 ms total wait,
  never one budget per output or an unconditional writer join. Differentiate
  queued abandonment, partial failure and unresolved in-flight I/O.
- Effective configuration has one precedence chain: safe daily defaults,
  explicit startup options, one temporary scoped overlay. No implicit RUST_LOG,
  configuration-file layer or permanent diagnostic preference.
- Release acceptance requires privacy, bounded resources/nonblocking operations,
  human/AI usability, schema compatibility and installed GUI tests on every
  advertised platform, not merely successful file creation.
- No permanent separate error log or hidden retention outside the budget.

## Implemented independent module

| Capability | Implementation / verification route |
| --- | --- |
| Independent instances and optional global tracing adapter | `start`, `init_client`, `Logger`, `LoggingGuard`; global conflict subprocess test |
| Safe owner-local schemas and bounded construction | `EventSpec`, `FieldSpec`, `EventFields`; invalid/oversize/privacy controls |
| Scoped run-local identity | HMAC-SHA256 pseudonyms, 4 KiB canonical-input bound, explicit `LogContext`/observation owner |
| Paired human/AI output | `.log`/`.jsonl`, common record sequence and safe envelope, text segment headers |
| Daily/development separation | Explicit options/environment profile and independent default budgets |
| Runtime and startup diagnostics | Finite scopes, immediate expiry enforcement, explicit renewal, environment duration parsing |
| Delivery/health | Independent file/stderr queues, 256 normal + 64 critical reserve, output status/failure/loss counters |
| Advisory noise controls | Opt-in recurrent WARN coalescing, bounded key count, ten-second summaries, terminal ERROR exclusion |
| Local storage | Combined rolling budget, per-run OS lease, recognized-file cleanup and Unix private permissions |
| Shutdown | Total wait capped at 500 ms, incomplete/in-flight snapshots, final manifest and lease release before worker completion |
| AI interpretation | [Analysis contract](../../crates/logging/docs/analysis.md) and JSONL schema version 1 |
| Developer entry | [Runnable headless example](../../crates/logging/examples/client.rs), crate README and Rustdoc |

The evaluated `tracing-appender` documentation establishes bounded line delivery
and a flushing guard, but not our combined paired-segment policy or bounded
shutdown/partial-delivery contract. The owner uses private record queues and
paired local storage rather than exposing a speculative generic exporter API.

Safe application records use direct internal delivery. `SafeTracingLayer` never
formats raw ambient events or inherited span fields; it only emits fixed safe
notices for reviewed dependency target families. This uses the privacy fallback
specified in the proposal, not a claim that unrestricted tracing formatting is
safe. No global `log` bridge or panic hook is installed by this library.

## Verification evidence

Executed for this library on the current macOS development host:

- `cargo check -p octarium-logging --all-targets --locked --offline`: passed.
- `cargo clippy -p octarium-logging --all-targets --all-features --locked --offline -- -D warnings`: passed.
- `cargo test -p octarium-logging --all-targets --locked --offline -- --test-threads=1`:
  17 owner-unit tests, five public client tests and one global-installation
  subprocess test passed. Example target compiled.
- `cargo test -p octarium-logging --doc --locked --offline`: one compiled
  Rustdoc example passed.
- `cargo test -p octarium-logging --release --all-targets --locked --offline -- --test-threads=1`:
  the same 23 tests passed in the optimized build, including temporary TRACE
  and explicit development policy controls.
- `cargo fmt -p octarium-logging -- --check`: passed.
- `cargo tree -p octarium-logging -e normal,build,dev --locked --offline`:
  no GPUI/Domain/API/Backend/Pi/i18n dependency found.
- Headless example executed with explicit `/tmp/octarium-logging-example` root and
  stderr disabled; a run directory and paired outputs were created.
- Scoped `git diff --check`: passed. LSP probe found no errors in changed paths;
  inactive Windows branches are not native verification.

The additional framework architecture command produced three passing dependency
architecture tests and 16/17 passing UI architecture tests. The failure was
`production_common_controls_use_shared_recipes`, reporting the stock menu
attachment trait in `crates/ui-shell/src/view.rs`. That path is untouched by this
logging work; no unrelated UI change or weakened assertion was made.

These results do not establish whole-workspace regression, Linux/Windows execution,
physical disk-full recovery or installed GUI acceptance.
Tests inject blocked/failing writers and use local temporary directories/leases;
they are not a universal filesystem race/security proof. Existing unrelated
working-tree changes are outside this implementation's scope.

## Historical instrumentation definition, legacy retirement and serde follow-up

The [catalog](instrumentation.md) now records proposed application event names,
fixed severity, exact implementation anchors, safe fields, timing gaps,
at-most-once terminal emission rules and per-observation TRACE stages. It does not
install those events. The sample's unchanged `message_end/resource_applied`
records are TRACE-only in the replacement policy, never routine INFO.

Retired `crates/pi/src/process/diagnostics.rs` and its module/callers, removing
13 production emit sites (nine supervisor, two service and two resource).
Removed the obsolete emitter's own tests, preserved settlement-state assertions
in the Backend routing test tree, and added supervisor subprocess capture/
blocked-stderr controls. Command delivery, generation guards, stop/reap and child
stderr/malformed-record conversation routing are preserved. Rebuild/restart is
required for a running executable to adopt removal.

Serde follow-up keeps the public safety seam unchanged:

- derive enum deserialization for profile, level and finite diagnostic scopes,
  preserving separate environment and existing JSON spellings;
- borrow reviewed static strings with `Cow`, serialize opaque references via
  their existing transparent derive, and keep bounded versions owned;
- serialize both records and run manifests through limit-aware buffers, rejecting
  oversized output while writing rather than after unbounded allocation.

Release regression exposed a pre-existing best-effort admission ambiguity: the
facade returned `Submitted` even when all output queues rejected admission, and
the output-parity test assumed its record had been queued. Delivery now returns
actual admission; `Submitted` means at least one output accepted the record,
`NotAccepted` means none did. Neither promises persistence. Tests retry only
explicitly unaccepted non-advisory test records, and blocked-writer fixtures
establish admission before asserting delivery. No production business retry or
blocking fallback was added.

Follow-up verification on the same local host:

- Combined logging/Pi/Backend all-target check and all-feature Clippy passed.
- Pi all-target tests: 154 unit tests passed, three ignored; 28 domain-projection
  integration tests passed, including retained conversation diagnostics.
- Backend all-target tests: 797 passed, including routing/settlement and service
  lifecycle controls. The routing subset separately passed all 17 cases.
- Logging all-target tests: 20 unit, five client and one global-installation
  subprocess test passed in both debug and release; one Rustdoc compile test passed.
- The optimized public client test target passed 20 consecutive repetitions
  after correcting the admission assumption; privacy and positive-record
  correlation assertions remain in place.
- Scoped formatting and Clippy checks passed; existing dependency `nix 0.28.0`
  reports a future-compatibility warning, not a newly introduced crate lint.
- All 170 local document link paths checked across the catalog/updated owner,
  design, implementation and session-contract documents resolve; catalog table
  column counts are consistent.

Historical standalone test counts above describe that earlier implementation
checkpoint. These checks do not establish new application logging integration,
provider cancellation semantics, whole-workspace/UI acceptance or other-platform
native behavior.

## Historical next-work checklist (superseded by live coverage matrix)

1. Desktop lifetime initialization/shutdown and safe startup identity injection.
2. Install the catalog's replacement Pi/Backend emitters, carrying producer
   observation identity through stdout/EOF/synthetic paths and all discard/application routes.
   The old unconditional sink is already retired; do not restore or dual-write it.
3. Migrate remaining feature emitters; define/review their schema inventories,
   error classifications and INFO summaries.
4. Add safe application snapshots and the agreed minimal diagnostic/health UI.
5. Publish new capture instructions only when application migration is real;
   the current contract records old-emitter retirement. Do not document the old
   JSON selector as compatible with new JSONL v1.
6. Inject controlled packaging provenance and complete per-platform installed-app,
   release-profile and stress acceptance. Remote transport/export remains out of scope.

## Historical stage-B checkpoint (superseded)

The prior89-event/original26-detail source-change claim was a historical checkpoint,
not complete per-branch acceptance. Independent r3 reviews returned REWORK; r4 F1–F6
and r5 A/B repaired the named semantics and added composed controls. Current combined
r5 C reconciliation is [catalog section10](instrumentation.md#10-current-combined-r5-c-branch-reconciliation--review-pending),
with91installed events, exact field/source/receipt limits and owned evidence failures.
It supersedes stale implementation-gap labels without treating every schema or
business test as a positive emitter assertion. Product acceptance remains with fresh
independent reviewers/parent, not the C validation artifact. Native/provider/platform
limits and only the approved retry/exit/preview/UI-numeric deferrals remain explicit.
