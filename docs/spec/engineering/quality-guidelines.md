# Quality Guidelines

[Engineering contracts and guides](README.md) · [Spec index](../README.md)

> Code quality standards for backend development.

---

## Overview

<!--
Document your project's quality standards here.

Questions to answer:
- What patterns are forbidden?
- What linting rules do you enforce?
- What are your testing requirements?
- What code review standards apply?
-->

(To be filled by the team)

---

## Forbidden Patterns

<!-- Patterns that should never be used and why -->

(To be filled by the team)

---

## Required Patterns

<!-- Patterns that must always be used -->

(To be filled by the team)

### Isolate GPUI's `test` attribute macro

`gpui_kit::*` re-exports a procedural attribute named `test`. A child test
module that imports its parent with `use super::*` can therefore shadow Rust's
built-in `#[test]`. The GPUI macro emits another function carrying `#[test]`,
which recursively invokes the same macro until the compiler thread exhausts
its stack. On macOS this can terminate `rustc` with `SIGBUS` while the backtrace
repeats `gpui_macros::test`, `generate_test_function`, and `syn` parsing frames.

Test modules below a GPUI wildcard import must use explicit parent imports:

```rust
// Wrong: may import gpui_kit::test into the child module.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behavior() {}
}

// Correct: Rust's built-in #[test] remains unshadowed.
#[cfg(test)]
mod tests {
    use super::{ChromeHeader, ChromePlacement, app_window_options};

    #[test]
    fn behavior() {}
}
```

When a test intentionally needs the GPUI harness, import or invoke the GPUI
attribute explicitly under an unambiguous name instead of relying on a glob.

### Follow GPUI frame and entity-update boundaries in rendered tests

GPUI action listeners attached to elements are installed during paint. A
render method must return the listener through the element tree instead of
calling `Window::on_action` while GPUI is still requesting layout.

```rust
// Wrong: this can panic because registration occurs during layout.
impl Render for FilePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.on_action(cx.listener(Self::save));
        div()
    }
}

// Correct: the listener is installed when GPUI paints the element.
div()
    .track_focus(&focus_handle)
    .on_action(|_: &SaveActiveFile, window, cx| save(window, cx))
```

Rendered action tests must draw enough frames for the element listener to be
installed, focus the rendered element, then dispatch the typed action. Calling
the handler directly does not verify action routing or focus behavior.

Dialog confirmation travels through an action dispatcher before Root removes
the active dialog. In async UI tests, await its observable dismissal with
`gpui_kit::test::TestAppContextExt::wait_for(AnyWindowHandle, Duration, predicate)`.
`VisualContext::window_handle()` supplies the handle from a VisualTestContext.
Keep the actual menu/button click and all resulting metadata/persistence
assertions. One immediate `render_frame` after the click can precede dismissal.

```rust
let handle = cx.window_handle();
cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
    !window.has_active_dialog(cx)
})
.await;
```

An entity cannot render or otherwise re-enter itself while held by
`Entity::update` or `Entity::update_in`. Window-level rendering, clicks, and
keyboard dispatch belong in a separate `VisualTestContext::update` call.

GPUI emitted events are delivered after the enclosing application update
returns. Tests that edit a buffer and then save it must use separate update
rounds so change subscribers can mark the resource dirty before save begins.

### Scope workspace-shell tests by product regions

The outer resizable group and the recursive Dock both emit numeric
`("resizable-panel", index)` test identifiers. A recursive search by that ID
can match multiple panels. Give application regions stable named scopes such
as `workspace-project-list` and `workspace-session-list`, and search inside
those scopes. Do not add an extra production panel to satisfy an old numeric
scope in a test.

Scroll decorators may replace an element's observed identity. Put an observed
region around the decorated scroll container when tests need both the region
and its descendants. Verify rendered bounds and controls as well as model
state.

Mount a retained FilePanel in a Dock or a focused panel test host when testing
editor prompts and keyboard input. FilesSurface renders the sidebar tree; it
must not grow a second editor merely to satisfy a stale fixture.

