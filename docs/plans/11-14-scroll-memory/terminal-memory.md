# Terminal memory: first safe tranche

**Status (2026-11-15): implemented; isolated functional checks pass. Physical
footprint below 500 MB and native A/B acceptance remain open.** This tranche
neither truncates scrollback nor rewrites the grid renderer or conversation
reader. Baseline: `159cba04b8e6491735a3ef0a0970bec19e97404f`, worktree branch
`perf/ui-memory-20261115`. The currently running user UI is not this candidate;
no measurement of it is a before/after result.

## Ownership and invariants

- `ui-terminal::memory` captures `OCTARIUM_TERMINAL_MEMORY=1` once. Normal
  startup has no diagnostic timer, registries or capacity scans. The client
  terminal host emits a fixed numeric `terminal-memory MemorySnapshot { ... }`
  to stderr every five seconds only when enabled. No terminal/chat content,
  titles, paths, input, native locator or credentials are emitted. The API is
  also callable by synthetic fixtures; it never locks an emulator.
- Controller samples run off the UI thread, at most once per five seconds.
  Protocol capacities are scanned at most once per five seconds **per holder**
  when adopting a frame. Counts/release update immediately; capacities can be
  sampled from an earlier frame. A busy sample is omitted, not a blocking UI
  read. `oldest_controller_sample_ms` exposes controller sample age. Samples
  across threads are not one atomic process census.
- Hide drops the mailbox's frame and rejects an in-flight publish without
  revoking its permanent mount. The native grid drops only its display Arc;
  tiny identity/dimensions/cursor/mode facts retain input, geometry ACK, stroke
  reset and IME custody. Native notice/visibility property order is tolerated.
  Existing pending operations and original receipts are neither cancelled nor
  replayed. Marked composition pins display until the actual commit/end.
- Show explicitly requests a new controller capture even when no output arrived,
  including a hide/show between worker turns. Generation, mount, native parent,
  input sequence and pending geometry identities do not change. Fresh complete
  snapshots still use the existing bounded latest-frame mailbox protocol.
  On observer settlement, one final controller capture is retained because its
  emulator is about to be removed and is no longer reconstructible; native and
  mailbox copies still release while hidden. Showing a settled terminal advances
  the existing frame sequence so a native show delivered before mailbox refill
  cannot lose the final frame to NSH's equal-notice suppression.
- `service::terminal_agents` publishes an immutable Arc/revision only for each
  changed run, and queries reuse it. The aggregate event still publishes when
  any run changes. Identical semantic `observer.state` was already ignored and
  remains ignored; no heartbeat/chat-copy claim is made. Changed final settlement
  is published to its reporter **before** bounded settled-history eviction.
  Overflow/lifecycle mailboxes and distinct restart run identity are unchanged.

## What the counters mean (and do not mean)

| Counter / limit | Meaning and boundary |
| --- | --- |
| controllers / display-active controllers | Opt-in controller workers sampled; display count may lag by one sample period |
| native hosts / visible native hosts | Retained native hosts; visible means requested display demand (includes composition pins), not WindowServer occlusion |
| native / mailbox frame references | Display holders, **not distinct allocations**; both can point at the same Arc |
| active-grid rows, columns sum, history rows | Public Alacritty `Dimensions` of the currently active grid; alternate/primary inactive grid is not exposed by a supported API |
| active-grid logical cell bytes estimate | `(screen + history rows) × columns × size_of::<Cell>()`; excludes row/spare capacities, inactive grid, combining/hyperlink extras and allocator overhead; not actual heap |
| capture Vec capacity bytes | Actual Rust Vec capacity × `size_of::<Indexed<Cell>>()`; excludes shared cell extras, Arc/object headers, allocator overhead, temporary/consumer-held old captures |
| protocol Vec / text capacity reference sums | Actual sampled Vec/String capacities, including cells and override vectors; **summed per holder**, can double count shared Arc storage, excludes object/allocator/native resources and transient copies |
| parser sync pending bytes | Public `Processor::sync_bytes_count()` mirrored at parser loop boundaries; sampled, not live credit authority |
| parser reserved bytes estimate | VTE 0.15.0 allocates a 2 MiB sync Vec per live parser. This is source-derived requested reservation, **not measured capacity, committed pages, RSS or exact heap**; private capacity has no accessor |
| current hard limits (unchanged) | Protocol `MAX_CELLS=32,768`, total cell UTF-8 text `MAX_FRAME_TEXT=1 MiB`, per-cell UTF-8 ≤1 KiB; these are payload bounds, not heap caps. VTE sync pressure flush 128 KiB / deadline 150 ms; 256 KiB unparsed transport window is not a memory cap |
| history/capacity unavailable | Alacritty raw `Storage` and row Vec capacity, inactive grid and VTE private sync Vec capacity are intentionally **not** exposed or read through layout/serialization tricks. Controller uses unchanged `Config::default()` (10,000 history rows), not preallocated history nor a process-memory promise |

