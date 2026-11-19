# Implementation and acceptance gates

**Status: acceptance checklist, not a completed baseline.** A provider-free S1
fixture and native observation canary are implemented; the full Gate A matrix,
three-run baseline and optimization A/B comparison remain incomplete. See
[P0 progress](progress.md) for commands, artifacts and failures. The original
process samples in [records](records.md) remain observational. Implemented subsets now include unchanged child-row reuse, narrow retained-host
models, immutable row/text preparation and lazy Copy, composer tracked narrow
reads, and conservative terminal run/bounded draw-local reuse;
their deterministic regressions do not close Gate A or prove native savings.
The [file inventory](files.md) separates the estimated mainline from conditional
follow-up work; it is not a completed change list.

## Gate A — reproducible baseline before behavior changes

Create an isolated synthetic NSH fixture using the production projection and
mounted reading path. Do not attach it to real providers, existing drafts or the
user's running daemon. This fixture must be able to fail on growing retained
objects or broken scroll/selection behavior, not merely launch successfully.

Record the source revision plus dirty-tree identity, executable identity, build
profile, OS, font, viewport, theme, fixture checksum, hardware and measurement
commands. Repeat each baseline/candidate case in three isolated process runs.
Collect live-object/byte counters and native footprint as well as CPU timings;
keep the metrics collector bounded.

Run the applicable reader cases separately on AppKit and GPUI, preserving host,
NSH version, actual viewport, font/appearance and executable identity. Do not
reuse one host's result as the other's acceptance. Current 20-message canaries
and a GPUI 1000-message short run only establish shared probe wiring.

Initial workload matrix (synthetic sizes are experiment inputs, not product
limits):

| Case | Fixed workload | What distinguishes the cause |
| --- | --- | --- |
| S1: repeated scroll | 1,000 then 5,000 fixed text messages, no incoming updates; two warm-up cycles, then 30 identical top-to-bottom-to-top cycles | Growing offsets/native owners versus stable retained history; measure both live bytes and allocator-retained pages |
| S2: streaming tail | Same two history sizes; change only the final row at 10 publications/second for 60 seconds | Per-update projected rows, allocations and CPU scaling with total history |
| S3: parked readers | Visit 1, 8 and 32 fixed sessions; repeat the same navigation order with no new data | Reading-tree retention, derived-cache plateau, host publication clone work |
| S4: disclosure | Repeatedly expand/collapse groups and nested sections, including one 2 MiB tool output | Hidden versus disposed owners, very large single-row behavior, source fidelity |
| S5: images | Repeat one generated 4000×3000 image across occurrences; compare equal-sized distinct images; reopen full-image modal | Source sharing versus raster/URI duplication, in-flight peaks and last-listener release |
| S6: resize and restore | Fixed history, width/font changes, paused scroll, jump-to-latest, workspace return | Height invalidation, logical anchors, follow and focus correctness |
| S7: adjacent surfaces | Fixed expanded file tree; fixed editor document; terminal with stopped output, then bounded output | Already-windowed surfaces versus source/history/width-cache retention |
| S8: daemon isolation | Synthetic publication load, then stop output and drain; no native reader attached, then attach reader | Daemon live buffers/queues versus allocator retention and UI costs |

Do not run the largest workload against the live user process or let an image
experiment exhaust the machine. Ramp up under a documented safety ceiling and
report an aborted case as incomplete, not PASS. Use an explicit quiescence
condition (queues/jobs drained, no model revisions, no pending layout) rather than
assuming an arbitrary sleep proves idleness.

Required baseline artifacts:

- A fixed-content scroll trace with per-cycle retained counts/bytes and footprint.
- Native allocation-stack attribution for the largest live/peak contributors.
- A streaming table across history and retained-host sizes.
- A retention table distinguishing source, derived presentation, retained
  Rust/reactive row/section owners and layouts, realized native views, images and
  allocator-retained pages; shared allocations counted once. Framework native
  culling is already enabled and must not be mistaken for Rust owner disposal.
- Correctness results for the invariants below. Unsupported native automation or
  missing allocation symbols remain explicit gaps.

## Gate B — small, independently measured patches

| Patch | Primary owners | Evidence required before combining |
| --- | --- | --- |
| Shared transcript handles and narrow host projection | `apps/octarium-client/src/nsh/ui/conversation.rs`, `apps/octarium-client/src/nsh/window/session/hosts.rs` | Fewer DTO/model clones without mutating old callback snapshots or changing host custody |
| Incremental groups/DTOs | `crates/ui/ui-message/src/transcripts.rs`, `crates/ui/ui-message/src/groups.rs`, row projection | Stable topology updates touch changed groups/rows; topology/locale/namespace/context changes still rebuild correctly |
| Immutable text preparation and lazy Copy | `crates/ui/ui-message/src/view.rs`, `crates/ui/ui-text/src/document.rs` | Preparation hits on unchanged requests, correct invalidation and exact source capture/revalidation |
| Disposable parked reading resources | Client session host/reading view boundary | Mounted reading owners release while composer, selection policy and pending operations remain correct |
| Demand-aware, byte-accounted derived caches | Client runtime projection and `crates/ui/ui-message/src/transcripts.rs` | Cold bytes remain within configured budget; all active panes/children served; presentation identity survives reconstruction |
| Variable-height reader virtualization | Client reader plus `crates/ui/ui-message/src/view.rs` | Retained Rust row/section owners bounded by viewport/overscan/pins, beyond existing framework native culling, including very large individual outputs; stable anchors and native interaction |
| Raster sharing and encoded-byte admission | `crates/ui/ui-text/src/image/`, native image boundary | Lower duplicate URI/raster bytes and bounded in-flight work; last-listener cleanup and existing safety policy intact |