For background validation tests, drive the foreground executor until the
expected result arrives, with a bounded deadline. `run_until_parked` is not
proof that real background filesystem work has completed. Keep metadata and
Pi process fixtures isolated from the user's default stores and executables.

Publish readiness/request-correlation files only after their complete content
is written. `Path.write_text` and opening a file for writing create an observable
empty file before the write finishes; waiting for path existence can therefore
read an empty request ID. Write a sibling temporary file, close it, then rename
it to the marker path atomically. Keep the consumer's exact ID, response
correlation and command-order assertions intact.

Detached verification runners must use a temporary directory whose lifetime
extends through their subprocesses. Set `TMPDIR`, `TMP` and `TEMP` to a stable
system directory on macOS; a tool sandbox's temporary directory may disappear
as soon as its launcher returns. Current acceptance uses Cargo/Rust, without
Python drivers or actual desktop windows. Normalize existing macOS `/var` and
`/private/var` fixture paths with Rust's `std::fs::canonicalize` when comparing
their identities.

Thread-completion tests must control completion when they assert that restart is
still rejected. Reaping a process does not guarantee that its pipe readers remain
unfinished: production backpressure may discard an undeliverable tail and finish
those readers. A test can join one real reader behind a release channel, then
forward its original result or panic. Retain the original reader count, restart,
record/truncation and exit-order assertions. Release before polling; sender drop
must unblock the proxy on test panic. Do not lengthen sleeps or alter production
reaping behavior to satisfy a timing assumption.

Keep primary snapshots and verification logs outside a shared worktree before
archiving them into task research. Restore a missing task only from a verified
backup, preserve any new nonconflicting artifacts, and compare staged entries.
An index stat-cache change is separate from a changed staged blob; never restore
an older index over concurrent staging. Do not attribute a disappearance from
timing alone.

An isolated fixture needs rebuilt desktop package artifacts. A shared
Cargo target can reuse the normal application despite source-copy hooks. Clone
dependency artifacts into a private target and invalidate the exact
`minipi-desktop` package artifacts there (the package whose bin target is
`minipi-ui`), including their own `debug/build/` directories when present. Check
the fixture switch in the resulting binary before native capture. Keep the normal product target intact. Build
success alone does not establish which source ran. Package and target ownership
follow [Directory Structure](../architecture/directory-structure.md).

### Keep filesystem capability tests portable

`#[cfg(unix)]` does not mean the mounted filesystem accepts arbitrary byte
names. For example, APFS can reject a non-UTF-8 filename with `EILSEQ`.

Model and view tests should construct the normalized `WorkspaceNode` shape
directly when they need an unsupported filename. The filesystem service keeps
a separate capability-probe test: assert raw-name behavior when the host stores
the entry, and return an explicit skip path when it does not.

---

## Testing Requirements

Where tests, test helpers and fixture data live is governed separately by
[Test organization](testing-guidelines.md). The requirements below keep their
own scope: runtime behavior, GPUI frame and action boundaries, and behavior
assertions rather than appearance descriptions.

### Include test builds in Rust warning cleanup and module moves

Run `cargo clippy --workspace --all-targets --all-features --locked --offline -j1
-- -D warnings` when cleaning warnings across workspace UI crates. A successful
library-only check does not cover `cfg(test)` helpers, dependent `test-support`
features, test imports or child-module visibility. After moving helpers, retain
explicit imports in child tests and execute the affected behavior suites with
`--test-threads=1`; compilation alone does not verify worker driving or request
order. Preserve complete failed-suite receipts alongside later focused results.

### Prefer behavior assertions over appearance descriptions

The user prefers UI tests to focus on logic and interaction. Assert real
pointer/keyboard callbacks, accessible names/roles, selected state, exact source
Copy, retained ownership, persistence and lifecycle outcomes. Avoid pinning
decorative colors, icon sizes, spacing or preview pixel values in these tests.
Visual reference review remains separate from behavioral acceptance.

