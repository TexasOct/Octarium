# Windowed subscriptions and main-stream history

Updated: 2026-11-17. **Implemented in the working tree; native acceptance and the
500 MB memory target remain open.** This page supersedes the intermediate
separate saved-history interface, which was removed at the user's request.

[Plan index](README.md) · [Overall history design](session-history-window.md)
· [Service page query](service-history-pages.md) · [Pi paging port](pi-history-pages.md)

## Current interaction

There is no “已保存的历史” entry, separate archive panel, archive/source toggle,
or second history scroll. The conversation has one reading and its existing
composer:

- Startup and observation refresh subscribe to a recent reading window.
- Upward reading starts prefetch within three quarters of a viewport of the top,
  before reaching the hard edge. There is no persistent earlier-message button,
  loading row or pull hint. Wheel demand also works at zero offset when folded
  content leaves too little overflow to emit another scroll callback.
- Fast reads have no visible loading feedback. If the request is still pending
  after 300 ms near the top, a small pointer-transparent spinner appears over the
  reading; completion removes it without changing the list extent. Reduced-motion
  preferences suppress its rotation. Failure alone offers an explicit retry.
- Request admission coalesces wheel/offset callbacks. Page arrival, layout and
  metadata observation do not recursively fetch pages or retry a failure.
- Earlier-reading demand pauses follow. Jump to latest restores follow and targets
  the list's measured end, not a stale outer scroll extent.
- Nonzero list offsets use keyed prepend compensation. At the exact top, demand
  captures a row/offset anchor and restores it after the splice; source changes or
  intervening navigation invalidate that restoration. The stream scrollbar is
  explicitly enabled; other surfaces retain their existing scrollbar policy.
- Background daemon observations remain independent of which session is focused.
  Only explicit history demand starts page I/O; receipt polling starts none.

The parent reading now uses the locked NSH `Parent` virtual list inside its
existing scroll. Position-recycled cells contain an inner keyed scope using the
complete `RowId`, so a recycled position is not callback or disclosure identity.
Reading and follow state are retained by logical session and message namespace;
native composers remain independently keyed by their complete host identity.
Expanded descendants and a single unusually large row are not separately
virtualized by this change.

## Exact ancestry, not append-order adjacency

Native pages can contain other branches, hidden records and unknown envelopes.
They are not automatically the active conversation. `Transcripts` joins only the
exact parents of the observed recent boundary, or the explicit native leaf when
an oversized recent record leaves an empty window. An exact fetched producer
can supply missing boundary metadata, including a compaction producer.

Duplicate IDs and cycles are rejected. Missing ancestors are a gap, not proof of
root/exhaustion. This uses a detached display projection: its effects, settings
and inferred state never replace daemon/session authority.

Older pages and the canonical recent suffix share one retained projector and
namespace. The source revision includes the page content identity, so page
arrival reprojects without requiring a new daemon revision.

The cache remains bounded while reading far back. When newer pages roll out,
reader-scoped proof retains only IDs/parents from the current verified window,
not accumulated historical payloads. It can continue from an exact previously
verified parent. The reading explicitly marks the intervening gap before recent
messages rather than pretending the old and recent windows are adjacent.
An unrelated native source invalidates that proof. A moving recent boundary can
retain it only through exact parent links in a bounded 64-record recent metadata
bridge; no append-order or runtime-epoch inference is used.
Fresh native exhaustion disables further older demand; unresolved ancestry is
not treated as an endless load request. The diagnostic gap remains explicit.

## Unified message-window ownership

`nsh/runtime/history.rs::SessionMessageManager` is the worker-owned entry point for
bootstrap, real-time observations, history receipts, locale changes and explicit
history demand. The retained window state (entries, custody, pins, observed proofs,
reader continuity, viewport and older-page merges) lives in
`octarium_ui_message::window::MessageWindow`; the manager only supplies transport
pages, entry-count allowances and logging. The immutable model publishes rows and
availability; it no longer owns a second mutable page/projection store. `Transcripts`
remains the shared renderer-facing projector, not a second authority reducer.

- Display ownership is scoped by service, logical session and native session file.
  A SEND-triggered runtime/opening epoch change fences operations and old receipts,
  but does not replace the message window. Confirmed source replacement or
  authoritative removal does replace it.
- Connection acquisition is not source replacement. A failed reconnect or an
  observer whose bootstrap has not arrived cannot prune parked message owners as
  though it supplied an empty authoritative membership list.