Dependency evidence: installed, locked `alacritty_terminal` **0.25.1**
`src/grid/mod.rs` (`Dimensions`, private `Grid::raw`), `src/term/mod.rs`
(`grid`, private inactive grid, `Config::default`), `src/term/cell.rs`
(`CellExtra` sharing); **vte 0.15.0** `src/ansi.rs` (`SYNC_BUFFER_SIZE`,
`SyncState::default`, public `sync_bytes_count`). NSH **0.5.1** APIs follow the
existing production `NativeComponent::set_prop` / NSH `.prop` wiring; no new
package or patched dependency source is needed. Recheck these sources on upgrades.

## Reproducible isolated controls

Use only this worktree. On the current machine `~/.cargo/bin/cargo` is a custom
wrapper which ignored `CARGO_TARGET_DIR` and executed binaries from a shared
cache. Do **not** use it for evidence. The supervisor-approved correction uses
a verified real cargo **and matching rustc**, empty command-level wrappers,
and a fresh candidate target (no global config/HOME changes):

```sh
# Execute from /Users/texas/Workspace/octarium-ui-memory-20261115 only.
export CARGO=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin/cargo
export RUSTC=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin/rustc
export RUSTC_WRAPPER= RUSTC_WORKSPACE_WRAPPER=
export CARGO_BUILD_JOBS=4
export CARGO_TARGET_DIR="$PWD/.candidate-target"
export TMPDIR="$CARGO_TARGET_DIR/tmp"  # fixture temp files stay isolated here
# Check realpath/ancestors for symlinks before first use; never alter shared targets.
"$CARGO" ck --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal -p octarium-service -p octarium-client
"$CARGO" ckt --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal -p octarium-service -p octarium-client
"$CARGO" nextest run --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal -p octarium-service --lib \
  -E 'package(octarium-ui-terminal) | test(terminal_agent)'
# Broader pure-library terminal check (list first): two exact daemon-fixture
# controls require a separately built OCTARIUM_TEST_DAEMON and are NOT accepted.
FILTER='(package(octarium-ui-terminal) | test(terminal_agent) | (package(octarium-client) & test(terminal))) & not test(daemon_multiple_terminal_layout_round_trip_preserves_exact_owners) & not test(daemon_terminal_survives_workspace_navigation_and_retires_after_close)'
"$CARGO" nextest list --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal -p octarium-service -p octarium-client --lib -E "$FILTER"
"$CARGO" nextest run --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal -p octarium-service -p octarium-client --lib -E "$FILTER"
OCTARIUM_TERMINAL_MEMORY=1 "$CARGO" test --target-dir "$CARGO_TARGET_DIR" \
  --locked --offline -p octarium-ui-terminal --test window_reentry -- hidden-memory
"$CARGO" test --target-dir "$CARGO_TARGET_DIR" --locked --offline \
  -p octarium-ui-terminal --test window_reentry
```

The `hidden-memory` fixture creates an owned in-memory PTY and unparented AppKit
view, no application window, real agent, daemon or production profile. It checks
native/mailbox references reach zero while hidden; original native/mount/run
identity, IME pin, hidden geometry ACK, idle fresh return, and a blocked original
write surviving hide/show exactly once. The default fixture separately uses
owned never-shown windows/manual notifications to check press/release, queue
saturation, failure/reset ACK and no replay. These are functional controls, not
native focus/IME acceptance or a physical-memory benchmark.