In mixed tests, retain geometry only where it proves behavior: overflow
containment, reachable scroll content, selection/source mapping or meaningful
reflow. Use narrow/wide constraints for those cases, without multiplying every
case across theme presets and appearances. Keep a theme/reduced-motion variant
when the tested behavior itself depends on that setting. Animation scheduling
and stopping are behavior; exact painted timing, tint and position are style.

Remove a style-only case when independent behavior tests already cover its
controls. Do not delete, ignore or weaken functional failures to obtain a green
suite. Preserve original full-suite failures separately from later scoped runs.

### Preserve active observations while refusing unavailable admission

The editor predecessor remains507/REWORK despite green checks. Its source-traced
retirement finding is followed by four genuine frozen-production assertion reds:
exit101,0/4, sequence2 versus1. Preserve red production bytes and assertions; compile
failures and temporary format-diagnosis1 remain separate. Fresh independent full
Backend431/API20/Pi protocol37/domain_projection23 establishes511 distinct passes
once after repair, with strict Clippy and nine-path read-only format/preservation.
Writer511 and focused4 overlap and do not add independent cases. Follow
[the composed executable record](../../../.archive/10-04-extract-backend-capabilities/research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance).

Use actual shared admission, genuine queued batches and panic/unwind poison
without clearing it. Require the acquired guard to stay alive through version and
latest mutation, checking retiring and retired. Active contention/poison retains
exact old lease/version/text, spends no sequence and emits no editor replacement
or invalidation. A later eligible event mints once. Real retirement under held or
poisoned admission invalidates once from RuntimeService's existing owner, while
accepted intake and original completions/cleanup continue. Label retained hub
inspection honestly when post-fence public bootstrap admission is closed.

Preserve144 original Backend bodies/prefix, exact API editor_text:None migration,
approved sole host body/all15 assertions in order, unchanged red tokens and the
sole read-only service accessor. Retain full codec/empty/identity/attachment,
lifecycle/preparation/exhaustion/nonmutating query/event/bootstrap/overflow and
no-draft controls.154 byte/mode inputs are bounded, not an exact compile graph.
Exact raw/text/NUL/cached index remains nonempty with89 paths/473 entries;
noStagedFiles=false. Original HTTP2/exit1/rejected/missing LAST/no checker or docs,
disk validation, recovered runtime acceptance and fresh four-field PASS remain
distinct. PASS-only docs validate ten-key reports and preserveStagedIndex rejection
with Node, without Cargo/source/test/mode/index writes. Broader UI/native/task
acceptance and historical UI521/18/workspace fmt1 stay open.

### Sequence real host workers before testing publication validation

The composed capacity/fixture checker records PASS/findings[] and acceptance:none:
fresh full Backend417/API19,436 distinct tests once, strict API/Backend lib+tests
Clippy and five-path read-only rustfmt pass. Use actual queued WorkerSpawner jobs
and acknowledged Stepper pumps to complete poll/start work before release capture,
then receive original exact-stop results and drain registered physical/unclaimed
obligations before retirement. Empty queues alone prove no completion. Candidates
use isolated fake offline/runtime owners. Preserve shared helper bodies, original
assertions/session names/recovery branches, actual filesystem invalidation and
750ms stop/300ms validation deadlines. Exactly three existing bodies migrated;
69 of72 bodies stay identical and all441 assertion expressions remain in order.

Require an entered held real poll to demonstrate Validate/Commit Busy with zero
effects and immutable original failure/proof after actual join. Require real
TimedOut with one stop versus queued deadline expiry with zero stops; late
execution cannot dispatch or revive success. Keep result-send versus physical
thread completion, sticky timeout/late join/recovery refusal and all poison/
accounting/generation/lease controls. No arbitrary Busy retry or longer deadline.
These checks establish a fixture sequencing precondition, with no production
producer defect or historical lock-holder attribution. Keep behavioral-red0/1,
two scaffold compile101 failures, original final413/1 and412/2, initial414/0 before
the final assertion, HTTP2/failed/missing report and recovered checked delivery
as separate evidence. API19/0/strict/fmt0 and raw no-index1 also remain separate.

