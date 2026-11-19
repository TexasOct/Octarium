# Cold reading admission and native placement: first P1/P2 tranche

2026-11-15, main working tree. This is a bounded implementation, not completion
of viewport windowing, inactive-cache eviction, or the 500 MB memory gate. Other
contributors were changing this checkout concurrently. No running UI/daemon was
restarted, no user input was injected, and no transcript/terminal contents were
read for the live observations.

## P1: separate reading admission from composer custody

`nsh/ui/app.rs` now supplies an actual reading-visible memo, distinct from the
composer's composition-pinned visibility. `conversation/state.rs::admitted_source`
admits a transcript only when its exact session/incarnation/namespace is visible.
After its first visit, the same source remains admitted while parked. A hidden
replacement is cold; `None`, incarnation changes and namespace changes revoke
old admission. The existing keyed transcript owner still fences scroll callbacks.
The composer remains outside this gate and retains its native identity.

This prevents never-visited retained hosts from eagerly mounting transcript
nodes. It does **not** release a visited parked reader, stop worker projection,
evict authoritative history, or bound the active reader's row count. Retaining
visited readers is deliberate: selection, native accessibility and logical scroll
restoration are not yet sufficient to safely unload them.

Tests cover cold/visible/parked admission, session/incarnation/namespace changes,
and an actual mounted conversation: first visit adds exactly one reading scroll;
repeated parking/reveal preserves parent maps, scroll and composer NodeIds without
Create/Delete work. This is headless engine evidence, not native pixel/IME proof.

## P2: idempotent native placement

`nsh/gpui/native/placement.rs` tracks the applied device bounds, child logical
size and visibility. Stable placement skips repeated native bounds/frame/visibility
setters. Any parent-bounds change invalidates the child-size cache: AppKit's
width/height autoresizing can alter the child frame, particularly when fractional
logical dimensions round differently across display scales. Host ordering remains
parent bounds, child correction, then visibility. Tests cover stable repetition,
1×→2×→1× fractional dimensions, hidden geometry updates and reveal.

Native views, responder/IME ownership, PTY/input/ACK custody and deferred surface
removal remain unchanged. This change does **not** release a parked surface's
backing storage or establish a graphics-memory reduction. Actual native frame
and display-transition acceptance remains open.

An independent review identified a separate pre-existing dirty change's focus
risk: `restoreFocus` checks last-frame `placed`, which can lag tree visibility.
A command can arrive before placement reconciliation, including first reveal.
That guard was already present before this tranche; it was not overwritten.
A future repair needs current source eligibility and delivery ordering, rather
than treating cached placement as focus authority.

## P0: independent running-UI observation

The dedicated observer timed out at the agent level, but saved a complete
600.005-second observation and report. Its data were inspected rather than
silently rerunning the task. Full report: `/private/tmp/octarium-p0-latest-ui-report.md`;
raw numeric/sanitized stack artifacts: `/private/tmp/octarium-p0-observer-mOKlS9wC/`.

PID70780, one identity throughout, 20:39:44–20:49:44 +0800:

| Metric | Start | End / peak |
| --- | ---: | ---: |
| Physical footprint | 1158.25 MiB | 1324.88 MiB / 1355.46 MiB |
| RSS | 1400.98 MiB | 1558.59 MiB |
| Allocated malloc bytes, rounded vmmap | 743.7 MiB | 793.0 MiB |
| IOSurface resident, rounded vmmap | 325.9 MiB | 357.1 MiB |

CPU increased 618.453 seconds over 600.005 wall seconds, or **103.07% of one
core on average**; 52/120 intervals were at least 80%, with a 282.67% maximum.
The observer verified mach timebase 125/3 and cross-checked `ps time`. Earlier
analysis that directly labeled raw rusage CPU values as nanoseconds is not a
reliable CPU-percentage baseline and must not be used to claim low CPU.
Memory measurements have a separate byte ABI and are not changed by this CPU
unit correction.

Two sampled IPC readers spent substantial observations in ChunkFrame/Serde JSON
decoding during one active interval. This warrants transport scaling work, but
unknown natural workload, delayed short stacks and no input→paint markers do not
establish a latency cause, leak, idle burn, or this patch's benefit. Allocator
empty regions, live allocation and graphics all contributed to the observed
retention. These VM categories overlap and must not be summed as business owners.
Strict 500 MB = 476.84 MiB remains unmet; even allocated malloc alone exceeds it.

## Validation and remaining gates

- Client `cargo ck` / `cargo ckt` and GPUI all-target checks pass after the changes.
- Focused admission, placement, scrolling and host-custody nextest selection:
  **51 passed**. Client library GPUI Clippy passes with `-D warnings`.
- Workspace formatting passed in the first gate run. Workspace check/Clippy were
  blocked then by E0282 in concurrent `ui/dock/tabs/tests/metadata.rs:196`.
