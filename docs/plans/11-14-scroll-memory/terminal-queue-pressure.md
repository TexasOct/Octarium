# Terminal input queue pressure — 2026-11-15

## Conclusion and scope

Prefer an input-scheduling and failure-presentation repair over increasing the
queue, adding worker threads or extending timeouts. The exact screenshot message
is emitted by the UI host's bounded input admission, not by an allocator or a
measured CPU/memory limit. More memory does not unblock a pending original PTY
receipt. A larger queue can absorb a bounded burst but cannot stabilize sustained
arrival above the drain rate.

This investigation adds controlled evidence; it does **not** identify the event
producer or blocked operation in the user's running process. The screenshot
contains `Terminal input queue is full. Input was not sent.`; the earlier
`Pointer release was not admitted; local stroke reset required` is a distinct
failure path. The release-reservation repair protects one original release, not
ordinary input under sustained pressure, and is not a claim that real OS window
switching has been reproduced.

## Source attribution

- `crates/ui/ui-terminal/src/view/host.rs`: `COMMAND_QUEUE = 64`, one serial input
  worker, `try_send` admission and the exact screenshot text on `Full` (also the
  ordinary-occupancy precheck in the release-reservation repair). Source,
  generation, stroke, paused-state and custody fences precede admission.
- `crates/ui/ui-terminal/src/view/host.rs`: `completed` waits for the exact original
  receipt before the next operation; it does not impose a host receive timeout.
  This ordering prevents replay and false release confirmation after ambiguous IO.
- Text/paste allow up to 1 MiB per command (`view/protocol.rs`); host writes are
  split into 16 KiB requests and wait for each original receipt. One paste can
  therefore hold the worker through many downstream operations.
- `apps/octarium-client/src/ipc/remote.rs`: a remote call's result wait is bounded
  at 130 seconds, socket writes at 2 seconds, and pending calls at 256. The result
  timeout does not cover acquisition of the shared writer lock. These are source
  limits, **not measured latencies of this incident**.
- `crates/ui/ui-terminal/src/view/platform.rs`: same-cell mouse movement/selection
  can still emit distinct sequenced events. Wheels also carry ordered mode,
  modifier and fractional-delta semantics; they cannot simply be dropped.
- `crates/ui/ui-terminal/src/view/body.rs`: ordinary admission failure stores an
  error string without an IO failure token; subsequent healthy updates do not
  clear it. Displaying that string is not proof that the queue is still full.

Other queues have different diagnostics: controller `Terminal command queue is
full`, runtime `Terminal input queue is full`, and daemon `PTY input queue is
full`. They must not be conflated with this exact UI admission message.

`TerminalController::latest()` returns a cloned `Arc<TerminalView>`, not a deep
cell snapshot. Host frame conversion is gated by display-active and a changed
sequence. New frames do require visible-cell conversion; status metadata is read
between input turns. This may affect service rate, but no timings here establish
it as the dominant stall. It is incorrect to blame full-frame cloning on every
input or every 16 ms poll.

## Controlled experiments

All tests used the reconstructed isolated candidate:

`/Users/texas/Workspace/worktrees/minipi-ui/terminal-window-integration-20261115`

Baseline: `39986b4237793a3f5eaac0024cd7f919d7a8a8e4`.

The harness uses real NativeGrid → NSH Core/body → Host/controller → owned
synthetic PTY. It blocks one original motion write after an original press,
sends same-cell/same-modifier drag events, attempts one committed text input,
then releases the synthetic write gate. No user terminal, daemon, application
window, real OS activation or system input was used. Assertions escape Core's
panic shield. Windows are owned and never shown.

| Host configuration | Same-cell native motions | Exact admission error evaluated | Text attempted while blocked reached PTY | Fresh text after drain reached PTY | Old error text after healthy input |
| --- | ---: | --- | --- | --- | --- |
| Original queue 64, no release reserve | 32 | no | yes | yes | absent |
| Original queue 64, no release reserve | 96 | yes | no | yes | retained |
| Original queue 64, no release reserve | 256 | yes | no | yes | retained |
| Queue 64, one release slot reserved | 32 | no | yes | yes | absent |
| Queue 64, one release slot reserved | 96 | yes | no | yes | retained |
| Queue 64, one release slot reserved | 256 | yes | no | yes | retained |
| Temporary queue 256, one release slot reserved | 32 | no | yes | yes | absent |
| Temporary queue 256, one release slot reserved | 96 | no | yes | yes | absent |
| Temporary queue 256, one release slot reserved | 256 | yes | no | yes | retained |

The error callback count is a rendered-message evaluation, **not a rejected-event
counter**. Each movement was observed at the native callback; matching positions
did not suppress the burst. Rejected text was not replayed. The stale message was
verified in emitted `MountItem::Text`, after later fresh text reached the PTY;
this is engine presentation evidence, not a screen-pixel assertion.

