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
tail demand. The ordinary Pi page query uses a reverse scan. A missing optional
anchor or an adapter without anchor support falls back to the unanchored EOF
tail. Empty anchors and anchors longer than 128 bytes are ignored.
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

## Strict saved Pi bookmarks

`SessionHistoryAround` retains the existing membership and branch proof before
and after IO. For a confirmed Pi session with no attached or starting runtime
at admission, the opening worker can build or reuse a pinned file index. The
indexed reader checks the native branch too and reads exact ranges with the
bookmark in the window, even if newer records would fill the page. Ordinary
tail queries do not build indexes. Unsupported or out-of-budget index builds,
and files that cannot be indexed under the stricter record rules, keep the
existing strict read path. A changed file invalidates old cursors; only a new
bookmark query can rebuild the view.

## Dormant cold openings

An opening of an already confirmed saved Pi source may keep only a bounded tail
window resident instead of hydrating the whole batch. The same accounted reader
that serves strict pages is pinned by the opening, so the window, later exact
reads, unread counts and bookmarks all describe one file revision.

- Admission requires a confirmed binding that still matches the resolved native
  locator, no runtime generation, no start in flight and no retirement. An
  unbound import, a discovered-but-unconfirmed session, a live session and any
  adapter without `supports_history_index` keep the full read.
- Policy is 128 entries and 4 MiB of returned records inside the existing 512
  MiB / 128 KiB-record index budget. The adapter refuses a window whose omitted
  prefix needs stateful replay (detached background-task/subagent records,
  unknown records, or malformed `context_edit`) or exceeds fact/scan budgets,
  falling back to the compatibility full read only for those legitimate format/
  budget refusals. Ordinary `toolCall`, non-detached `toolResult`, `compaction`,
  `branch_summary` and non-detached `custom_message` records are folded into
  the prefix counts and stay cold. Transient `Busy` / `QueueFull` contention on
  `admit_cold_open` / `open_cold` retries briefly in the worker (5 x 5 ms) and
  otherwise surfaces a retryable `history_error` rather than silently hydrating
  full history.
- The snapshot carries `ReadingWindow` offsets from that revision, while
  `Query::History` still materializes exact source bytes: a cursor inside the
  omitted prefix is answered completely, an unknown cursor keeps the existing
  `Rejected` semantics, and neither the window nor its byte cap clips the reply.
  Those bodies are delivered once to the original request and are not retained.
- Unread counts and the strict bookmark boundary come from the pinned canonical
  branch, never from the window. Mark-read revalidates the pin before the
  durable CAS.
- Starting Pi is gated: `prompt`, runtime intents and settings setters cannot
  start a runtime from a suffix. They first promote the same revision to a full
  reducer state (bounded retry on reader contention) and only then start. A
  failed read stays a retryable opening error instead of a partial bootstrap.
- An append or replacement under the pin is noticed by the idle tick; the cold
  state and its window facts are dropped, the session reports a retryable
  `ReadFailed`, and `Retry` reads a fresh window or the full batch from the same
  binding. Retirement clears every cold pin before page cleanup so reader
  registry retirement still reaches zero.

This path changes resident service state only. Agent transfer, the wire contract,
the 16 MiB first-import capture bound and explicit full-history semantics are
unchanged, and behavior gains no new file writes.

### Opening-fact budget

The index keeps title and rename strings verbatim up to 64 KiB and selection
strings up to 16 KiB (8 MiB total). An oversized fact no longer fails the
build: the index stays usable for strict bookmark pages and only the dormant
window refuses, because a window must publish the exact same opening facts as
the compatibility read.

### Verification — 2026-11-24 (isolated, in-process)

Same harness, same 24 KiB records, short first prompt; `vmmap -summary` of the
test process before opening, after a dormant window, and after promoting the
same revision to a full reducer state (debug build). The full-hydration column
is what the pre-split cold open did.

| Saved source | Baseline | Dormant window | Full hydration |
| --- | --- | --- | --- |
| 64.1 MB, 2,600 records | 3.4 MB footprint / 439 KiB heap | 16.4 MB / 12.1 MB | 241.2 MB / 223.9 MB |
| 148.1 MB, 6,000 records | 3.4 MB / 439 KiB | 17.3 MB / 12.6 MB | 536.5 MB / 515.5 MB |

The window stays flat because it holds 128 rows plus the compact index; the
reducer state scales with decoded body bytes (about 3.5x the JSON source). This
is service state in a test process, not daemon RSS, transport buffers or a
client window, and not a P95 latency measurement.

### Verification — 2026-11-24 (isolated daemon, Unix IPC, release)

Release daemon and release probe, one isolated daemon per run, fixture of 24 KiB
records with a short first prompt, `observe_session_detail` at a 300-item
observation limit. The two runs differ only in prefix provability: a tool result
in the omitted prefix forces the compatibility full read, which is the pre-split
behavior. `vmmap -summary` samples the daemon process.