Follow [the executable evidence record](../../../.archive/10-04-extract-backend-capabilities/research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance)
for original assertion inventories, current hashes and durable writer/check/docs
receipts. Bounded165 inputs are not an exact compile graph. Preserve raw/text/NUL
index/cached bytes;89 staged paths/473 entries means noStagedFiles=false. Validate
exactly ten writer/docs report keys and reject preserveStagedIndex. Documentation
follows actual stored PASS; typed UI/native/SDK/provider/remote/task stays open.

### Verify observer discovery against frozen composed inputs

The typed observer/discovery checker has fresh PASS/findings[] with559 distinct
tests and twelve exit0 gates on its immutable505-file/mode reviewer inputs.
Require actual host/catalog JSONL and GPUI TestPlatform controls, original request
retention across overflow/Busy, fair bounded drain, coalesced/late wakes and parked
Empty/Pending/Busy states. Held real producer accounting must leave unsubmitted
exact stops pending with zero allocation/effects, one dispatch after unlock and
original deadline checks before registration and immediately after status.
Poison, exhaustion, replacement, expiry and submitted work retain their actual
terminal/no-replay semantics. Keep original bodies/assertions, the sole authorized
fixture field and exact banner line-break exception separately inventoried.

Use [the durable contract/evidence](../../../.archive/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md)
for current log/source hashes and acceptance limits. Fresh complete checker logs
establish distinct counts; the older writer packet's559 is attribution where its
raw logs/manifests are missing. Preserve Connection/HTTP2/rejected/missing reports,
403/1 failure,1/0 diagnostic, reds and whole-tree drift as separate failures.
Frozen checks accept their snapshot; later live outside-lease presentation remains
unverified. Docs validate own keys and unsupported-key rejection with Node, retain
durable receipts and report noStagedFiles=false for the unchanged nonempty index.

### Check host ownership and deadlines through physical completion

The host predecessor passed 407 independent tests and strict/preservation checks
but received REWORK for detached candidates after refused Prepare, unfinished
validation ignoring its deadline and recovery helpers retrying arbitrary errors.
Fresh independent PASS follows actual ownership/deadline/helper repairs with
420 distinct tests; retain both verdicts and their separate inputs/receipts.
See [the callable host contract](../workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass).

Use actual QueueFull and held admission-mutex controls with owned candidate work.
Assert truthful refusal, zero outgoing release admission, one bounded cleanup
owner, immutable deadline/error, actual join and replacement refusal until healthy
cleanup. Test timeout/panic and shutdown separately. Hold real initial/recovery
validation after genuine release/join; test expiry while unfinished, repeated
polls, result send before thread completion and late join without publication or
recovery. Submission is distinct from physical completion and result receipt.

Fixture waits must immediately surface unexpected terminal states/errors. Prove
exact current failure, original release/progress/outgoing join and healthy pending
owned cleanup before waiting under the unchanged deadline; invoke recovery once.
Use the same helper/guard for an ineligible negative control. The separate bounded
Commit-Busy policy requires positive same-source proof and actual Cancel; it
grants no general retry. Keep all original and prior additive assertions intact.

Record fresh full-suite counts once, source/mode/dependency and raw/text/cached
index comparisons, and supported report-key negative controls. Preserve scaffold
compile failures separately from behavioral reds and keep raw no-index exit1
with empty diagnostics distinct from the passing diagnostic validator. Read-only
formatting and repository input inventories establish their stated scope; they
do not imply an exact compile graph or production UI/native acceptance.

### Combine expired inputs with actual authority refusals

Green independent gates can accompany a control-flow defect. The predecessor
extension review returned REWORK despite367 green tests: its matched-expiry
shortcut bypassed real service guards. Require a combined expired current dialog
and actual queue/stop/release/runtime/lock owner, through command/query/subscription
paths. Assert the typed refusal, complete unchanged pending projection, deadline,
version/source revision/runtime, empty publication and zero sends. A fabricated
ClosePhase does not establish service-issued ownership. Only service admission's
post-validation DeadlineExceeded may authorize matched expiry/publication.
Retain the valid-expiry diagnostic/Running positive control and unrelated receipts.

