# Reading updates and live memory, 2026-11-15

Status: one redundant reactive-update path fixed and covered by regression tests.
Long-run allocation ownership, visible paint latency and the below-500 MB target
remain open. This change is not evidence of an equivalent reduction in footprint.

## Scope and checkout

Work continues in `/Users/texas/Workspace/minipi-ui` on `main`, starting from
`f7f5821da9c672dcd0fef0a1cb85e606c6b095b6`. The obsolete
`/Users/texas/Workspace/octarium-ui-memory-20261115` worktree was removed at the
operator's request; its branch was retained. The earlier terminal display-cache
and snapshot changes already exist on main and were not reapplied.

Other changes were being made concurrently in the main checkout. This tranche
owns the reading-state helper and its tests, its calls from `conversation.rs`,
and the diagnostic ownership assertion in `scroll_memory/tests.rs`. In particular,
the concurrent `quiet_scroll` substitution is not part of this optimization.
No running UI, daemon or terminal agent was restarted to test the change.

## Reproduced update amplification

NSH 0.5.1 `Signal::update` notifies consumers even if the closure leaves the value
unchanged. Two reading-local paths used it unconditionally:

- Disclosure retirement ran `retain` on every observed transcript publication,
  including publications that removed no disclosure IDs.
- Changed scroll offsets inserted the follow boolean even while remaining on the
  same side of the bottom-follow threshold. Jump to latest also inserted `true`
  if it was already explicit.

`ui/conversation/state.rs` now checks the current map with `with_untracked` before
calling `update`. This avoids both redundant notification and a new dependency
from the retirement effect back to its disclosure map. Retirement preserves the
existing rule: remove missing IDs from the current namespace, retire the replaced
namespace, and leave unrelated sessions' namespaces untouched. A missing follow
entry still differs from an explicit `true`, so the first intent is recorded.

The tests use a dependent `computed` and force a read after each attempted update.
This counts dependent recomputations rather than coalesced root-construction user
effects. With the extracted original behavior, two tests failed; with the guard:

| Synthetic workload | Before | After |
| --- | ---: | ---: |
| 1000 unchanged disclosure cleanups | 1000 recomputations | 0 |
| First follow intent, repeated equal values and two threshold crossings | 2003 recomputations | 3 |
| Current/replaced/unrelated disclosure namespace retirement | pass | pass |

These are deterministic reactive invalidation counts, not measured native paints,
allocated bytes, frame-time savings or a reproduction of the complete long-run
lag. Existing stale-source fences, changed-offset bookkeeping, diagnostic scroll
ownership, transcript retention and composer custody remain in place.

## Live snapshot after returning to main

The UI process changed externally several times during investigation. Earlier
processes and the currently sampled one are not a controlled before/after pair.
The loaded release binary has not been matched to the current source diff.

PID 7590 (`target/release/octarium-ui-gpui`), approximately 14:37 local time:
seven `proc_pid_rusage` samples, two seconds apart, gave:

- Physical footprint: **1793.89–1863.78 MiB**, median **1824.07 MiB**.
- Resident size: **1605.83–1673.58 MiB**, median **1633.77 MiB**.

The subsequent `vmmap -summary` reported rounded values:

- Footprint **1.8G**, peak **1.9G**.
- Malloc allocated **1.2G** in **3,396,610 blocks**; malloc resident **1.2G**;
  fragmentation **36.3M / 3%**.
- IOSurface resident **355.9M** in **41 regions**.
- IOAccelerator graphics resident **25.4M**; owned unmapped graphics **133.5M**.

These VM accounting categories are not independent business-object budgets and
must not be added to footprint. The sample establishes that a substantial raw
heap remains; it does not identify which Rust owners retain it. The follow-up
CPU sample contained only two samples per relevant thread despite the requested
three-second duration. Its layout/paint and host-reconciliation stacks are too
sparse to justify a hotspot ranking and must not replace a valid latency trace.

Temporary raw reports:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/octarium-main-ui-live-r0mz39m2/`
(`memory.json`, `vmmap.log`, `sample.txt`). They contain numeric memory accounting
and execution stacks; no conversation or terminal output was collected.

## Validation and limits

- `cargo ck -p octarium-client --locked --offline`: passed after the fix.
- `cargo ckt -p octarium-client --locked --offline`: passed after the fix.
- Three `nsh::ui::conversation::state::tests::` regressions: passed.
- Combined reading-state and scroll-memory run with `--no-fail-fast`: **28 passed,
  one failed**. The failure is the existing projection-count expectation at
  `apps/octarium-client/src/nsh/scroll_memory/metrics/tests.rs:35`: actual rows
  **6**, expected **4**. This test projects the fixture directly and never calls
  the new reading-state helpers. Its expectation was not weakened or changed;
  concurrent message-projection changes require separate reconciliation. All
  three new regressions and the diagnostic ownership assertion passed.
- Owned Rust files: formatting check passed.
- Python scroll-memory suite: **39 passed**.
- Read-only independent review of the reading-state changes: no findings.

An incorrectly broad direct nextest invocation reached daemon-dependent client
PTY tests without the required wrapper: 26 passed, four failed with
`run through scripts/test_client_daemon.py -- <test command>`; the remaining tests
were not executed. This was a test invocation error, not a product assertion.

The subsequent full workspace gates were attempted with a fresh test-only HOME,
TMPDIR and XDG directories and the real daemon/supervisor wrapper. They did not
pass, so there is no full-workspace green claim:

- Workspace check stopped at composer queue test `UiText::default()` (E0599).
- Wrapped workspace tests stopped compiling composer selectors with missing
  `octarium_ui_theme::occlusion` (E0433); no Rust tests ran in that invocation.
- Strict Clippy stopped on three `collapsible_if` diagnostics in ui-message
  presentation/header code, outside this tranche.
- Workspace formatting reported differences outside the owned reading files.

The checkout was changing concurrently; these diagnostics describe that snapshot,
not necessarily its later state. No unrelated fixes or mass formatting were made.
Gate logs:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/octarium-main-memory-gates-uwr28d63/`.

## Next acceptance loop

1. Pin a release binary hash, host, window size and synthetic workload. Measure
   nodes, retained row scopes and footprint before growth, after growth and after
   unmount; correlate model publication through layout to an actual paint marker.
   A scroll request/observation alone is not a paint acknowledgment.
2. Determine whether retained nodes scale with all historical rows or the visible
   viewport. The current eager transcript construction and deep native draw
   traversal remain investigation targets, not proven allocation ownership.
3. Bound reconstructible reading and inactive-projector caches by bytes and
   viewport demand. Include a single very large tool result, not just many rows.
   Preserve authoritative history, selection/copy, disclosure state, scroll
   anchors, accessibility, IME and retained operation custody.
4. Verify both NSH hosts independently and remeasure total physical footprint.
   No amount of redundant-notification reduction alone establishes the target of
   **500 MB = 476.84 MiB**.