- Transport-cache TTL/eviction and failed reads update availability without
  clearing already-admitted display entries. A refreshed reader must reconcile
  through identical native records; a disconnected or conflicting candidate
  cannot overwrite the old window, including on its second page.
- Admission checks a per-window ceiling of 4,096 entries, with at most 32
  payload-bearing windows. Display retention is count-only: encoded payload
  size neither evicts rollover custody nor rejects an otherwise admissible
  history record. Without an explicit visibility/pinning contract it does not
  evict a different reading to admit a new payload. Insufficient count capacity
  preserves the reading and reports backpressure; explicit retry can reconsider
  the candidate once.
- A complete old reading does not disable retry of a rejected refresh. Invalid or
  exhausted disconnected readers reopen only on explicit demand; status polling
  starts no network retry.
- The reading subtree is retained by logical session across native composer
  replacement. Each composer still mounts under its complete host ID, with its
  original focus, permission, composition and receipt guards.

These display count bounds are separate from the byte-bounded transport cache.
Encoded-size accounting is telemetry only; the former 64 MiB window and 16 MiB
viewport admission/eviction limits have been removed. Counts do not bound payload
bytes, decoded objects, projected rows, text preparation, allocator capacity or
native resources. Large messages can therefore increase memory use substantially.
Inactive-window eviction with real visibility/selection pins and full
fixed-workload memory acceptance remain open; this change does not claim a
complete 500 MB resident-memory cap.

## Per-session viewport, streaming and navigation

The manager admits observations, page receipts and navigation through the same
source fence. `runtime/history/navigation.rs` defines logical viewport, follow
and JumpLatest intents; the immutable model publishes their accepted state.

- A paused reading reports its first visible `RowId`, intra-row offset and visible
  row IDs. The manager retains those exact native records and a finite surrounding
  neighbourhood, even when the daemon's recent suffix advances. Returning to the
  session restores the logical anchor after list measurement, not an old absolute
  pixel offset. Late measurements are rejected after newer navigation or a source
  change. Unknown native source metadata alone is not replacement evidence.
- Viewport neighbourhoods target 1,024 native records. Visible pins may require
  more records, up to the existing 4,096-entry ceiling; they are not silently
  evicted to meet the target. More than 4,096 pinned records reports backpressure
  and preserves the previous accepted window. Payload bytes do not remove
  neighbours or reject a large visible pin. Each admission uses its own window's
  count allowance; the 32 payload-window ceiling remains a separate count bound.
  Neither count is a Rust heap or resident-memory bound.
- Stream revision is checked independently of canonical source revision. Keeping
  a verified older prefix never returns the entire old projection: current live
  blocks, stream epochs and committed handoffs still use the original projector.
  Being paused changes follow, not whether incoming tokens are observed.
- JumpLatest is a separate window-replacement transition. It fences old page
  receipts, releases retained historical payloads/proof and the old projector,
  assigns a fresh display namespace, and projects the current observed recent
  suffix and live tokens. The UI follows the measured new list end. Native
  composer/input custody is unchanged, and a pending older result cannot refill
  the discarded window. A fresh full-history download is not required.
- Large upward scrolling first consumes undisplayed ancestors already in bounded
  cached pages. A clipped display is not proof that the remote cursor was consumed.
  Older-directed buffering and explicit backpressure prevent advancing that cursor
  while cached ancestors cannot fit around the current visible pins. Reader
  replacement still requires exact overlap before it can replace a parked window.

Virtualization releases off-window mounted row owners; the manager separately
bounds retained message payloads. Neither mechanism is a byte cap for prepared
text, expanded descendants, native graphics or a single huge live/control value.
Selection/accessibility pins and dual-host native scroll restoration still need
acceptance. No cumulative projector-owned payload cache was found in the scoped
source audit, but that is not a measured allocator-release guarantee.

## User input and queue interaction

The message window does not own submission or queue authority. The existing
composer, original receipt and authoritative queue snapshots remain responsible
for submitting, queued, running, refused and unknown-delivery states. In
particular:

- A successful history read, viewport trim, session switch or JumpLatest is not a
  send acknowledgement and cannot clear a pending draft or queue item.
- Equal text is not item identity. Distinct queue IDs, attachment occurrences,
  image counts, mutability and pause/resume capabilities survive windowed
  subscriptions unchanged, even when an oversized newest history entry is omitted.