These are ownership areas, not permission to modify all of them at once. Resolve
the demand/identity and native selection design gates before cache eviction or
virtualization. If an experiment falsifies its hypothesis, stop that patch and
record the competing owner instead of combining speculative fixes.

### Gate B2 — generic algorithm is part of final delivery

Follow [the generalization design](generalization.md). Final acceptance requires
a shared, domain-neutral geometry/window/anchor module used by the message
reader and a second non-message list, with deterministic tests through its
interface. Fixed/variable heights, topology changes, old measurement rejection,
resize invalidation, distant pins and anchor deletion need coverage. The shared
module must not depend on client/session/message owners; do not indiscriminately
replace editor/terminal input virtualization. Both AppKit and GPUI exercise the
same algorithm and each retain real-window interaction/resource gates.

## Gate C — quantitative interpretation

Do not accept lower RSS alone as proof of lower live memory, or stable RSS alone
as proof that no leak exists.

1. **Fixed-content plateau:** after warm-up, repeated scroll/navigation must not
   accumulate native owners, subscriptions, queued jobs, live raster leases or
   revision payloads for the same content. Measure the per-cycle trend and retain
   the full bounded trace. A finite run can find a leak, not prove all leaks absent.
2. **Incremental update:** for topology-stable tail updates, full group rebuild
   count is zero after initial projection; unchanged rows do not incur recursive
   DTO cloning or repeated immutable preparation. Existing whole-list traversal
   may remain until virtualization; report it rather than claiming O(delta) for
   the entire UI pipeline.
3. **Viewport bound:** retained Rust/reactive row/section owners track visible
   content plus configured overscan and explicit pins, not all history. Realized
   native views are counted separately from application scopes. Source snapshots and compact
   indexes are reported separately and may still grow with history size.
4. **Derived-cache budget:** initial inactive-derived-data budget is 64 MiB, with
   unique shared bytes counted once. Active/pinned or nonreconstructible custody
   is reported outside that budget, never silently discarded to satisfy it.
5. **Images:** pixel reservations, actual PNG/URI bytes, native retained resources
   and in-flight decode/encode peaks are separate series. Equal-source repeated
   occurrences should share admitted preparation; distinct sources still obey
   budgets and show a readable fallback when admission is unavailable.
6. **A/B effect:** compare median and range over the three identical runs, plus
   allocation/owner counts that explain the effect. If footprint improvement is
   inside run-to-run variation, report it as inconclusive. Do not publish a
   percentage from the uncontrolled live-process observations.
7. **Responsiveness:** record scroll frame-time distribution, p95 publication
   latency, input latency and first-return cost of cold readers. An initial >10%
   median/p95 regression triggers investigation; this is a provisional review
   signal, not a replacement for existing UI interaction requirements.

After the baseline, choose numerical product budgets from the measured workloads
and documented supported hardware. Neither 64 MiB nor overscan of 1–2 viewports
is an accepted release default yet. There is no established target percentage of
whole-process memory savings.

## Gate D — correctness and lifecycle regression

Exercise the production path for:

- Append, streaming tail replacement, canonical/live handoff, group topology,
  locale changes, shared Markdown definitions and stale namespace replacement.
- Independent nested disclosure state, exact Copy, safe literal fallback and
  image actions bound to the correct immutable source.
- Paused reading while output arrives, jump-to-latest, resize/font changes,
  async image size changes and logical-anchor restoration after parking.
- Selection crossing viewport boundaries, keyboard focus, accessibility and modal
  return. If cross-boundary native selection is unsupported, that is a design
  blocker, not an undocumented regression.
- Active IME composition, native undo/selection continuity, unacknowledged edits,
  pending ACK/Unknown receipts and exact watermark delivery while parking or
  revisiting. Hidden or absent observation must not become operation retirement.
- Source switch/workspace replacement with stale delayed callbacks; no mutation
  of a new session by old reading resources.
- Image permit exhaustion, over-budget fallback, cancelled listeners, modal close
  and final lease release; no admission-limit bypass for performance.
- Terminal/parser/process continuity while hidden. Any scrollback-policy change
  requires its own decision and tests.

## Gate E — scoped checks and hand-off

The initial analysis changed documentation only. P0 source checks and actual
native canary results are now recorded in [P0 progress](progress.md); that record
does not mark this full checklist as passed. For subsequent patches, start with
the relevant crate README and current scoped tests. After each edit, check only
the affected package:

```sh
cargo ck -p octarium-client
cargo ck -p octarium-ui-sessions
cargo ck -p octarium-ui-message
cargo ck -p octarium-ui-subagents
cargo ck -p octarium-ui-text
# Run only the command(s) for packages actually changed.
# If their tests changed, also use cargo ckt -p <affected-package>.
# Targeted lib suites run through:
cargo nextest run -p <affected-package> --lib
```

Files/terminal changes use `octarium-ui-files` / `octarium-ui-terminal` instead.
Run applicable doctests separately with `cargo test -p <affected-package> --doc`.
Unit tests do not substitute for the actual native scroll loop. Before handing off
an implementation, perform the full workspace validation prescribed by the root
[README](../../../README.md), report existing unrelated failures separately and
attach the controlled A/B artifacts. Historical GPUI test names and the archived
Rust allocator probe are not current native acceptance results.