The queue-256 experiment was a temporary source edit, restored immediately after
the run. There is no new production capacity setting. Its result demonstrates a
higher threshold, not a throughput improvement. The ordinary limits are 64 in the
unmodified host, 63 with release reservation, and 255 in the temporary expanded
variant. The one blocked operation is additional to waiting-channel capacity.

For illustration only, at 100 admitted events/second and zero drain, 64 slots
last about 0.64 seconds and 256 about 2.56 seconds. The incident's rate was not
measured. Event count is also not a byte budget: up to 64 queued 1 MiB text
payloads are approximately 64 MiB of source text before in-flight and transient
copies; 256 slots raise that envelope to approximately 256 MiB. Mouse events are
small, but the same queue also accepts large text/paste payloads.

## Recommended repair order

### 1. Obtain bounded numeric attribution

Record per-class attempted/admitted/refused/completed counts, current and peak
queue occupancy, queued UTF-8 bytes, oldest waiting age, original receipt wait
latency, and failure identity. Distinguish mouse motion, wheel, text/key, paste,
resize and actual release. Use fixed counters/histogram buckets, not per-event
logs or terminal contents. Separate writer-lock wait, request send, remote reply
and frame-conversion time. This determines whether actual pressure is pointer
traffic, a long paste, shared IPC contention or a downstream stalled operation.

### 2. Reduce redundant work without weakening input semantics

Start with the red-capable same-cell case. Any duplicate suppression or tail
coalescing needs an explicit source/generation/stroke/button/modifier/mode fence,
and must not cross press/release, text/key, paste, resize, focus/custody change,
mode change or failure boundaries. Changes in coordinates can matter to remote
applications; X10/SGR motion reporting, local selection and fractional wheels need
separate reference oracles. Suppress only equivalence that is proven under the
relevant protocol; do not broadly replace queued input with “latest event”.

Keep accepted textual bytes and press/release FIFO order. Never silently drop or
replay committed text. Do not add parallel writers or cancel/retry original IO
with unknown outcome. The existing single-release reservation is an independent
liveness safeguard and must retain exact original receipt/custody checks.

### 3. Model admission pressure separately from IO failure

An ordinary `NotAdmitted` message says one specific input did not enter the queue;
it does not imply that IO is paused or still blocked. Represent its identity and
recovery observation separately from an original IO failure token. A later healthy
state may retire the transient pressure banner, but must not imply delivery of
the rejected input. Actual/unknown IO failures, retained remote buttons and Resume
remain gated by their original receipts and custody proof. Do not just clear all
errors on any successful key or on focus return.

### 4. Reconsider capacity only after measuring the repaired path

If healthy service latency plus real burst sizes still require extra headroom,
choose both an event and byte budget with a waiting-time target. Keep overload
explicit and bounded. A modest measured increase can complement the repair;
unbounded channels, longer waits and raising 64 to 256 alone are not a solution.
CPU or memory provisioning should follow demonstrated saturation, not this
message alone.

## Validation and retained evidence

Evidence directory:

`/Users/texas/Workspace/worktrees/minipi-ui/terminal-window-deliverables-20261115-023650`

- `queue-original-native.log`: original host, 32/96/256 movements.
- `queue-pressure-native.log`: reserved host, same workloads and retained text.
- `queue-expanded-check.log`, `queue-expanded-native.log`: temporary 256 variant.
- `queue-final-check.log`, `queue-final-lib.log`: restored 64-slot host; check and
  72/72 library tests passed.
- `queue-final-native.log`: original baseline/reentry, saturated real release
  success (66 writes), and failed-original-IO/Unknown-custody/no-replay cases passed.
- `queue-final-clippy.log`: strict scoped clippy passed.

The independent release-reservation review found no production correctness
blocker but required moving its new inline unit test into an external child
module. That placement repair and all six release-repair files are now integrated
into the `main` working tree at `/Users/texas/Workspace/minipi-ui`; no commit or
push was made. Per the operator's request, further implementation and validation
use this one source tree and one existing build cache, not parallel candidate
validation. The isolated directories remain historical evidence only.

Post-integration validation on `main`: package check including tests, 72/72
library tests, all three default native scenarios, the optional pressure
characterization, and strict scoped clippy passed. Logs are
`main-single-{check,lib,native,pressure,clippy}.log` in the evidence directory.
The harness also accepts the workspace's forwarded `--test-threads=1` argument
without changing its serial main-thread execution.

The interrupted full-workspace run is not a passing test result: workspace check
finished; strict workspace clippy hit an unrelated `octarium-pi` collapsible-if
error; tests were interrupted. The new queue-pressure scenario remains explicitly
characterization, not a regression assertion that stale error presentation should
remain forever. Source integration does not update the running application's
binary; no restart or runtime instrumentation of the user process occurred.

Remaining acceptance: actual OS window-switch trigger, outer AppKit and GPUI
boundaries, numeric live cause attribution, new scheduler/presentation repair,
and its native A/B responsiveness/memory checks. None are closed by these tests.