- Only the correlated original delivery receipt clears its frozen draft
  occurrences. Refusal retains recoverable input; an unknown receipt does not
  grant automatic replay. Queue edits, cancellation, priority and resume continue
  to use the original lease/item and receipt-plus-snapshot checks.
- Accepted user messages and live previews use the existing message projector;
  they are not inserted optimistically as fabricated committed history. The
  manager checks `transcript.sources` and `transcript.stream` independently of the
  general snapshot revision. Queue-only publications still update the composer
  through the existing session projection without rebuilding unchanged messages.

A source-only user-message regression failed before the fix with unchanged
general/stream revisions. The focused input/queue batch now passes 63 tests: exact
queue occurrence preservation through windowing, pending/delivered/refused/unknown
receipts, draft recovery, SEND host replacement, live handoff, history retention
and navigation fences. Log: `/private/tmp/octarium-input-queue-final.log`. These
are typed/worker and headless UI checks, not native input/paint acceptance.

## Content-safe diagnostics

The client emits `client.message_window.changed` only at demand, failure,
viewport rejection and JumpLatest boundaries. It records finite stages/error
codes and page/entry/encoded-byte counts. The daemon emits `history.page.read`
for admission, native opening/reading failures and completion, preserving finite
causes such as `source_changed`, `scan_limit`, `oversized`, `scope_changed` and
`view_changed` before they become a public API error. These are info-level events,
not per-token, per-poll or per-paint logging. They include no message content,
file paths, native IDs, opaque cursors or raw error strings. They do not currently
provide a shared cross-process source-correlation identifier.

## Subscription and cache bounds

Desktop startup **and** observation resubscription use `Windowed`, not a full
history bootstrap. Wire schema is **19/minimum 19**: deploy client and daemon
together. Full and metadata modes remain distinct explicit interfaces.

The daemon projects history before serialization and before keeping the
subscriber's delivered baseline. The reading window retains the latest **300
timeline items by count only**, without a historical-payload byte cutoff or a
shared bootstrap byte allowance. Initialization and subsequent updates use the
same count limit. A large retained record does not shorten the suffix; completed
activities referenced by retained tool calls/results keep their full outputs.
Unreferenced completed activities, unrelated hidden history and metadata raw
payloads remain excluded. First-message title previews are still UTF-8-bounded
before copying; that preview limit does not truncate transcript messages.

This count limit is **not a total serialized-snapshot or heap cap**. Live
activity, permission, input, queue, editor and delivery facts are not silently
truncated. Transport object limits still apply: a large history or live/control
payload can produce an explicit Oversized failure rather than a byte-truncated
reading. Canonical daemon conversation retention is not yet evicted.

History reads now request up to 512 native entries / 512 KiB source bytes /
2 MiB scan work per page, rather than 128 / 256 KiB / 1 MiB. These are source
records, not visible message counts: hidden records, branches, collapsed groups
and the byte ceiling affect how many messages become visible. The paired wire
schema change prevents older clients from rejecting the expanded page limits.

Client history cache bounds are 32 payload-bearing sessions, eight pages per
session, 8 MiB retained encoded payload globally, 2 MiB per encoded page, four
outstanding requests including invalidated receipts, and 120 seconds of idle
TTL. Background revisions do not renew TTL. Reader/service/session/version fences
reject late results. Decoded entries, projected rows, prepared text, caller-held
values, native views and transient serialization are outside that encoded budget;
it must not be presented as an 8 MiB process-memory bound.

Pi currently provides the bounded native-file adapter. Other adapters fail
explicitly when the paging port is unsupported; there is no silent full-hydration
fallback. A Pi reader resets when its fixed source file changes. Durable local
content caching across application restarts and an event-resume log remain future
work; this implementation does not claim otherwise.

## Validation of viewport and live-stream rules

A stream-only regression was reproduced before its fix: a changed stream revision
with unchanged canonical source revision did not update the manager's published
rows. A second regression showed that retaining the entire previous projection
froze new tokens when a reconnect boundary was missing. Both now pass while
verified older messages remain present.