Baseline and candidate must use **different target directories** even in this
worktree: a baseline archive under `.isolated-target/baseline-src` was checked
with `.verified-target`; candidate uses `.candidate-target`. Reusing one target
for these same-name packages produced stale baseline metadata during candidate
`ckt`. An earlier build without explicit real `RUSTC` failed E0514. Neither
failed routing attempt nor shared-wrapper test passes are isolation evidence.
Do not clean shared/old targets to fix this; retain build evidence and stop on
an unresolved baseline/test failure.

## Physical-footprint experiment still required

1. Obtain separate authorization to launch owned visible fixture windows or a
   new UI/fixture daemon. Never attach to, restart, sample or replace the user's
   existing UI/daemon/agents. Do not read terminal or chat contents. The checks
   above deliberately launch no live product UI.
2. Build baseline and candidate with the **same real toolchain, release profile,
   locked deps**, separate build targets and executable checksums. Record OS,
   renderer (AppKit / GPUI separately), display scale, font/theme, window size,
   fixture checksums and dirty diff identity. Do not compare a debug fixture with
   a running release user process.
3. Prefer an owned fixture process that creates 1, 8, then 32 fixed-size terminals
   through production leaf/controller seams, backed only by synthetic in-memory
   PTYs (or a fixture-owned daemon whose explicit executable produces fixed bytes,
   never a login shell/native agent). Use a fresh temp directory **per run**, e.g.
   `mktemp -d "$PWD/.candidate-target/terminal-bench.XXXXXX"`, with all data,
   socket, client, session and logs beneath it. For product startup explicitly
   bind `OCTARIUM_UI_DATA_DIR`, `OCTARIUM_CLIENT_DATA_DIR`, `OCTARIUM_SESSION_DIR`,
   `OCTARIUM_LOG_DIR` and `--socket` to those fixture-owned paths; do not change
   HOME or permit managed startup against an unspecified endpoint. A missing
   fixture implementation/launch authorization is a blocker, not permission to
   use production state.
4. For each count, fixed 24×80 and 60×160 grids: deterministic bounded output
   filling history, then stop output, drain original input/geometry ACKs, wait
   for two controller samples, record visible → all-but-one hidden → visible.
   Repeat 30 hide/show cycles, including hidden output, alternate-screen return,
   selection/scrollback return, and pending input. Preserve identical workload
   and history in both builds; never shorten scrollback to meet the budget.
5. Repeat each baseline/candidate case in **three fresh processes**. Record
   diagnostic counts/capacities and process physical footprint at each settled
   phase using a fixture-owned PID only. A macOS `footprint <owned-pid>` report
   (operator permission required) is the main metric; RSS, heap attribution and
   IOSurface are separate series. Do not sum these as disjoint categories. Do
   not store terminal/chat payloads or full memory dumps. Use bounded metadata
   reports outside source control; abort a ramp if the owned process exceeds a
   predeclared safety ceiling (e.g. 1.2 GiB physical footprint).
6. Report medians/ranges, hidden plateau, return latency and functional results.
   **500 MB = 476.84 MiB** physical footprint, not 500 MiB and not allocator heap.
   Reducing retained display references is not proof of reclaimed pages or this
   product target. Historical 803 MiB / ~1 GiB footprint samples were dynamic,
   uncontrolled observations and cannot be used as this baseline.

## Isolated evidence checkpoint

- Baseline continuation: scoped ui-terminal/service `ck`; focused nextest
  **18/18** (565 skipped), run ID `dbda8199-6312-4e6c-953f-b03b36d27804`.
  Baseline archive copies of controller/body/platform/terminal_agents/Cargo.lock
  were byte-compared with HEAD. Earlier checkpoint was 14/14 under another filter.
- Candidate final continuation: ui-terminal/service/client `ck` and `ckt`;
  the listed pure-library selection **108/108** (762 skipped), run ID
  `5485a5ff-996b-4373-9666-d56cd1538ff1`: ui-terminal **80**, service **12**,
  client **16**. Enabled diagnostic subset **3/3** also passes separately.
  An earlier broad filter selected 110 but ran only 18: **16 passed, 2 failed
  fixture preconditions, 92 not run**. The two exact exclusions above failed
  before daemon startup because `OCTARIUM_TEST_DAEMON` was unset
  (`window/persistence/tests.rs:48`, `window/tests/terminal.rs:9`). Supervisor
  authorized pure-library rerun; these two integration controls remain unaccepted.
  ui-terminal/service all-target Clippy with `-D warnings` passes. Extending
  Clippy to client is blocked by unchanged baseline `ui-message` nested-if lints
  at `presentation.rs:268/269` and `view/header.rs:52`; those files were not edited.
