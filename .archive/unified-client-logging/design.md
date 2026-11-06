# Unified client logging proposal

Status: **archived at the user's request; library and application instrumentation installed**.
The agreed logging-only acceptance passed; see [archive scope](archive-note.md)
and [latest acceptance](daily-output.md#logging-only-acceptance). Broader
whole-product/release/native/index gates are not certified by that acceptance.
The user confirmed the human/AI, profile, storage and diagnostics policies in the
[decision and implementation record](implementation.md).
The independent owner is [octarium-logging](../../crates/logging/README.md).
The unconditional `octarium.runtime` output remains retired; the
[instrumentation catalog](instrumentation.md) retains historical evidence grades
and limits for its replacement events.

The original proposal below is retained as design history. Where it differs,
the confirmed decisions and current crate contract supersede it: files always
have paired text/JSONL outputs, profiles have separate combined budgets, temporary
diagnostics can be controlled at runtime, and TRACE requires an expiring overlay.
The original single-format switch, startup-only diagnostics, uniform retention
and blanket exclusion of diagnostic controls are no longer the selected policy.

## 1. Objective and scope

Introduce `octarium-logging`, a headless shared module for application logging that
is useful during ordinary desktop use, not only during a manually captured fault.
A reader should be able to identify the action, result, affected runtime and next
investigation step without decoding a JSON envelope or reading application data.

The first delivery covers the local desktop process, its Rust workers and
metadata about its child Pi/PTY processes. It must provide:

- concise human-readable output, with stable structured fields;
- consistent severity and target filtering across participating crates;
- persistent logs for GUI launches, with rotation and bounded retention;
- safe correlation across requests, runtime generations and event stages;
- bounded asynchronous delivery, observable loss and bounded shutdown;
- a migration path from the current `octarium.runtime` diagnostics.

Remote transport, telemetry upload, OpenTelemetry, distributed span propagation,
metrics infrastructure, a log viewer/settings screen, support-bundle export and
crash-dump collection are **not** part of this delivery. No network connection or
remote exporter is created. The shared record must not assume that every future
emitter runs in the desktop process, but no remote logging interface is added yet.

## 2. Current evidence and consequences

| Current behavior | Source | Design consequence |
| --- | --- | --- |
| Runtime diagnostics unconditionally enqueue JSON without severity or filtering | the former `crates/pi/src/process/diagnostics.rs` (removed; see [retirement](instrumentation.md#8-old-output-retirement-and-implementation-order)) | Move output policy out of Pi; filter before constructing detailed fields. |
| A process-wide detached writer accepts 256 pending records, silently drops on overflow/failure and has no shutdown flush | diagnostics.rs and the [capture contract](../../docs/spec/sessions/session-stream-controls-contract.md#capturing-streamabort-lifecycle-diagnostics) | Preserve nonblocking producers, add health/loss reporting and deadline-based flushing. |
| Receipt and resource application deliberately produce separate stage records; application is logged even when runtime state is unchanged | [supervisor.rs](../../crates/pi/src/process/supervisor.rs), [routing.rs](../../crates/backend/src/sessions/resource/routing.rs) | Separate semantic summaries from trace-level observation; add event correlation. |
| Resource application can be synthetic, and the EOF-tail delivery path does not have the normal receipt diagnostic | [native_commands.rs](../../crates/backend/src/backend/native_commands.rs), supervisor.rs | Allocate observation identity at every actual producer, including synthetic/EOF paths. Do not infer a stdout receipt from an application record. |
| Existing fields exclude content but include raw session identity and cached launch paths | diagnostics.rs, supervisor.rs | Tighten privacy; a String-backed session ID is not inherently a safe identifier. |
| Child stderr/malformed records become conversation diagnostics containing child text | routing.rs | Conversation information is a separate product channel, not an application-log sink. Never forward it verbatim. |
| Other owners print startup, persistence, i18n and paint failures independently | [bootstrap.rs](../../apps/octarium-desktop/src/composition/bootstrap.rs), [coordinator.rs](../../crates/backend/src/persistence/coordinator.rs), [i18n diagnostics](../../crates/i18n/src/diagnostics.rs), [viewport index](../../crates/ui-text/src/retained_text/viewport/index.rs) | Migrate by owner and meaning, not by mechanically replacing every print. |
| Desktop bootstrap does not initialize a shared application logger | bootstrap.rs | Initialize once at the executable entry, before GPUI construction and worker startup. |
| Logging guidelines are explicitly an unadopted template | [engineering index](../../docs/spec/engineering/README.md#未填模板) | This proposal must not be presented as an existing repository rule. |

The four supplied `message_end/resource_applied` records have no usable event
identity. They do **not** establish repeated application of the same event:
different completions can have identical selected metadata. No automatic
text-based deduplication should be introduced to hide that uncertainty.

## 3. Module ownership and dependency direction

Proposed owner: `crates/logging`, package `octarium-logging`, public Rust path
`octarium_logging`. It owns initialization, safe record construction, filtering,
formatting, delivery queues, rotation, retention and logger health. These policies
are substantial shared behavior, not an empty forwarding facade.

```text
octarium-desktop ── initializes/owns shutdown ──> octarium-logging
octarium-pi / octarium-backend / participating UI and i18n owners ── emit ──> │
                                                                      v
                                          tracing + subscriber + local writers
```

- Logging depends on neither Domain/API nor Backend, Pi, i18n or GPUI, including
  its tests. Business state and event interpretation remain in their owners.
- Domain reducers and API value definitions remain logging-free. Their callers
  log results. In particular, do not relax Domain's dependency allowlist merely
  to add logging to a pure reducer.
- Owners convert canonical identity into the logging context through the shared
  conversion/tokenization interface. They do not copy redaction algorithms.
- Only executable bootstrap installs a process-global subscriber and captures
  environment configuration. Libraries never initialize a hidden global writer.
- Participating owners use the public facade, not another owner's private
  diagnostics helpers. Review affected architecture allowlists explicitly; do
  not weaken the shared-layer direction to make logging compile.

Use **`tracing` as the instrumentation/subscriber foundation**, not a new generic
logging engine. `octarium-logging` adds Octarium's privacy, record and client-delivery
policy. Application emission goes through its safe event facade; arbitrary raw
`tracing` messages are not automatically trusted application records.

The inspected lockfile contains `tracing 0.1.44`, `tracing-subscriber 0.3.23`,
`tracing-log 0.2.0` and `log 0.4.34` transitively, but they are not declared
application logging dependencies. Implementation must declare the required
workspace dependencies/features explicitly and inspect feature unification.
Reuse the locked cohort where practical; this proposal changes no manifest,
feature selection or lockfile. It does not assume an appender/rotation package is
already installed. Evaluate a maintained writer before implementing rotation;
accept it only if the delivery, byte/size bounds and shutdown tests below pass.

## 4. Severity and event ownership

| Level | Meaning | Examples | Default |
| --- | --- | --- | --- |
| `ERROR` | A requested operation ultimately failed, data is at risk, or a required capability is unavailable | Durable save failed; process cannot start; unexpected process exit fails active work | On |
| `WARN` | Degraded operation, recovery or an abnormal condition that warrants investigation | Retry scheduled; malformed protocol input; recovered store; deadline exceeded | On |
| `INFO` | A meaningful operation starts/finishes or a lifecycle state actually changes | App ready; workspace activated; runtime spawned/stopped; request settled | On for Octarium |
| `DEBUG` | Bounded detail explaining decisions or timings | Admission outcome; command write duration; normal stale-generation rejection | Off |
| `TRACE` | Per-event/poll/routing detail needed for a focused investigation | `stdout_received`, `resource_applied`, state unchanged, stream metadata | Off |

Rules:

1. `INFO` is not a protocol transcript. No per-token, per-frame, poll-loop,
   heartbeat, ordinary `message_end` or repeated unchanged-state logging.
2. Normal user cancellation, expected close and stale work discarded during
   replacement are not warnings. Record intent/outcome at `INFO` or `DEBUG`.
3. An error flag on an intermediate message is not automatically a terminal
   runtime error. The existing settlement authority remains unchanged:
   `agent_end` is not `agent_settled`, and command admission is not delivery.
4. A retry is `WARN` with a bounded attempt/delay/reason; recovery gets one
   `INFO` outcome. Failure after retries is one terminal `ERROR`.
5. The owner that knows the final outcome logs it. Lower layers return typed
   errors and may log different transport details at `DEBUG`; do not emit the
   same error chain as `ERROR` at every layer.
6. Logs do not replace user-facing errors or mutate operation state. Logging
   admission, failure, sampling or shutdown must never change a business result.

Stable target families use `octarium::logging`, `octarium::app`, `octarium::workspace`,
`octarium::runtime`, `octarium::runtime::wire`, `octarium::persistence`, `octarium::files`,
`octarium::terminal`, `octarium::ui` and `octarium::i18n`. Add a narrower target only
when it gives a useful independent filter. Events have stable dotted names such
as `runtime.process.started` and `runtime.state.changed`, rather than function
names, localized sentences or a separate `diagnostic` field for every subsystem.

## 5. Human-readable and structured records

Text is the default on both file and stderr sinks. One record is one physical
line: UTC wall time, aligned level, target, short fixed explanation, then useful
`key=value` fields. Color is allowed only on a terminal; files/redirects never
contain ANSI codes. Escape line breaks/control characters and quote values.

Illustrative output, **not current behavior or a promised Rust interface**:

```text
2026-10-26T10:14:12.358Z INFO  octarium::runtime Session runtime changed event=runtime.state.changed run=r5 service=b1 session=s7 generation=1 running->idle cause=agent_settled
2026-10-26T10:14:15.100Z WARN  octarium::runtime Retry scheduled event=runtime.retry.scheduled run=r5 service=b1 session=s7 generation=1 attempt=2 max_attempts=3 delay_ms=1000 reason=rate_limited
2026-10-26T10:14:16.200Z ERROR octarium::persistence Preferences could not be saved event=persistence.save.failed run=r5 operation=o9 reason=permission_denied retryable=false
```

In an explicitly enabled trace capture, the supplied sample instead resembles:

```text
2026-10-26T10:14:12.358Z TRACE octarium::runtime::wire Runtime event applied event=runtime.event.applied run=r5 service=b1 session=s7 generation=1 event_seq=184 source=stdout record_seq=842 kind=message_end before=running after=running
```

The full run identifier is stored in every record; short `r5` above is only an
illustration. Identity abbreviations must remain unambiguous within a capture.

A JSONL mode renders the **same safe record** with `schema_version=1`; it is not
an additional payload-rich mode. Text and JSON must pass identical privacy tests.

| Field | Scope and rule |
| --- | --- |
| `timestamp` | UTC RFC 3339 wall time; may jump. |
| `uptime_ms` | Monotonic elapsed time from logger initialization, not the first session event. |
| `level`, `target`, `event`, `message` | Required. Stable registered metadata and a fixed human explanation. |
| `run_id`, `pid`, `process_role` | Required. Random launch identity, OS process ID and `desktop` initially; PID alone is not identity. |
| `record_seq` | Required process-wide sequence allocated to each admitted record before fan-out; shared by both sinks. Gaps are possible. |
| `service_ref`, `workspace_ref`, `session_ref` | Optional opaque aliases for exact canonical identities in this run. Scope service epochs explicitly; no raw path/name/session ID. |
| `generation` | Optional runtime generation, meaningful only with its owner and session context. |
| `operation_id`, `request_ref`, `rpc_request_ref` | Optional local correlation identifiers. Preserve API-service and supervisor scopes; never collapse distinct requests just because both use sequence 1. |
| `runtime_owner_ref`, `event_seq`, `source` | Required together on runtime observation records: opaque supervisor/producer identity, its observation sequence, and `stdout`, `synthetic` or `supervisor`. Stage records carry the same identity. |
| `duration_ms`, `before`, `after`, `outcome`, `reason` | Optional typed duration, state labels and finite outcome/reason vocabulary. Unknown is absent/unknown, never invented success or false. |

Use `message` for the concise explanation and fields for variable values. The
explanation is static English engineering copy, independent of the UI locale;
there is no per-locale log catalog. Do not repeat every envelope field in prose.
A startup record captures app/build version, OS/architecture, effective logging
profile and sink health. Runtime Node/Pi versions are recorded **when already
resolved**; logging must not trigger discovery, spawn Node or inspect secrets.

### Event identity is not log-line identity

Allocate an observation sequence at the producer, scoped by run and an explicit
`runtime_owner_ref`; include session and generation as routing context. Two
supervisors can share service/session/generation values, so those fields alone
are insufficient. Carry observation metadata alongside the local runtime envelope
through receipt, worker dispatch, service routing and resource application,
including the EOF-tail path. Preserve it when routing consumes the envelope and
passes the event into `apply_pi_event_at`. Identity allocation is independent of
whether TRACE is enabled. Synthetic events receive their own producer identity
at their actual producer, including direct `apply_pi_event` callers; never
fabricate a stdout-stage record for them.

Each observation reaching a known discard route can produce a final TRACE
outcome with a finite reason. Cover worker dispatch/admission rejection and
embedded foreign-session/observation-owner rejection as well as the currently
logged supervisor/service/resource guards. Log loss still prevents treating
this as a guaranteed observation journal.

`record_seq` distinguishes emitted log records; `event_seq` connects records
about one observation. Re-observing identical upstream data gets a new observation
sequence, so this does not prove upstream event uniqueness. No new Pi RPC field,
domain business ID, replay cursor or remote protocol is introduced for logging.
An optional locally allocated message alias may be added if the source already
has safe correspondence; do not infer identity from message content or position.

## 6. Interface and safety policy

Keep the public interface small. These are proposed responsibilities, not
compiled declarations:

| Interface | Caller contract |
| --- | --- |
| `LoggingOptions` / `init_client` | Desktop captures validated options once, installs the subscriber and returns a `LoggingGuard` or explicit initialization error. No panic on conflict. |
| `LogContext` | Cheap cloneable context containing run-local opaque identity references; owners derive it from exact canonical identity, not UI labels. |
| Safe event facade | Submit a registered event and typed fields/context. Check target/level before field construction; emission never performs sink I/O or waits for queue capacity. |
| `LoggingGuard::health` | Snapshot of enabled/degraded sinks, drops, suppression and writer failure categories; contains no raw error text. |
| `LoggingGuard::shutdown(deadline)` | Stop admission and attempt bounded queue drain/flush, returning actual completed/timed-out/degraded status. |

Event definitions live beside the owning behavior and carry static target, level,
event name, explanation and an allowed field schema. They must be available
without first logging a registration event. Declarations provide an enumerable
schema inventory for contract tests/review: unique names, finite enum variants,
field types and bounds, and approved static explanations. An arbitrary caller's
`&'static str` is not itself an approved enum label or event definition. The
logging module owns validation and formatting, while each feature owns the
meaning of its event definitions. Do not create a central enum containing every
feature's business events. This is a safe instrumentation contract for reviewed
code, not a sandbox against intentionally malicious instrumentation.

The facade must not accept arbitrary `serde_json::Value`, arbitrary formatted
messages, `Debug` dumps or unrestricted `Display` errors. Permit numbers,
booleans, finite reviewed enum labels, static metadata, bounded validated version
values and opaque references. Fields are schema-checked; unknown fields/invalid
values are omitted and counted. Formatting uses the registered explanation,
not an untrusted incoming `message` field. The implementation may provide typed
macros/builders, but must not merely alias unrestricted tracing macros.

**Never include, at any level:** prompt/response text, reasoning, tool arguments
or results, file contents, terminal input/output, raw protocol frames, child
stderr, credential/config/env values, raw error chains, URLs with secrets or
backtraces. `TRACE` is more observations, not permission to disclose content.

Additional rules:

- Session IDs, workspace names, tool-call IDs and request IDs can be externally
  controlled strings. Use run-local keyed tokens or a bounded alias registry;
  do not trust a field because it is named `id`. Do not use unkeyed hashes of
  guessable paths. Never evict/reuse an alias while live records may refer to it;
  at a registry bound use a safe opaque fallback, not the raw value.
- Ordinary logs omit full filesystem/launch paths. Use capability labels,
  version, resolution source and safe I/O error category/OS code. Detailed path
  export requires a separate explicit future privacy decision.
- Error adapters map to `reason`, `retryable`, optional safe OS/status code and
  operation context. A raw error may embed a path, body or credential; blanket
  `%error`/`?error` capture is prohibited. Unknown error types remain `unknown`.
- Apply schema, escaping and record-size limits **before queue insertion**.
  Maximums: 24 fields, 128 bytes per static metadata value, 64 bytes per version
  value and 4 KiB per serialized record including envelope. Use bounded scratch
  storage; a final size check after unbounded formatting is insufficient. Reject
  or omit oversized fields rather than truncate JSON into invalid records.
  Identity conversion accepts at most 4 KiB per canonical input; oversized input
  gets an explicit unavailable reference, never a copied/dumped/truncated raw ID.
- Filtered events do not serialize payloads, allocate observation dumps or
  evaluate expensive formatting. Context tokenization remains bounded in memory.
- Span helpers must not capture function arguments automatically. Explicitly
  carry context into workers/tasks; do not hold an entered tracing span across
  `await`. Logging context is not business authority or an admission capability.

### Third-party logs and panic handling

Bootstrap may install one explicit `log` → `tracing` bridge to collect existing
dependency diagnostics. Do not also forward tracing back into log. Review the
subscriber's initialization/feature behavior; never rely on an accidental bridge.

Only facade-validated records reach application formatters. The subscriber must
separate those records by a trusted internal emission/descriptor mechanism, not
by target names or field names that any tracing call could imitate. Never
implicitly merge inherited tracing span fields into a safe record; use only the
validated `LogContext`. Test raw tracing events and parent spans with trusted-
looking targets/fields. If the chosen tracing integration cannot enforce this,
keep safe-record delivery internal and expose only reviewed tracing adapters;
do not weaken the privacy contract to fit a formatter.

Unknown dependency messages are not automatically copied to the safe sinks.
Initially emit bounded metadata-only notices for reviewed dependency targets
at `WARN`/`ERROR`, with a fixed explanation and dependency label. Discard their
raw text/fields, including inherited span attributes. Add richer dependency adapters only with field review and tests.
Do not redirect all process stderr, child streams or platform-native output into
the logger. The privacy promise applies to the unified sinks, not arbitrary
libraries writing directly to stderr.

An executable-owned panic hook may best-effort enqueue `app.panic.observed`
with a sanitized source location and context. Do not serialize the panic payload
or stack, and do not change unwind/abort behavior. Never synchronously flush on
the panic path. A panic/abort/kill or disk failure can still lose the final records;
this is not a crash-dump or audit-log guarantee. Review any chained hook's raw
stderr separately rather than treating it as safe structured output.

## 7. Filtering and configuration

Capture configuration once before workers start. The first version uses
explicit options plus environment overrides, not the business preference store;
logging must work before that store opens or recovers.

| Proposed option | Default / behavior |
| --- | --- |
| `OCTARIUM_LOG` | `warn,octarium=info`; target-prefix levels only, including `off`. |
| `OCTARIUM_LOG_FORMAT` | `text`; optional `json`, applied consistently to enabled unified sinks. |
| `OCTARIUM_LOG_DIR` | Absent: platform-local log directory below. Explicit value must be an absolute path. |
| `OCTARIUM_LOG_STDERR` | `on`; optional `off`. Redirection still works; ANSI depends on terminal detection, not delivery. |

Use a target/level filter, not arbitrary regex or payload/span-field expressions.
Validate the supported grammar, reject unsupported directives and cap input size.
Invalid configuration falls back to safe defaults with one sanitized
`logging.config.invalid` notice; never echo the original environment value.
`RUST_LOG` is not an implicit second configuration source. No hot reload or
settings persistence is required initially.

Examples after implementation:

```sh
# Daily use; file + readable stderr, INFO for Octarium and WARN for dependencies.
cargo run --locked --bin octarium-ui

# Focused lifecycle decisions, without every routing stage.
OCTARIUM_LOG='warn,octarium=info,octarium::runtime=debug' cargo run --locked --bin octarium-ui

# Detailed observation capture; private application payloads remain excluded.
OCTARIUM_LOG='warn,octarium=info,octarium::runtime::wire=trace' OCTARIUM_LOG_FORMAT=json \
  cargo run --locked --bin octarium-ui 2>octarium-diagnostics.jsonl
```

File and stderr use the same effective event filter in v1. Independent filters
or runtime diagnostics toggles can be added only when needed. Build profiles must
not compile out DEBUG/TRACE needed for release-client support.

## 8. Files, retention and failure behavior

Default proposed directories, resolved once at startup:

| Platform | Log root |
| --- | --- |
| macOS | `$HOME/Library/Logs/octarium-ui/` |
| Linux | `$XDG_STATE_HOME/octarium-ui/logs/`, otherwise `$HOME/.local/state/octarium-ui/logs/` |
| Windows, when supported by the application | `%LOCALAPPDATA%/octarium-ui/logs/` |

These are new log locations, not established metadata-store locations.
`OCTARIUM_UI_DATA_DIR` continues to select application data only; do not silently
move logs with a workspace or write them into a repository, bundle or Pi history.
If no safe user location can be resolved, disable the file sink and report
degraded health; do not fall back to the working directory or an installation
folder. `OCTARIUM_LOG_DIR` is the explicit testing/support override.

Each launch gets a distinct `run-<UTC>-<pid>-<random>/` directory, including a
run identifier in its startup record. No two processes append to the same file.
The active file is `client.log` or `client.jsonl`; rotate **before** exceeding
10 MiB, keeping the active file plus at most three rotated files per run.
Changing format on a new launch cannot mix text and JSON in one file.

Retention cleanup runs at startup and periodically on the file worker:

- delete inactive owned run logs older than 7 days, then oldest inactive runs to
  target at most 200 MiB under the log root;
- never delete another active run; use an actual process-held lock/lease, not
  PID existence or an indefinitely persistent marker alone;
- the 200 MiB root budget is a cleanup target, **not** a hard global bound when
  multiple processes are active or cleanup fails; each active run has at most
  40 MiB of retained log content when rotation succeeds; lock/directory overhead
  is outside that content budget, and rotation must not copy whole log files;
- operate only on recognized logger-owned files/directories, never follow
  symlinks/reparse points outside the selected root, and tolerate stale locks,
  partial final records and interrupted rotation without touching user data.

Before rotation, make room by deleting the oldest owned segment. If deletion,
rename or replacement fails, stop file admission and mark that sink degraded
rather than continuing to grow active files or creating unbounded temporary
segments. Root cleanup failures are reported through health/another healthy sink
and cannot promise removal of old content. Bound temporary metadata files and
clean recognized leftovers; filesystem overhead is not a hard byte quota.

Prefer Unix directory mode `0700` and file mode `0600`; on Windows use a per-user
location and verify inherited access. Logs are not encrypted and are not safe to
publish by default. No automatic upload is allowed.

### Nonblocking producers and bounded loss

Use independent file and stderr workers/queues so a blocked redirected stderr
cannot starve file delivery. Queueing/serialization have bounded CPU/memory cost;
no producer opens, writes, rotates, flushes or waits on a sink. No unbounded
queue, recursively logged failure or blocking send is permitted.

Initial per-sink budgets: **256 normal records + 64 reserved WARN/ERROR records**,
plus at most one in-flight write. Each record is at most 4 KiB. Reserve capacity
rather than claiming critical logs cannot be lost. A saturated critical queue
still drops; WARN/ERROR are not subject to intentional sampling, but they have no
absolute delivery guarantee. If queues are drained with priority, document the
possible reordering and preserve `record_seq`; file order is not event causality.

Track known losses by sink, level and cause: queue rejection, confirmed write
failure and queued records abandoned at shutdown. Track in-flight delivery
separately: a blocked or partially completed write may have an **indeterminate**
outcome and is not an exactly known dropped record. Health/shutdown snapshots
report known counts plus pending/in-flight/indeterminate status; they do not
promise exact delivery totals after a timeout. Emit a bounded
`logging.records.dropped` summary when a sink can make progress, and expose
counts through `health` even if no sink is writable. Do not enqueue an endless
series of summaries into the already-full queue.
A failed sink remains degraded for the launch in v1; no automatic reopen/retry
loop. Other healthy sinks continue. No synchronous stderr fallback is allowed
on session/UI/runtime paths, including ERROR paths.

Periodic flushing targets at most one second of buffered records in normal
operation. It is not a one-second durability guarantee: OS buffering, blocked
I/O and sudden termination remain possible. No per-record `fsync` is required.

### Intentional noise reduction

- First reduce noise semantically: only real state changes have INFO summaries;
  unchanged application stages are TRACE and remain distinct observations.
- Do not globally deduplicate equal text. In focused TRACE mode, preserve every
  admitted selected stage record until queue loss occurs, with explicit counters.
- Recurrent advisory WARN sites such as malformed-input notices may use a
  reviewed limiter: first event immediately, then a summary per 10-second window
  and a recovery summary. Key by event/reason/owner context, never by payload.
  Include count and first/last observation time. Bound limiter cardinality and
  emit an overflow aggregate. Terminal operation failures are not coalesced.
- Distinguish `suppressed_count` from queue/write `dropped_count`. Neither a
  missing line nor a counter gap is evidence that a business event did not occur.

## 9. Bootstrap and shutdown lifecycle

1. Executable captures/validates logging options, prepares local sinks and
   installs one subscriber before creating GPUI or application workers.
2. Retain `LoggingGuard` at executable lifetime, outside the window closure.
   A window, workspace, Backend host or session must not own/drop the logger.
3. Initialization conflicts return an explicit error; never replace somebody
   else's subscriber or panic. Desktop records degraded availability through an
   available safe channel. File failure alone must not prevent application use.
   Do not silently claim the unified logger initialized after a conflict.
4. On normal application exit, finish existing business shutdown/persistence and
   Pi/PTY cleanup first while logging remains available. Once producers are
   stopped, close logging admission and drain/flush with a **500 ms total** budget
   shared across both sinks, off the UI/runtime worker paths.
5. A shutdown timeout returns a snapshot distinguishing confirmed writes,
   queued abandonment and indeterminate in-flight delivery, then abandons
   waiting. Freezing admission and inspecting health must not acquire a lock
   held across writer I/O. Never unconditionally join a blocked writer. `Drop`
   is best-effort/nonblocking, not guaranteed flush. Process exit can still
   discard queued records.

Tests use scoped/injected recording writers and clocks, not repeated global
initialization. Process-global subscriber/bridge/exit tests run in isolated
subprocesses. Avoid adding a production test-only support facade or reverse
consumer dependencies merely to share fixtures.

## 10. Migration and compatibility

| Stage | Change | Required evidence |
| --- | --- | --- |
| P1: Logging foundation | Implement the headless owner, safe facade, filter/formatters, queues/health, local files/retention, bootstrap ownership and shutdown | Public-interface tests and native GUI launch with persistent file creation; no business behavior changes |
| P2: Runtime migration | Replace Pi's output sink and Backend calls with semantic summaries plus DEBUG/TRACE stages; carry observation IDs through receipt/rejection/application and synthetic paths | Existing lifecycle/backpressure tests retained or strengthened; correlation, privacy and state-semantic controls |
| P3: Remaining client emitters | Migrate startup, durable persistence, terminal/files, i18n and paint failures according to actual owner/severity; apply bounded advisory policies where necessary | Owner regressions; no raw UI/child/error data in safe sinks; no per-render spam |
| P4: Operational acceptance | Update capture guidance and crate/code-index/engineering navigation after implementation, document schema and configuration, run default and stress scenarios | All acceptance items below plus separate platform evidence |

These are implementation gates, not completed milestones. P1 must not be called
"unified logging complete" while runtime JSON remains an uncontrolled parallel
sink.

The old `octarium.runtime` envelope is a documented diagnostic format. Migrate its
emitters and capture guidance together: JSONL v1 uses `schema_version`, stable
`event` and context fields; it does **not** silently retain the old `jq` selector.
Document a field/stage mapping for support readers. No legacy JSON dual-write is
recommended: that would reintroduce duplicate output and independent queue loss.
The unconditional old emitter has since been removed; the current contract now
records retirement and the capture gap. New capture guidance must wait for actual
Desktop/runtime integration.

Keep child stderr/malformed records and user-facing conversation diagnostics on
their current product route. The migration may add safe metadata about their
occurrence, but must not change transcript contents, replay, error visibility,
request custody, cancellation, generation admission or settlement authority.

## 11. Acceptance and verification plan

All items are **pending**. Validate through the public interface and composed
owners; unit tests live under external child `tests` modules per the
[test placement contract](../../docs/spec/engineering/testing-guidelines.md).

- **Readable/default:** startup → workspace → prompt → settle → close produces a
  short meaningful INFO timeline. A fixture with 10,000 stream updates adds no
  per-update INFO records. Tool/message completions without lifecycle changes do
  not reproduce the supplied INFO-level spam.
- **Levels/filter:** each severity, target prefix, specific override, `off`,
  invalid grammar, missing/oversized env value and release-build DEBUG/TRACE;
  disabled events do not evaluate expensive field constructors.
- **Record parity:** text and JSON share event/identity/severity/field values;
  JSON is independently parseable per line, text/redirects have no injected
  newline or ANSI sequence, schema/size bounds hold for Unicode edge cases.
- **Privacy:** seed prompts, tokens, arbitrary session/request IDs, paths, raw
  error strings, stderr, malformed frames and third-party fields with sentinels;
  none appear in either sink at any level. Test unknown event/field/value paths,
  panic metadata, context alias bounds and startup invalid-option notices.
  Raw tracing events and inherited spans imitating trusted targets/fields cannot
  bypass safe-record validation. Field count, construction buffers and identity
  conversion reject oversized inputs without unbounded logging-side allocation.
- **Identity:** two services with the same request sequence, two supervisors
  with `gui-1`, session restart, stale generation, EOF-tail and synthetic apply
  remain distinguishable, including two runtime owners sharing service/session/
  generation values. One observation's stages correlate through consumed
  envelopes and all known discard routes; unrelated equal messages are never
  merged. No synthetic stdout receipt is invented.
- **Backpressure:** block each writer separately; producers, stream forwarding,
  abort, settlement, stop/reap, restart and UI action completion continue. Assert
  record and memory bounds, critical reserve behavior, visible known loss counts
  after recovery, explicit indeterminate in-flight status at timeout,
  healthy-sink independence and nonrecursive summaries.
- **Noise controls:** limiter windows/recovery/cardinality bounds have a fake
  clock; terminal failures remain distinct; suppression and loss counts differ.
- **Filesystem:** missing/unwritable directory, disk-full/write failure, per-run
  size limits, age/budget cleanup, two active processes, stale locks, symlinks,
  interrupted rotation, format changes and per-user permissions.
- **Lifetime:** GUI startup logs before service construction, one global
  subscriber/bridge, conflict handling, clean flush, blocked writer timeout,
  panic/forced-exit best effort. Normal shutdown completes within its total
  logging budget without blocking business shutdown.
- **Architecture:** logging's complete dependency graph is GPUI-free; Domain/API
  remain unchanged; shared-layer allowlists permit only reviewed dependencies.
- **Native client:** on each advertised platform, installed GUI launch without a
  terminal creates readable logs in the documented location; restart/rotation
  and close flush are checked. Virtual UI tests are not a substitute.

After creating the crate, scope the root README gates to affected packages:

```sh
cargo fmt --all -- --check
cargo check -p octarium-logging -p octarium-pi -p octarium-backend -p octarium-desktop --all-targets --locked --offline
cargo clippy -p octarium-logging -p octarium-pi -p octarium-backend -p octarium-desktop --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-logging -p octarium-pi -p octarium-backend -p octarium-desktop --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-ui-framework --test architecture --test ui_architecture --locked --offline -- --test-threads=1
```

Add the actual UI/i18n owner checks as P3 changes them; run workspace gates before
final integration acceptance. These commands cannot run against this proposal's
not-yet-existing crate and are not evidence of a pass. Offline checks require the
locked cache; native filesystem and installed-app checks remain separate.

## 12. Future remote seam and rejected alternatives

The record already has schema version, process role, run identity and explicitly
scoped correlation. A future host can initialize its own local logger without
importing Desktop or GPUI. Future remote logs must preserve origin identity and
supply their own host/run scope; local monotonic clocks and sequences must never
be compared as a global timeline. Log forwarding/authentication/consent, cross-host
correlation and remote retention require a separate design and threat review.

Do not expose a speculative public remote sink trait or network exporter now.
File and stderr are real local output variants, so their writer seam can remain
private and testable until a second external consumer requires more.

Rejected for this delivery:

- **Only prettify existing JSON:** leaves level, persistence, safety and loss
  policies fragmented across owners.
- **Each crate initializes its own logger:** loses lifecycle ownership and
  consistent configuration; risks duplicate subscribers and output.
- **Unrestricted tracing macros and raw error formatting:** convenient but does
  not preserve the current payload-exclusion promise.
- **Synchronous ERROR fallback:** a blocked terminal/disk can stall precisely the
  cancellation or shutdown path needed for recovery.
- **Unbounded queues or "never lose errors" claims:** incompatible with bounded
  resources and nonblocking producers under permanently blocked I/O.
- **Global text deduplication:** can hide different observations and business
  failures while making diagnosis less reliable.
- **Full distributed observability stack now:** adds operational and privacy
  scope without a current remote execution requirement.

## Sources and design decisions

Repository sources above describe the inspected implementation, not a completed
migration. Proposed defaults—INFO timeline, 4 KiB records, queue reserves,
10 MiB × 4 per run, 7-day/200 MiB cleanup target, one-second periodic flush and
500 ms shutdown budget—are explicit initial design choices. Validate them under
real client load before treating them as accepted operational guarantees.

Foundation references consulted:

- [tracing 0.1.44](https://docs.rs/tracing/0.1.44/tracing/): events/spans,
  subscriber filtering and async span ownership.
- [tracing-subscriber target filtering](https://docs.rs/tracing-subscriber/0.3.23/tracing_subscriber/filter/targets/struct.Targets.html): target-prefix/level filtering rather than dynamic field predicates.
- [subscriber initialization](https://docs.rs/tracing-subscriber/0.3.23/tracing_subscriber/util/trait.SubscriberInitExt.html): process-global initialization conflicts and optional log bridge behavior.

Those references do not establish Octarium-specific async I/O, privacy, rotation,
retention or bounded flushing. Those are the logging module's responsibilities
and must be verified by the acceptance tests above.