- The first full wrapper run hit the tool's 240-second timeout after 1313 passed,
  0 failed, 13 ignored; it is **not** a completed gate. No owned Cargo process
  remained before the retry.
- A bounded retry failed in unrelated `octarium-acp` runtime isolation test
  `one_registration_host_isolates_fresh_sessions_and_retains_stopped_identity`,
  `crates/acp/tests/runtime/isolation.rs:65`: `A mutation cannot publish B facts`.
- A broader client selection exposed a concurrently added ordinary-edit chrome
  test failure at `nsh/ui/app/tests/composer_updates.rs:229`:
  `ordinary edits repainted chrome`. It was not weakened or silently counted as
  passing. The original marked-text sibling-control test passed in that run.

Gate logs: `/private/tmp/octarium-p1p2-gates-ii_uja80/` and
`/private/tmp/octarium-p1p2-tests-dvdwlsl4/`. Full-workspace success, real-native
focus/frame acceptance and controlled source-matched memory A/B remain open.

Next memory work still needs fenced reading demand/readiness, logical anchors
and selection/accessibility pins before visited-reader eviction; variable-height
windowing including huge individual outputs; and a surface owner/backing ledger.
Repeated setter suppression is not a replacement for those budgets.

## Follow-up: viewport capability and surface lifecycle ledger

The opt-in `scroll_memory/windowing.rs` test now exercises the locked NSH 0.5.1
`virtual_list` with `ListViewport::Parent`, the real projector and
`Reading::message_row`. An inner `each` keyed by full `RowId` rebuilds
message-local callbacks when a recycled Position changes identity. The probe
scrolls down/up, reverses rows, checks callback identity, narrows width from
700 to 360 points, then explicitly empties the source before shutdown.

| Source rows | Peak live row owners | Mounted / disposed | Live after clear | Measured row heights |
| --- | ---: | ---: | ---: | --- |
| 100 | 7 | 30 / 30 | 0 | 65–695 pt |
| 1000 | 8 | 26 / 26 | 0 | 65–587 pt |

These are separate ApproxTextEngine runs, not a native memory A/B or a claim
that all framework/native nodes have the same bound. Different mount totals
reflect different content near the visited ends. The simulated host accepts
core-generated ScrollTo commands through `EngineControl::scroll`; it does not
verify native clamping, screen hit testing or a paint/present ACK. Stage-tagged
layout observations prevent an old row layout from satisfying a later wait.
Explicit clear is important: locked engine Runtime teardown drops cleanup
closures without executing them, so Engine Drop alone is not an owner-disposal
acknowledgement. The probe waits for the explicit-clear stage and its subsequent handled
watermark before asserting zero live owners (stage 18 in the extended probe).

Run the opt-in probe with:

```sh
cargo nextest run -p octarium-client --lib --locked --offline \
  --run-ignored only --success-output immediate \
  -E 'test(parent_viewport_recycles_real_variable_height_messages)'
OCTARIUM_WINDOWING_MESSAGES=1000 cargo nextest run -p octarium-client --lib \
  --locked --offline --run-ignored only --success-output immediate \
  -E 'test(parent_viewport_recycles_real_variable_height_messages)'
```

Production reading remains eager. Logical anchor preservation on measurement
changes, follow-tail behavior, selection/copy across recycled rows, accessibility,
source replacement, media/tool outputs and an exceptionally large single row
still need acceptance. The capability result is not permission to evict pinned
reading or authoritative history.

The GPUI adapter also has opt-in numeric diagnostics:

```sh
OCTARIUM_NATIVE_SURFACE_MEMORY=1 ./target/debug/octarium-ui-gpui
```

Use only with a deliberately chosen instance/profile; this does not attach to
or instrument an already-running process. Default behavior is off. Lifecycle
records distinguish Host and Surface wrapper creation/drop, deferred removal
scheduled, successful `remove_surface`, inner removal failure, and an unavailable
window. Output is lifecycle-only, rate-limited to five seconds plus the final
run snapshot; snapshots are non-atomic. `pending` counts unclassified removal
attempts, **not** resident surfaces or backing bytes. Failed/unavailable removals
are separate outcomes, not successful reclamation. `backing_bytes=unknown` is
intentional: even successful framework removal does not establish immediate
IOSurface/Metal/allocator release. No native identifier or content is logged.
The hooks do not change the existing deferred removal or custody lifetime.

### Follow-up validation

Independent static review passed without required repairs:
`/private/tmp/octarium-windowing-lifecycle-review.md`. Client ck/ckt, GPUI
all-target check, both opt-in probe sizes and 52 focused tests passed. The
focused set covers admission, placement, lifecycle classification, scroll
fixtures and host custody. Actual native lifecycle transitions were not run.