| Saved source | Prefix | First detail | Idle footprint (2 s / 30 s) | Idle heap |
| --- | --- | --- | --- | --- |
| 64.1 MB, 2,600 records | provable | 63.7 ms | 30.7 MB | 12.7 MB |
| 64.1 MB, 2,600 records | tool result | 151.0 ms | 263.3 MB | 224.0 MB |
| 148.1 MB, 6,000 records | provable | 84.2 ms | 31.4 / 31.3 MB | 13.3 MB |
| 148.1 MB, 6,000 records | tool result | 311.6 ms | 556.0 / 555.9 MB | 515.1 MB |

Soaks on the 148.1 MB session (5 minutes / 45 reads, and 2 minutes / 18 reads)
kept in-use heap at 13.3-13.4 MB and footprint between 19 and 68 MB with no
upward trend, so scrolling churn is bounded and does not accumulate. The window
path reports `timeline_start = 5872, omitted_entries = 5872`, which is the
adapter window plus the caller's narrower observation window.

Debug builds report the same heap (12.0 MB / 223.8 MB at 64.1 MB, 12.6 MB /
515.4 MB at 148.1 MB) with slower first detail, because the cost is stored
history rather than code.

### Page cost and allocator behavior

One 12.6 MB page moves the daemon footprint by roughly four page-bytes (decoded
page, wire conversion, serialized fragments) while in-use heap returns to the
idle value after every page; three pages in a row stayed at 120-138 MB footprint
with 12.7-13.3 MB heap instead of growing per page. Freed pages are returned
lazily: the debug build decayed from 94 MB to 49 MB over 100 s, and the release
soak above oscillated without trend. `malloc_zone_pressure_relief` was measured
on this platform and released zero bytes, so no purge hook was added.

The single-session measurement above predates `BorrowedSessionHistoryPage` /
`BorrowedQueryResult::session_history_page` in `crates/wire` and
`apps/octarium-daemon`, which now serialize `&SessionHistoryPage` directly
without the intermediate `WireSessionHistoryPage::from(page)` copy (covered by
byte-equivalence tests in `crates/wire/src/catalog.rs`).

### Concurrent cold openings and burst paging (isolated daemon, release)

The same 64.1 MB / 2,600-record fixture across multiple open sessions and
workspaces, followed by simultaneous `SessionHistoryPage` reads behind a
barrier (`vmmap -summary` on the release daemon; transient `busy` responses from
`try_history_binding` retried up to 5 ms):

| Shape (ws x sess) | All open (footprint / heap) | Burst 30 ms peak | Post-burst / +30 s | Completed |
| --- | --- | --- | --- | --- |
| 1 x 4 (256 MB JSONL) | 72.3 / 49.3 MB | 252.2 / 49.4 MB | 203.3 / 49.3 MB | 4/4 (0 retries, 141.5 ms) |
| 1 x 8 (513 MB JSONL) | 113.5 / 98.0 MB | 299.8 / 98.1 MB | 175.0 / 98.0 MB | 4/8 (`QueueFull` on 4, 154.3 ms) |
| 4 x 1 (256 MB JSONL) | 70.9 / 50.1 MB | 255.7 / 125.6 MB | 74.8 / 50.0 MB | 4/4 (2 retries, 856.0 ms) |
| 4 x 2 (513 MB JSONL) | 126.8 / 98.2 MB | 596.9 / 461.6 MB | 220.5 / 98.3 MB | 8/8 (5 retries, 739.9 ms) |

Idle resident heap scales linearly at ~12 MB per cold-opened session instead of
hydrating ~224 MB each (a prior cap that counted cold pins against the 2-slot
bookmark index cache hydrated sessions 3–4 at 472.0 MB in 1 x 4). In-use heap
returns to baseline within 80 ms after every burst; per-workspace `JOBS = 4`
admits 4 concurrent page reads per workspace and rejects excess burst with
`QueueFull`, while cross-workspace bursts serialize through the daemon IPC
query blocking semaphore (`4` active) and transient `RegistryBusy` retries. Not
measured here: live daemons, 30-60 minute drift on real data, client cache and
P95 latency.

## Bounds and cleanup

Current service policy:

| Resource | Limit |
| --- | --- |
| Concurrent page calls, including completed-but-unclaimed page work | 4 |
| Reader views | 32 total per workspace service (including dormant cold pins); at most 2 bookmark-cache indexed views |
| Index construction | 1 active build per `(session, incarnation, native)` fence; at most 512 MiB input (including header read-ahead) and 128Ki records per build |
| Adapter continuations retained per view | 64 |
| Idle view lifetime | 120 seconds |
| Entries per page | 512 |
| Resident tail window for a dormant saved opening | 128 entries, 4 MiB of returned records |
| Concurrent exact saved-history reads | 1 per workspace service; results are delivered once and never retained |
| Pi unanchored tail and continuation reads | 16 MiB returned native records; 64 MiB physical reads including read-ahead. Count-only anchored reads are unchanged. |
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