The separate repair executed a genuine frozen-source queue/expiry red (exit101,
0/1), then passed fresh full Backend353/API18/Pi1 and independent review:372
distinct tests, with Backend subsets counted once. Preserve original369 bodies/
2366 assertions and original357/2240 with the sole approved fixture exception.
Do not relabel the predecessor REWORK, compile/focused failures, raw no-index
whitespace exit1 or broad input inventories as exact compile-graph evidence.
See [the executable contract](../sessions/extension-reply-contract.md) for cases and limits.

### Inspect persisted ownership structurally

Canonical ProjectId paths and registry metadata may contain appearance,
themePreset, activeWorkspace, snapshot or navigator. Serialized-text substring
checks falsely reject those legitimate values. The test-private
backend_client_field_check in persistence/tests/split.rs inspects object field
keys and arrays recursively; only identity keys immediately under root
projects/workspaces maps are exempt. Record contents remain inspected. Keep
the forbidden field families and actual Serde encoding/owner/value assertions.
Require real plan_generation positive identities/metadata and injected root,
project/workspace and nested client-key rejection through the same validator.
The accepted repair migrates exactly one original leakage block, preserves72
of73 original assertion locations and all other original bodies, and adds two
controls with114 negative cases. Details and separate historical failures are in
[the verified record](../../../.archive/10-04-extract-backend-capabilities/research/verified-ownership-and-snapshot-prerequisite.md).
Fresh independent Backend337/API17 accepts this bounded prerequisite; it does
not establish typed UI, native or whole-task acceptance.

### Rust acceptance without desktop windows

Use Rust unit tests and `#[gpui_kit::test]` production integration tests as the
default acceptance method. `TestAppContext`/`VisualTestContext` use the installed
test platform's virtual windows and clipboard. Run Cargo directly; do not use
Python acceptance drivers, launch a desktop fixture, activate user windows or
modify the system clipboard. Keep actual OS event/accessibility and FPS evidence
separate when explicitly requested.

Use `VisualTestContext` returned from `TestAppContext`, which retains TestPlatform.
Do not substitute `VisualTestAppContext`: that separate type uses actual
platform/compositor windows. Element snapshots expose registered layout and
accessibility properties; they do not establish an OS accessibility tree or
pixel output.

For UI commands, mount the actual production component in stock Root with
ordinary application initialization. Send simulated pointer/wheel/keyboard
events and dispatch ordinary typed actions after their handlers are painted.
Assert complete source bytes, current bounds, focus containment, retained
resource/entity identities and isolated persistence outcomes. Artificial Host
bindings, manufactured selection, handler calls and assigned list offsets do
not establish the corresponding production interaction. Narrow helper tests
remain useful for their own contracts.

Use `--locked --offline -j1` and serialize global-sensitive tests with
`--test-threads=1`. Keep one Cargo owner in a shared checkout/target. Save actual
exit codes, completed test counts and complete logs. Zero tests, a turn limit,
timeout or a stalled event/frame provide no passing verdict. Work counters can
establish bounded traversal or cache reuse; they do not measure native FPS or
input latency. Snapshot labels alone do not prove painted glyphs/backgrounds.

An explicitly preserved dependency failure remains a raw failure. Retain its
original tests, exact failure names and raw unsuccessful suite result, even
when a scoped acceptance record recognizes that exact exception. A method
change cannot close an unresolved product contract.

---

## Code Review Checklist

<!-- What reviewers should check -->

(To be filled by the team)

## Accepted reader and virtual tab verification