Latest full-gate logs: `/private/tmp/octarium-windowing-gates-d7ahfg_o/`.
Workspace check passed. Formatting failed in other concurrent changes; those
files were not reformatted wholesale. Clippy stopped at concurrent
`crates/ui/ui-settings/src/preferences.rs:206` (`clippy::type_complexity`). The
isolated full wrapper run stopped with 473 passed, 1 failed and 5 ignored across
14 completed suite results, at
`nsh::ui::app::tests::composer_updates::ordinary_append_and_delete_keep_surrounding_chrome_stable_through_edit_ack`
(`composer_updates.rs:241`, `ordinary edits repainted chrome`). That failure was
not suppressed or counted as passing. The full workspace gate remains red.

No running UI or daemon was restarted and no live memory reduction was measured
for this follow-up. The strict 500 MB goal remains open.

## Follow-up: logical anchors before production windowing

The disposable probe now reserves ten uniquely identified projected rows for a
prepend and two for a tail append. After its original recycle/reorder/width
checks, it pauses in a middle row at a 24 pt intra-row offset. It measures via
`ElementRef::measure_scroll_position`, resolves the index against current rows,
and compares full RowId plus offset, not unchanged pixels or unchanged indices.
No manual anchor restoration is applied after the mutations.

The initial logical-position-only results were insufficient: review found
that the simulated host ignored `ScrollBy` compensation. The corrected host
applies `ScrollTo` and `ScrollBy` in batch order, maintains per-node offsets and
counts both kinds in its applied watermark. Before anchor sampling, a host
fence orders queued reports ahead of the measurement request. Paired row and
viewport page measurements in one layout commit now independently check the
reported host position, rather than relying only on core's pending-adjusted
logical position.

Corrected 100-row and 1000-row runs preserve that anchor through:

1. Prepending ten rows: index 50 → 60 or 500 → 510, same RowId and 24 pt offset.
2. A 300 pt measured diagnostic expansion of the preceding mounted overscan row:
   same anchor and offset. This is an explicit spacer expansion, not coverage of
   every streamed Markdown/media/tool-output resizing path.
3. Appending two rows while paused: no jump to the tail.

The baseline asserts the exact reversed-source RowId, middle index and 24 pt
intra-row offset; its measured page position relative to the viewport is −24 pt.
That page position also remains −24 pt after all three mutations. A negative
control arms dropped compensation only after this baseline. With
`OCTARIUM_WINDOWING_DROP_SCROLL_BY=1`, the prepend must fail: logical position
still reports the same row and 24 pt, but measured page position drifts from
−24 to 1911 pt. This is evidence that the geometry assertion detects a host
which fails to apply compensation, not native scrolling acceptance.

Parent-viewport lists do not own follow-end. The outer scroll-to-end callback
can report zero remaining distance before refined row heights settle: paired
post-layout geometry later found 1228 pt (100 rows) or 598 pt (1000 rows)
remaining. Consequently that callback is not accepted as proof of being at the
end. The probe then targets `list_ref.scroll_to_end(false)`, which pins the
modeled end as measured heights refine while forwarding movement to the outer
scroll owner. Two subsequent paired geometry observations both report zero
remaining distance. This is an explicit jump, not continuous follow-tail
acceptance. The scroll host is still simulated, with no native clamp/present,
selection or accessibility claim.

The extended workload changes owner totals: corrected runs had 100 rows peak
10, mounted/disposed 47/47; 1000 rows peak 11, mounted/disposed 51/51. Both cleared
to zero. These are not regressions against the shorter probe: more locations and
mutations are visited. Corrected positive and deliberately failing negative
logs are in `/private/tmp/octarium-anchor-final-7luvrnos/`. Earlier six-run logs
in `/private/tmp/octarium-anchor-probe-polbofe8/` predate the host correction and
must not be used as host-applied anchor evidence. Client ck/ckt passed after the
correction; the earlier 32 focused default tests and client library/tests Clippy
also passed before it. A subsequent callback-order hardening (waiting for commit
before the host fence, aggregating end-scroll/layout notifications without an
arrival-order assumption) could not be rerun: concurrent `ui-sessions` changes
blocked the first client check with E0277 at
`crates/ui/ui-sessions/src/controller/queue/control.rs:45`, E0308 at
`crates/ui/ui-sessions/src/controller/queue.rs:97`, and E0599 at
`crates/ui/ui-sessions/src/composer/view/queue.rs:59` (`Vec<UiText>` / `String`
transition). Later chained tests and Clippy therefore did not run; this final
source revision is not claimed green. Independent static follow-up review
passed for the final source (`/private/tmp/octarium-windowing-anchor-review-final.md`,
SHA256 `985feb6f01143737b1e79472bcc8fe00dcc1df0a829f8733ce77e2242757435b`);
that review does not replace the blocked rerun. The host fence only orders
already-enqueued reports, not global quiescence. Production reading remains
unchanged and full-workspace/native acceptance remains open.
