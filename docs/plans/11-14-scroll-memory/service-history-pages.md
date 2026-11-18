# Service history pages: backend and transport integration

Status of the original service tranche: API/service/wire paging implemented.
The subsequent [windowed subscription and history UI integration](windowed-history.md)
now replaces full historical bootstrap/resync in the desktop path. This document
records the earlier service tranche and its validation, not the later UI gates.
No old authoritative history is evicted; resident-memory acceptance remains open.

## Entry points

- [API query and result](../../../crates/api/src/queries.rs):
  `Query::SessionHistoryPage { session, before }` and
  `QueryResult::SessionHistoryPage(Arc<SessionHistoryPage>)`.
- [Page envelope](../../../crates/api/src/session/history_page.rs): session,
  service lifetime, opening incarnation, opaque view and older continuation,
  native entries and input accounting.
- [Service admission](../../../crates/service/src/backend/lifecycle/opening/pages.rs)
  validates the retained session, current native identity and original captured
  catalog authority. IO is executed by accounted opening workers, never while
  the service worker holds its registry lock.
- [Reader registry](../../../crates/service/src/backend/history/pages.rs) owns
  readers and adapter-local continuations, not a cache of history page payloads.
- [Wire DTO](../../../crates/wire/src/conversation/history_page.rs) and existing
  generic query lane transport the result. The original page-query tranche used
  schema **14/14**; current larger-page reads require **16/16**, with a paired
  client/daemon upgrade. The validation below predates that later schema change.

## Read and failure semantics

`before: None` opens a new fixed native view and reads its tail. Use the returned
`next_older` unchanged for older reads.

`anchor` (tail only, native entry id) starts the tail strictly before that entry, so
the client does not re-read the windowed snapshot it already displays. The client
passes the first identified entry of the snapshot's `history_entries`, and only on a
tail demand. Pi locates the anchor by a bounded reverse scan (16 MiB per line, 64 MiB
per search). A missing anchor, scan-limit hit or adapter without anchor support falls
back to the unanchored EOF tail; an anchor longer than 128 bytes or empty is ignored.
`anchor` is ignored when `before` is set. Older pages keep using only `next_older`. The service token must never be interpreted
as a file offset, session execution authority, event cursor or branch selector.
Tokens are scoped to service lifetime, reader and exact session/opening identity.
The service preserves the original catalog authority across continuation reads:
removing and re-adding the same local/native identity cannot revive an old view.
Admission, IO and completion adoption validate their respective fences.

Pages contain source append-order entries, including branch and hidden records.
They are **not** a full `HistoryBatch`, current-branch selection, settings state or
proof of complete ancestry. A parent may be outside the page. Native Pi reader
behavior is documented in [Pi paging](pi-history-pages.md).

A changed file, expired/evicted view or stale source is an explicit read failure
requiring a new tail, not an empty exhausted result. Unsupported adapters refuse
without falling back to full hydration or activating a runtime. Invalid input,
queue saturation and oversized entries are explicit errors. A file append resets
the current Pi fixed view too; append-stable views are not implemented.

## Bounds and cleanup

Current service policy:

| Resource | Limit |
| --- | --- |
| Concurrent page calls, including completed-but-unclaimed page work | 4 |
| Reader views | 32 |
| Adapter continuations retained per view | 64 |
| Idle view lifetime | 120 seconds |
| Entries per page | 512 |
| Source-record bytes per page | 512 KiB |
| Physical scan input per read | 2 MiB |
| Wire view/continuation length | 128 bytes |

Idle TTL starts again after successful IO. Readers in use cannot be evicted or
cleaned up underneath a read. Maintenance detaches expired readers and schedules
adapter destruction on an accounted worker, outside the registry lock. Retirement
requires both producer settlement **and** an empty reader registry; transient
cleanup-admission contention must not allow destructors to run on the service
worker through a registry replacement.

These are count and source-input bounds, **not** a global decoded-heap bound.
Adapter-owned reader storage, decoded `SessionEntry`/JSON overhead, retained query
outcomes, serialization and transport buffers have separate owners. DTO input
counter checks happen after deserialization and do not establish a pre-allocation
bound on untrusted JSON. Existing transport size limits remain relevant. A blocked
adapter is not forcibly cancellable by this synchronous port; admission limits
contain the number of calls, not their wall-clock duration.

## Verification — 2026-11-16

All fixtures use owned temporary data; no running UI, daemon, agent, or user
session file was stopped, restarted or modified.

- Pi service integration: 300 synthetic saved records, 3 pages, exact native
  records/parents after concatenation, unchanged source bytes and zero agent
  starts/commands. Retirement first remains pending, then completes after queued
  reader cleanup is executed and claimed.
- Registry tests: view/cursor caps, foreign service/incarnation, expiration,
  in-use retention, completion backlog, IO-after-touch, off-thread destruction and
  cleanup-admission contention. Focused paging + host-retirement run: **20/20**.
- Agent/service/wire library regression: **585/585** before three additional wire
  tests. Final wire run: **50/50**, including page result roundtrip, invalid page
  metadata/service identity and explicit schema-13 refusal.
- Client real Unix socket query test transports request, continuation, typed page
  result and source fences through the generic remote query lane. It is not a
  daemon-dispatch or native UI rendering test.
- Scoped `cargo ck` / `cargo ckt` pass for service, agents and wire. Final full
  workspace all-target check passes.
- Independent read-only review found a retirement race; after the registry-empty
  guard and contention test, the follow-up review found no remaining blocker in
  that retirement path.

Full workspace gate artifacts:
`/private/tmp/octarium-history-pages-gates-p8padztg/`.

- Formatting fails in concurrently edited native coverage files; no blanket
  formatting of others' work was applied.
- All-feature strict Clippy fails on `redundant_field_names` in
  `crates/pi/src/process/supervisor/stdio.rs:296` and `:410`.
- Full wrapper test run, `--no-fail-fast`: **3171 passed, 2 failed, 17 ignored** in
  standard summaries. One failed target, client library:
  - `ipc::backend::tests::discovery::unix_dormant_slash_discovery_keeps_workspace_observation_and_rpc_alive`:
    `Busy`, `service state is busy`, at
    `apps/octarium-client/src/ipc/backend/tests/discovery.rs:20:34`.
  - `nsh::window::tests::terminal::daemon_terminal_survives_workspace_navigation_and_retires_after_close`:
    `terminal navigation stalled`, at
    `apps/octarium-client/src/nsh/window/tests/terminal.rs:52:13`.
- Separate composer native harness passes 36 layout cases plus retained
  width/font/grow/shrink/UTF16/marked-text/keyboard checks, outside those totals.

The workspace is not all green. Tests were not weakened or excluded to hide
failures; the two failures have not been established as caused by this paging
change or independently cleared by this validation.

## Remaining integration

1. Define the client reading window and native branch/ancestry coverage contract.
   Preserve row identity, logical anchor, selection, Copy/AX and late-response
   fences. Source append order alone is not a sufficient UI rendering contract.
2. Add initial/loading-older/retry/reset/exhausted states and bounded in-flight
   requests; apply TTL, byte and count budgets to page and derived caches.
3. Separate bootstrap/live metadata, permissions, input and receipts from bulk
   historical reading demand. A new page query alone does not fix oversized full
   subscriptions.
4. Change daemon retention only after every evicted record has verified native
   or durable reconstruction. Preserve sole volatile observations and input/IME/
   delivery custody.
5. Run frozen-workload native UI/daemon A/B memory and interaction-latency
   acceptance. The under-500 MB resident target remains unverified.