The current committed reader checker records actual four-key PASS/findings[]:
panel309/controller119/architecture12 are440 distinct executed passes; UI
all-target check and strict UI lib/tests Clippy are the other two exit0 Cargo
gates. Five direct serial locked/offline/j1 gates ran once with test-threads1,
without retries or exclusions. Fresh ten-path read-only rustfmt and tracked/
cached whitespace exit0 retain their limited scopes. Both no-index source
whitespace commands remain raw1/empty diagnostics with a separate passing
trailing-space/newline validator. Retain the block v0.1.6 future-incompatibility
dependency warning. Follow
[the executable reader contract](../ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader)
and [the actual evidence record](../../../.archive/10-04-extract-backend-capabilities/research/transcript-read-contract.md#independent-committed-reader-acceptance).

Require all five actual typed_read controls: saved-history borrowing/cache reuse,
public runtime sparse-token/completion correspondence, stock Root entity/key/Copy,
disclosure/wheel/theme retention and real painted WorkspaceDock tabs. Tab tests
must reconcile active/mounted state under a finite bound, retain panel/resource/
composer/scroller identities and source/disclosure/navigation/logical scroll,
and prove focus containment with production pointer/keyboard input. Stock Root
clears selection on tab mouse-down. Assert empty selection after away/return;
assert exact virtual source Copy after genuine reselection. Assigned list offsets,
manufactured selection or direct activation do not establish this tab interaction.
Isolated AppServices must enter the sole cfg(test) forwarding constructor before
startup work. Detached fixture physical join/retirement stays UNVERIFIED.

Both production projector callers remain on legacy resources. Public Backend
snapshots prove compatible observation, without typed owning UI activation or
command/lifecycle authorization. Preserve79 original identical test files, the
complete panel/tests.rs prefix, Presentation's exact reader-only reversal and
the complete original four-control prefix. Seven current concurrent test deltas,
diagnostic renames and retired footer assertions are a separate preservation
scope. Two historical failing names are absent; current green is not an unchanged
rerun of all historical failures. No four-settings exception was used currently.

Retain original reader REWORK, diagnostic/incomplete BLOCKED deliveries,
panel252/4,256/4,255/5, private observed Copy1/0 with unresolved causation,
UI521/18 and workspacefmt1 under their original inputs. Context lookup/reused-hash
corrections, copied-sleep/null-exit, birth-parser,5-vs4 validator and failed POSIX/
Git-mode comparison remain separate tooling history. The628-file/49280368-byte
accepted packet references permanent primary dependency copies;45245 records
normalize to44728 distinct files. This is neither a self-contained dependency
duplicate nor an exact compile graph. Earlier559/511/420/436 seams add no tests
to440. Current HEAD9b1f70b has empty staging/noStagedFiles=true; older89-path
nonempty index evidence remains historical.

Documentation-only validation uses Node/read-only Git, exact eight-path delta
and original prefixes, links/anchors/manifests/whitespace, captured bytes/disk
modes and raw/text/NUL/cached index. Verify actual report/log hashes and reject
an injected unsupported preserveStagedIndex output key. That policy stays at
launch; the writer's ten-key LAST report and independent four-key verdict keep
separate schemas. No source/test/dependency/index writes, Cargo/formatter replay
or automatic next stage follows. Typed owning UI, concurrent presentation,
native/SDK/provider/remote and task-wide ACs remain open.

## Accepted runtime composition verification

Follow the [composition contract](../architecture/runtime-dependency-composition-contract.md#6-tests-required)
for seven additive controls and exact preservation assertions. Independent
Backend436/API20/UI646/architecture12 are 1,114 distinct cases counted once;
strict Clippy, eleven-path read-only rustfmt, and whitespace retain exit0.
Documentation reuses those receipts without executing tests. Preserve writer,
BLOCKED, interrupted UI, HTTP/2, tooling/coverage/schema failures separately,
the `block v0.1.6` notice, and the frozen inventory's non-compile-graph scope.
The docs-entry baseline protects 6,478 inputs/full modes and exact index;
6,571 retained copies and original reports/receipts remain unchanged.
Use Node/read-only Git for the ten existing leased documents and one new spec,
prefix, links/anchors, complete manifests, schema and whitespace checks. Reject
unsupported output keys; `preserveStagedIndex` remains launch policy. No Python
execution is authorized by the docs stage. Broader gates remain open.