The latest focused batch passed 67 tests covering those cases, saved viewport
retention across a sliding recent suffix, bounded 4,000-record scrolling, visible
pin admission, cached older frontiers, disconnected replacement readers,
JumpLatest receipt fencing, service paging and content-safe logging inventories.
Affected package checks/test compilation and the client all-target
`nsh-gpui,scroll-memory` check passed. Scoped Clippy was attempted and remains
blocked by the existing Pi `redundant_field_names` errors at
`crates/pi/src/process/supervisor/stdio.rs:296` and `:410`.

Artifacts: `/private/tmp/octarium-message-rules-final.log` and
`/private/tmp/octarium-message-rules-clippy.log`. These are worker/typed-query and
headless checks, not native viewport, physical-input, selection, IME or paint
acceptance. Fixed-workload footprint comparison and the 500 MB target remain open.

## Validation of unified window ownership

Two regressions were reproduced before their fixes: runtime generation changes
cleared loaded cache pages, and advancing the recent boundary removed verified
older rows. Both now pass. The final focused batch passed 44 tests covering cache
identity/late receipts, display admission and replacement-reader reconciliation,
exact-parent projection, explicit retry, typed IPC/icon architecture guards,
diagnostic scroll ownership and stable reading nodes while SEND replaces the
native composer. Client and ui-message checks and test compilation passed;
client all-target checking with `nsh-gpui,scroll-memory` also passed.

The mounted reading test uses the real production component in a headless engine:
old reading scroll IDs survive while a new composer is admitted. It is not a
native selection, IME, geometry or paint acceptance test. Scoped Clippy is blocked
by concurrent Pi `redundant_field_names` and ui-terminal
`empty_line_after_doc_comments` / `needless_borrow` warnings.

A full workspace validation was also attempted: workspace check passed; the
first serial test run reported 3,264 passed / 8 failed / 17 ignored standard
tests, with additional custom native harness output counted separately. Three
failures exposed and led to fixes in this work: typed IPC boundary ownership,
the retry icon and the diagnostic structural assertion. All three then passed
in the final 44-test batch. Other failures concerned service state logging,
Unix socket path length in the isolated test environment, and a document test
without a reactive runtime. These failures are not silently excluded or claimed
to be unrelated without diagnosis. Full workspace formatting and Clippy also
remain non-green in the concurrently modified tree. Artifacts:
`/private/tmp/octarium-unified-message-gates-_s9tcr2l/`.

## Validation of the seamless-prefetch refinement

- Affected agent-protocol, Pi, wire, service and client package checks and test
  compilation passed; client all-target checking with `nsh-gpui,scroll-memory` passed.
- Fifty-nine focused tests passed: prefetch direction/geometry/coalescing policy,
  existing cache/source fences, Pi paging, exact expanded wire boundaries and
  schema refusal. The service Pi fixture returned 1,068 original records in
  pages of 512 / 512 / 44, without agent activation or source modification.
- A scoped read-only review found no remaining concrete blocker after retry and
  navigation-generation anchor fixes. This does not replace native acceptance.
- Scoped Clippy remains blocked by concurrent ui-terminal observation warnings
  (`empty_line_after_doc_comments` and `needless_borrow`), outside this refinement.

## Validation of the original main-stream change

- Affected client, ui-message and i18n package checks and test compilation passed.
- Client all-target checking with `nsh-gpui,scroll-memory` passed.
- Seven ancestry/projection tests passed: branch filtering, missing links,
  duplicates/cycles, stable recent IDs, empty-window leaf, exact producer fallback,
  rolling-window proof/source reset and shared unchanged projection.
- Twenty-one focused client tests passed, including sixteen cache tests, fresh
  exhaustion, and recycled-scope diagnostic conservation.
- The existing opt-in real-engine/variable-height list probe passed after this
  change: 100 source rows, peak 10 live row owners, 47 created/47 disposed and zero
  live after explicit source removal. Its keyed prepend anchor remained at
  24 pt intra-row / -24 pt viewport-relative position. List-targeted final end
  geometry was zero. This probe simulates the scroll host: it is not a native
  window, physical input, paint/present or selection acceptance test.
- A final read-only scoped source review found no new concrete blockers.

Scoped Clippy was attempted but blocked by unrelated redundant field names at
`crates/pi/src/process/supervisor/stdio.rs:296` and `:410`. The workspace is being
changed concurrently; this is not an all-green workspace validation claim. No
live application or daemon was restarted for this change.

Native dual-host prepend/follow, selection/accessibility across recycled cells,
physical input latency and fixed-workload before/after footprint still require
acceptance. No measured saving or below-500-MB result is claimed here.