- Added native early-show/settled-frame regression first failed (12-second
  fixture deadline on empty native display), then passed after final capture and
  sequence re-notification repair. A transient function-item signature check
  failure and test wait ordering assertion were corrected before final GREEN.
  Default `window_reentry` controls also pass; no system input was posted.
- Review follow-up: the initial native settled-show check raced Host mailbox
  refill against the controller's asynchronous sequence publication (reproduced:
  two passes then the third run failed). Only the fixture synchronization changed:
  bounded waits now require the new controller sequence, a fresh notice emitted
  through actual NSH props, and restored native/mailbox references. The fixture
  defers native delivery of that fresh prop to order old-notice refill before
  fresh-notice delivery, while retaining early show, identity and no-replay checks.
  Post-fix `hidden-memory` passes **10 consecutive fresh processes**, each with
  a fresh temp root. Scoped `ck`/`ckt`, ui-terminal nextest **80/80** (run ID
  `c71b9016-f591-484a-8e88-884c4d1c5881`), default `window_reentry`, all-target
  ui-terminal Clippy and changed-file format/diff checks pass. No product code
  changed in this review repair; service/client/workspace were not rerun.
- Candidate main-thread `hidden-memory` passes: one retained native host,
  native/mailbox frame references **1 → 0 → 1** with same identity and no replay.
  One sampled 22×66 fixture reported logical-grid estimate 34,848 bytes,
  capture Vec capacity 58,080 bytes, protocol Vec reference sum 198,760 bytes,
  protocol String reference sum 2,904 bytes, parser reservation estimate 2 MiB.
  These are **not** unique retained heap or physical footprint.
- Default `window_reentry` controls pass. Live visible-window, independent review,
  three-run physical-footprint A/B, GPUI/native focus and below-500-MB acceptance
  remain open. No live before/after claim is made.

## Main-branch integration checkpoint (2026-11-15)

The dirty candidate snapshot was copied without changing its source worktree,
then integrated after message-notice commit `26dc73c` and terminal-agent commit
`27541852` (cherry-picked from `bfeb136c`). The only textual conflict was the
native fixture; both navigation-key and hidden-memory scenarios were retained.
Static integration inspection found no concrete issue, but is not native or
physical-memory acceptance.

Validation used the real nightly Cargo/rustc pair, empty Rust compiler wrappers
and an explicit main-worktree `target`, not the custom Cargo wrapper:

- Scoped `ck`/`ckt`, workspace all-target check, formatting and diff checks pass.
- ui-terminal/service/terminal-agents nextest: **672/672** pass. Opt-in memory
  diagnostic selection: **3/3** pass. Main-thread `hidden-memory` passes with the
  same native identity, display-reference release/return and no input replay.
- The first wrapped workspace run failed the unchanged
  `settlement::capture_tests::cancelled_start_and_duplicate_completion_are_not_generic_errors`
  at `crates/ui/ui-terminal/src/settlement.rs:342`: cancellation event count was
  **0**, expected **1**. Ten fresh-process isolated reruns passed. A subsequent
  full wrapped workspace run passed **2,997**, with **11 ignored**. Existing
  logging admission can drop an event on queue-lock contention
  (`crates/logging/src/delivery.rs`); this is consistent with the failure, not
  proof of its cause. No settlement/logging code was changed to mask it.
- Strict all-target Clippy passes for ui-terminal/service/terminal-agents/daemon.
  Strict workspace Clippy remains blocked by the three existing `collapsible_if`
  findings in `crates/ui/ui-message/src/presentation.rs:270/271` and
  `crates/ui/ui-message/src/view/header.rs:52`. Repeating workspace Clippy with only
  `-A clippy::collapsible_if` after `-D warnings` passes; the strict gate itself
  remains unpassed.

No running user UI, daemon or agent was replaced or sampled. The functional
checks above do not establish physical footprint below 500 MB, live focus/IME
acceptance or the release-profile A/B experiment.
