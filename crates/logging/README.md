# octarium-logging

Standalone, headless local logging, now explicitly injected by Desktop into
Pi/Backend/UI owners and by the daemon into its backend runtime. The owned
logging scope has passed independent correctness/privacy and coverage review; **whole-product, release, native and original index
gates remain open**. The task is [archived at the user's request](../../.archive/unified-client-logging/archive-note.md),
with the agreed [logging-only test acceptance](../../.archive/unified-client-logging/daily-output.md#logging-only-acceptance) passed.
See the historical [delivery and limitations](../../.archive/unified-client-logging/delivery.md)
and per-event [coverage matrix](../../.archive/unified-client-logging/instrumentation.md#12-current-r7-branch-reconciliation--review-pending).
The legacy `octarium.runtime` emitter stays retired; child transcript diagnostics
remain separate and unchanged.
No network, telemetry, automatic AI analysis, GPUI or Domain dependency.
Rust 1.89+ is required for standard-library file locks.

## Start here

| Module | Ownership |
| --- | --- |
| [lib.rs](src/lib.rs) | Public facade and compiled usage example |
| [event.rs](src/event.rs) | Static owner-local schemas, bounded safe field builders, severity |
| [identity.rs](src/identity.rs) | Run-local scoped HMAC references and explicit context |
| [options.rs](src/options.rs) | Daily/development policy, environment capture, build identity, retention |
| [diagnostic.rs](src/diagnostic.rs) | Finite diagnostic scopes and duration controls |
| [runtime.rs](src/runtime.rs) | Independent instances, optional tracing adapter, health and shutdown |
| [delivery.rs](src/delivery.rs) | Nonblocking bounded admission and per-output accounting |
| [storage.rs](src/storage.rs) | Paired segments, run manifests, active leases and owned-file cleanup |
| [advisory.rs](src/advisory.rs) | Opt-in, bounded ten-second WARN coalescing |
| [AI analysis contract](docs/analysis.md) | JSONL v1 fields, evidence and completeness interpretation |
| [runnable example](examples/client.rs) | Headless usage without installing a global subscriber |

Design history: [archived unified logging plan](../../.archive/unified-client-logging/design.md).

## Using the interface

```rust
use std::time::Duration;
use octarium_logging::{start, EventSpec, FieldSpec, FieldKind, Level,
    LoggingOptions, LogContext};

static SAVED: EventSpec = EventSpec::new(
    "octarium::files", Level::Info, "files.save.completed", "File save completed",
    &[FieldSpec::new("duration_ms", FieldKind::Unsigned)],
);

let guard = start(LoggingOptions::new().with_stderr(false))?;
let logger = guard.logger();
logger.emit(&SAVED, &LogContext::new(), |fields| {
    fields.unsigned("duration_ms", 12);
});
let report = guard.shutdown(Duration::from_millis(500));
# Ok::<(), octarium_logging::InitError>(())
```

`start` owns one independent logger and does not touch global tracing state.
`init_client` additionally installs one global `SafeTracingLayer`; a conflicting
subscriber returns `InitError::SubscriberAlreadySet`, never replaces it or panics.
Tests/embedded consumers can attach `logger.tracing_layer()` to their own registry.
No implicit `log` bridge or panic hook is installed.

Safe records deliberately use direct internal delivery: raw tracing messages,
errors and inherited span fields are not formatted. The tracing adapter records
only a fixed metadata-only notice for reviewed dependency families, currently
`gpui` and `alacritty_terminal`, once per family per run. Other raw tracing events
are ignored and counted. This is the design's privacy-preserving fallback, not
an unrestricted tracing-macro re-export.

Keep the guard at executable scope. Clone `Logger` into workers; handle clones
never close the logger. Emitters have no sink I/O and never wait for queue space;
short control/queue lock contention also drops rather than stalls emission.
`EmitOutcome::Submitted` means at least one output queue accepted the record,
**not persisted delivery**. `NotAccepted` means no output admitted it (disabled,
failed, full or contended); inspect health for per-output outcomes. Do not retry
business effects because logging was not admitted. Filtered,
suppressed and closed events do not call the field-construction closure.
Caller code inside that closure is responsible for remaining bounded and free
of side effects/I/O.

Use `logger.is_enabled(&SPEC)` before optional observation work that cannot
fit inside the field closure. It is a nonblocking, side-effect-free policy
hint: closed, filtered or contended diagnostic control returns false. It
does not validate schemas or guarantee output admission; `emit` rechecks
policy. Never gate business effects on this hint.

### Safe schemas and context

Serde derives handle typed records and enum configuration decoding; existing
JSON spellings remain compatible. Reviewed static labels/event names are borrowed,
opaque references retain their transparent representation, and both record and
manifest serialization use bounded writers. These implementation simplifications
do not introduce a public arbitrary-`Serialize` payload interface.

Definitions are static, owner-local and reviewable with `EventSpec::validate`
and `fields`. Keep an owner's definitions in an enumerable static inventory and
check name uniqueness with `validate_inventory` when integrating it; there is no central business-event
enum or unbounded global schema registry. Source review remains necessary:
this is not a sandbox against intentionally malicious instrumentation.

Allowed fields: unsigned numbers, booleans, enumerated labels, bounded version
values, references and validated event names. No arbitrary message string, JSON,
`Display` error or `Debug` payload API exists. Invalid/duplicate/unknown fields
are omitted and counted. Bounds: 24 fields, 128-byte metadata/labels, 64-byte
version values and **4 KiB per rendering including envelope/newline**. Bounded
serialization rejects an oversized record rather than writing truncated JSON.

Never log message/file/terminal content, credentials, raw provider errors, child
stderr, protocol frames, environment values, full paths or backtraces at any
level. Version-shaped values are still caller-reviewed metadata, not a universal
secret detector. Finite error `reason`, `retryable`, safe code and `action` labels
belong to each owner schema; the library never formats unknown error chains.

Use `logger.reference(kind, scope, canonical)` for externally controlled IDs.
It uses a random per-instance HMAC key, domain-separated identity kinds and
optional parent scope. References are stable inside one run, not across runs;
inputs over 4 KiB return `None`. No raw input/identity registry is retained.
Supply the exact service/epoch/supervisor scope for request IDs. Use
`LogContext::with_observation(owner, sequence, source)` to connect event stages;
allocate sequences at producers independently of filtering. Context is explicit,
not inherited from ambient spans and not an admission/authorization capability.
`session_identity()` projects only service/workspace/session references; producer,
observation, generation and operation remain distinct. `LogScope::with_origin`
carries reviewed logging-only Interactive/Restore origin across explicit capture;
it is not serialized into JSONL v1 or used for business admission.

## Output and storage

Each launch writes:

```text
<log-root>/<daily|development>/run-<timestamp>-<pid>-<random>/
  owner
  active.lock
  run.json
  segment-00000001.log
  segment-00000001.jsonl
```

Text includes UTC time, level, target, fixed English explanation, primary context,
event fields/name and record number. Text uses `operation_id` for operation
identity and `action` for the structured `operation` field (unless an independent
`action` field exists). A request equal to the operation reference is printed once.
Known successful command/prompt/restore records omit their uninformative text
reason/kind/phase/effect defaults; JSONL v1 keeps all original keys and values.
Segment headers identify the run. JSONL is
one complete safe record per line, with additional context for analysis. Interactive stderr uses tracing-style ANSI only when captured TTY/color policy permits.
Files and redirected Auto stderr remain ANSI-free. Files and stderr receive the same effective event filter. Text/JSONL
use a shared ordered queue and segment lifecycle; stderr has its own worker/queue
so a blocked terminal does not starve disk output. A blocked filesystem can
still stall both paired representations; a confirmed failure of one rendering
stops that rendering without deliberately stopping the other.

| Profile | Default base level | Maximum age | Root cleanup target | Run rolling content |
| --- | --- | --- | --- | --- |
| Daily (all builds by default) | `warn,octarium=info` | 7 days | 200 MiB | 40 MiB |
| Development (explicit) | `warn,octarium=debug` | 3 days | 300 MiB | 100 MiB |

Budgets combine text, JSONL and the reserved manifest space. Segment groups use
10 MiB combined by default. Oldest groups are deleted before reserving room for
a new group, so usable content may be below the run maximum. Rotation continues
recording new events; it does not stop at the lifetime byte total. Retention
age is a maximum, not a guarantee: capacity may delete younger inactive runs.
Active leases prevent cleanup of other running instances. Root totals are cleanup
targets, not hard multi-process quotas. Unknown files/directories and symlinked
runs are not recursively deleted. Cleanup candidate/child inventories are bounded;
oversized or unreadable inventories are skipped/reported, so cleanup is best effort.

Default roots:

- macOS: `$HOME/Library/Logs/octarium-ui`.
- Linux: `$XDG_STATE_HOME/octarium-ui/logs`, otherwise `$HOME/.local/state/octarium-ui/logs`.
- Windows policy: `%LOCALAPPDATA%/octarium-ui/logs` (not native-verified here).

No cwd/install-directory fallback and no coupling to `OCTARIUM_UI_DATA_DIR`.
Unix owned directories/files use 0700/0600. Windows relies on per-user inherited
permissions and rejects encountered reparse-point candidates. Logs are not
encrypted or automatically safe to publish. The selected parent root is trusted;
the library is not a security boundary against a hostile same-user process
replacing filesystem ancestors concurrently.

## Configuration and temporary diagnostics

`LoggingOptions::new()` does not read the environment. Executable bootstrap may
explicitly use `from_environment()`; fallible builders return safe error enums.

| Variable | Values |
| --- | --- |
| `OCTARIUM_LOG_PROFILE` | `daily` (default), `development` |
| `OCTARIUM_LOG` | At most 32 comma-separated target-prefix/level directives, up to 2048 bytes; `off,error,warn,info,debug` |
| `OCTARIUM_LOG_DIR` | Absolute root override, before profile subdirectory |
| `OCTARIUM_LOG_STDERR` | `on` (default), `off` |
| `OCTARIUM_LOG_DIAGNOSTIC` | Comma-separated `startup,sessions,wire,workspace,files_terminal,ui_performance` |
| `OCTARIUM_LOG_DIAGNOSTIC_LEVEL` | `debug` (default), `trace`; requires scopes |
| `OCTARIUM_LOG_DIAGNOSTIC_SECONDS` | `1..3600`, default 900; requires scopes |

No `RUST_LOG`, regex/field expressions, persisted preference, format switch or
hidden indefinite TRACE. Invalid env values fall back without echoing their raw
contents. Base TRACE is rejected: use a timed diagnostic instead. Runtime code
can call `start_diagnostic`, `renew_diagnostic`, `end_diagnostic` and
`diagnostic_status`; reconfiguration preserves an active deadline, explicit renewal
may extend it by at most one hour from now. Sessions excludes the wire scope, so
protocol TRACE requires explicit selection. Filtering enforces expiry immediately;
a control worker records it without depending on a subsequent business event.
Restart never restores the temporary configuration. No pre-diagnostic flight
recorder exists. The library cannot capture business state snapshots itself;
composing clients must log their safe snapshot when opening diagnostics.

`BuildInfo` accepts validated version/source metadata and explicit `Compilation`
and `Distribution`. Unknown is the default; the library does not guess application
identity from its own build flags, run Git or perform Node/Pi discovery.
`ProcessRole` defaults to `Client`; an executable that owns a different process
role may select `Daemon` explicitly. The selected role is recorded in every
JSONL envelope.

## Health, loss and shutdown

Each delivery queue is bounded to 256 normal records plus 64 reserved WARN/ERROR
slots, plus one in-flight record. Normal and critical events retain FIFO queue
order, though producers may allocate sequence numbers before other threads
complete admission. There is no guarantee of error delivery under saturation.
Health separates queue/contention drops, invalid data, suppression, accepted,
written, queued abandonment, pending, in-flight I/O and indeterminate partial
writes. `written` means `write_all` succeeded, not durable `fsync` storage.
Snapshots during activity are not a transactionally consistent ledger.

Optional `EventSpec::with_advisory_limit` is valid only for recurrent WARN sites:
first observation immediately, then a ten-second aggregate with count and
first/last uptime. It is keyed by static event and safe context, not payload;
callers needing separate reasons should use separate schemas. At most 256 keys
are retained, with overflow counted. ERROR/terminal failures must not opt in.
Known delivery loss produces a rate-bounded summary when queues have headroom;
missing summaries do not replace health counters. Failed sinks stay failed for
the launch; no synchronous fallback/retry loop is installed.

`shutdown(budget)` caps total waiting at 500 ms, closes admission, drains outputs,
and returns completion plus actual health. Call it only after business workers
have stopped. Completion includes final file manifest publication and lease
release, not just an empty queue. A blocked writer is never unconditionally joined;
queued records are abandoned on timeout and in-flight delivery remains unknown.
`Drop` merely closes admission; it does not promise a flush or wait for I/O.
Periodic file flushing/manifest updates target one second, not crash durability.

## Verification

From the workspace root (see the [root gates](../../README.md)):

```sh
cargo fmt -p octarium-logging -- --check
cargo check -p octarium-logging --all-targets --locked --offline
cargo clippy -p octarium-logging --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-logging --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-logging --doc --locked --offline
cargo test -p octarium-logging --release --all-targets --locked --offline -- --test-threads=1
cargo tree -p octarium-logging -e normal,build,dev --locked --offline
cargo run -p octarium-logging --example client --locked --offline
```

[Client tests](tests/client_logging.rs) cover public safe output, privacy,
correlation, profiles, diagnostics and degraded startup. [Global tests](tests/global_installation.rs)
use a subprocess for installation conflicts. Internal tests cover bounded blocked
writers, shutdown timeout, advisory limits, schemas, paired rotation and live-run
cleanup. These are library/local-filesystem evidence only, not installed-app,
GUI/provider, Linux or Windows native acceptance. Desktop/runtime migration,
UI controls, packaging provenance injection and application-level snapshots remain
separate work.

## Application injection and terminal styling

Desktop bootstrap initializes `init_client` before services, retains one guard,
and passes cloned `Logger` handles through `RuntimeDependencies` and concrete
feature factories. `ui-app` final root close attempts its final business event
before an off-UI, independently bounded logging phase. A take-once guard is shared
with the bootstrap fallback. OS quit/crash/kill paths are not guaranteed flushes.

This is currently a safe schema facade with direct bounded delivery queues;
`SafeTracingLayer` is the ambient dependency adapter, **not** the main event
routing pipeline. Raw `tracing::fmt` is deliberately not installed: inherited
span fields/error strings must not bypass reviewed payload construction.

`ColorChoice::Auto` (default) captures stderr TTY state once at start. Nonempty
`NO_COLOR` and `TERM=dumb` disable colors; explicit `Always`/`Never` select policy without global mutable state.
TTY is mandatory even for Always; it never overrides redirection or disable variables. TRACE=purple, DEBUG=blue,
INFO=green, WARN=yellow, ERROR=red; timestamp/target/equals are dim and keys italic.
Message/value bytes are not recolored. Plain `.log` and JSONL remain unchanged;
ANSI rendering has a separate 8 KiB bound and falls back to bounded plain text.
`record::color_tests` proves ANSI removal preserves the exact safe line and all
five levels; runtime tests prove colored stderr cannot contaminate persistent files.

## Safe macros and explicit operation scopes

Macros are convenience over **the same direct safe facade**, not raw tracing
formatting. Owner-local declarations generate definitions and inventory together:

```rust
octarium_logging::events! {
    pub static INVENTORY = {
        pub DONE: Info, "octarium::app", "app.example.done", "Operation completed", {
            "duration_ms" => Unsigned,
            "outcome" => Label(&["completed", "cancelled"])
        };
    }
}
octarium_logging::validate_inventory(INVENTORY).unwrap();
```

A shared reviewed field slice can be used as `[RESULT_FIELDS]`; recurrent WARN
schemas may append `advisory true` after the fields. Inventory validation remains
required. Stable event names, fixed levels, finite labels and all privacy bounds
are unchanged. Severity convenience never overrides a schema's severity.

```rust,no_run
# use octarium_logging::{EventSpec, FieldKind, FieldSpec, Level, LogContext, LogScope, LoggingOptions};
# static DONE: EventSpec = EventSpec::new("octarium::app", Level::Info, "app.example.done", "Operation completed", &[FieldSpec::new("duration_ms", FieldKind::Unsigned), FieldSpec::new("outcome", FieldKind::Label(&["completed", "cancelled"]))]);
let guard = octarium_logging::start(LoggingOptions::new())?;
let scope = LogScope::new(guard.logger(), LogContext::new());
scope.run(|| {
    octarium_logging::info!(&DONE,
        duration_ms = unsigned(12), outcome = label("completed"));
});
// Explicit capture at a task, callback or channel boundary, never automatic inheritance.
let captured = scope.run(LogScope::capture).expect("inside explicit scope");
let future = captured.instrument(async {
    octarium_logging::event!(&DONE, duration_ms = unsigned(15));
});
# drop(future);
# Ok::<(), octarium_logging::InitError>(())
```

`LogScope::run` restores its caller on return/unwind without a TLS borrow around
user code. Use `instrument` for async work: the wrapper installs/restores context
for **each poll**, before returning Pending/Ready or unwinding. It never holds an
entered thread-local guard across await. Captured scopes can move threads; the
wrapped future remains Send only if its underlying future is Send. Nesting and
interleaved futures do not install context outside their own poll. This is a
small logging-only capture, not a runtime/task registry or business capability.

`event!(&SPEC, |fields: &mut EventFields| { ... })` retains the existing builder
for conditional fields. The shorter syntax uses safe builder method names:
`unsigned`, `boolean`, `label`, `reference`, `version`, `event`. No `%`, `?`, raw
error strings, arbitrary message or Serialize payload syntax is introduced.
`event!(logger: &logger, context: &context; &SPEC, ...)` remains available for
adapters where an operation scope is inappropriate. Metadata expressions are
bound once; field expressions/closure construction run only if the safe facade
actually invokes its lazy field builder. Missing scope returns
`EmitOutcome::MissingScope`, severity mismatch returns `LevelMismatch`; neither
initializes a writer, evaluates fields or prints a fallback.

External `tests/scoped_macros.rs` covers hygiene, inventory/level checks, lazy/once
semantics, nested panic restoration, async await/interleaving/thread migration,
explicit channel/callback capture and safe paired-output identity. Production
adoption starts with Desktop bootstrap/inventory and Backend original runtime
completion/persistence inventory; this does not imply the outstanding catalog
coverage gaps or native acceptance have been completed.

### Current-owner diagnostic observations

`Logger::diagnostic_observation` returns an owned, consistent generation + optional
active status/scopes/level + opaque diagnostic operation from one control lock.
Successful new start/reconfiguration advances the instance-scoped generation;
repeating an identical active configuration and renewal retain it. Reconfiguration
does not extend expiry. End/expiry remove active status and do not request snapshots.
`diagnostic_is_current` can revalidate immediately before best-effort emission.

RuntimeService observes a relevant latest generation once per service at its next
ordinary drain/pump, **before routing that pump's events**. It does not wake/spawn
runtime work or issue Backend queries. Rapid changes may coalesce; no next pump,
expiry, filters or queue loss can explain missing snapshots. UI/Desktop and Backend
use the same logger-derived diagnostic operation; ownership/service refs remain
separate. Writer snapshots expose only already-known admitted/persisted revisions,
patch counts and retirement phase. UI-performance unknown counters remain omitted,
not zero. This is not an immediate synchronized all-owner snapshot or control bus.

`is_valid_version` is the shared pure bounded version-shape validator used by
`EventFields::version` and Pi's cached-version admission. It is not a secret
classifier or permission to log arbitrary strings. Invalid/absent cached versions
are omitted before field construction; the field builder still validates again.
