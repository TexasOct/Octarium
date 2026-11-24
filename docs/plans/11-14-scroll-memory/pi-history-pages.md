# Agent-neutral bounded history paging

Status: Pi and Codex can serve read-only native pages through the neutral port;
ACP cannot. Pi now applies source-byte budgets to ordinary tail and
continuation reads over the existing IPC. Count-only anchored reads retain
their existing behavior. Cold opening without full hydration and client
byte-bounded caching remain separate work.

## Public seam

Owned by `octarium-agent-protocol`, not Pi:

```rust,ignore
fn AgentCatalog::open_history_pages(
    &self,
    workspace: &Path,
    identity: &NativeSessionIdentity,
    limits: HistoryOpenLimits,
) -> Result<Box<dyn HistoryPageSource>, HistoryPageError>;

trait HistoryPageSource: Send {
    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError>;
}
```

The catalog default explicitly returns `Catalog(Unsupported)`. It never calls
`open_saved`, starts a native runtime, migrates storage or hydrates everything
and slices the result. Sources are worker-owned, synchronous and object-safe;
drop releases read resources only. Byte/work limits do not themselves impose a
wall-clock deadline on network or filesystem operations. Remote adapters need
bounded native calls/timeouts as well, not a UI-thread invocation.

`DirectoryCatalog` forwards only through a captured immutable owner. Scoped
catalogs verify membership epoch, exact native identity and owning agent before
opening. Composite catalogs without a captured owner and unscoped compatibility catalogs refuse;
callers use
`bound_catalog(local_session)` plus its confirmed native identity. A native ID
is not assumed equal to a local resource ID. Consumers must still reject stale
asynchronous completions after opening; a reader is not membership authority.

## Pagination semantics

- `None`: the tail of this source view, NOT a fresh live tail on every read.
- `Some(continuation)`: exclusive older records. Continuations are reader-bound,
  bounded opaque in-process capabilities, not file offsets, service revisions,
  execution leaves or serializable wire cursors.
- Entries retain stable source order, oldest first within a page. The source
  may be append-ordered and branched; parents may be outside the returned page.
  A page does not prove global ID uniqueness, complete ancestry or active leaf.
- Repeating the same request with the same limits is stable, not an iterator
  that consumes hidden mutable position. Different limits can change boundaries,
  never reorder or change records in the pinned view.
- `next_older == None` means source-order exhaustion, not budget exhaustion,
  failed loading or a filtered-away malformed/oversized record. Format-defined
  blank separators may be skipped, but their reads count against scan work.
- Source mutation can either preserve an adapter's immutable snapshot or return
  `ResetRequired`. It may never silently combine different views. The latter
  requires a new source/tail; this contract does not promise append-stable cursors.

Pages contain domain `SessionEntry`, not provider JSON or `HistoryBatch` full
replacements. They carry neither authoritative leaf/settings nor execution
permission. Page adoption needs session/branch/service/incarnation/request
fences at the service boundary. Global uniqueness and branch assembly need
separate bounded indexes/coverage, not assumptions about partial pages.

## Budgets and typed outcomes

| Value | Default | Hard ceiling / meaning |
| --- | --- | --- |
| `HistoryOpenLimits` | 65,537 input bytes | 4 MiB; bounded metadata inspection including read-ahead; no whole-source index construction |
| `HistoryPageLimits.max_entries()` | 512 | 512 source entries |
| `with_byte_budget(returned, scanned)` | Not set by default | `0 < returned <= scanned <= 64 MiB` (native bytes, not heap or wire size) |
| Continuation payload | adapter-defined | 4 KiB, reader-scoped, redacted Debug, no serde |

Validated constructors/private fields prevent zero or unbounded caller budgets.
Adapters may refuse smaller unsupported budgets. Enforce budgets before decoding
or fetching huge source records. The Pi catalog uses 16 MiB returned and 64 MiB
scanned for unanchored reads with no explicit byte budget, including continuation
reads. Count-only anchored reads retain their existing reach. Callers opting in
to a byte budget bound anchor lookup and returned records together. Returned
`source_bytes` and `scanned_bytes` are accounting values, not heap residency. Derived projections/raw values and
allocator overhead still need service/client byte accounting.

`HistoryPageError` distinguishes catalog refusal/unavailable/denied/missing/I/O,
invalid limits, foreign/invalid continuation, reset required, malformed entry,
oversized entry and scan limit. A valid tail before an oversized older entry may
succeed with its exact continuation; the next read reports `OversizedEntry`, never
skips it. This revision does not expose range-reading a huge record: that requires
an additional bounded content-reference capability. Do not retry forever with
unchanged limits or translate these errors into `Exhausted`.

The page/error types are non-exhaustive for additive evolution. Error `Display`
is generic; nested catalog errors and Debug may contain diagnostics and are not
sanitized public/wire payloads. Transport token expiry, cancellation, cache TTL,
LRU and selection pins belong to the future service/wire layer, not this reader.

## Adapter responsibilities

| Adapter | Current status / future implementation boundary |
| --- | --- |
| Pi | Regular v3+ saved JSONL file, reverse block reads, exact native records and descriptor/path revision checks. Its opaque continuation contains an exclusive file boundary. |
| [Codex](../../../agents/codex/README.md#backward-history-paging) | Public `thread/items/list` provides read-only pagination without starting or resuming the thread. Current native batch and scan bounds are adapter-owned; a read with caller byte budgets is refused before another RPC until budgets can be enforced on response input and page output. Do not parse the private rollout file as an alternative. |
| [ACP](../../../agents/acp/README.md) | No native read-only history query. `session/list` pages metadata only. Opening a bound saved session may use `session/load`, which activates the runtime and replays history; a history query never does so. A bounded page source over already retained history remains separate work. |

New adapters implement this port without importing Pi, interpreting Pi offsets,
changing the catalog trait or exposing their native cursor schema to consumers.
A stable index/immutable remote snapshot is valid; Pi's metadata policy is not a
requirement for other agents.

## Pi implementation and limits

Sources validate an admitted native identity, exact recorded session/workspace,
regular-file kind and bounded first-line header. On Unix `O_NONBLOCK` prevents a
FIFO replacement from waiting for a writer before regular-file rejection. No SDK
lookup/model discovery, runtime start, migration or source write occurs.

Reads use reverse blocks of up to 4 KiB. In bounded mode the scan cap includes
read-ahead and is shared by anchor lookup and page assembly. A page may end at
the preceding record boundary without consuming the unread record. A scan
budget exhausted before returning any entry is `ScanLimit`, not EOF. Blank
separators spend scan bytes, not returned bytes. Unknown/hidden records and
parent IDs are preserved; duplicate IDs are checked within one page, not across
all pages. Native EOF/revision/offsets remain private to the adapter.

The reader compares descriptor/path metadata before and after operations. Any
observed append, truncate, replacement or ordinary same-size modification resets
it. This is detection, not an atomic filesystem snapshot or protection against an
adversarial metadata-preserving writer. Non-Unix identity detection is weaker.
Active growing files will need a stable-tail/index strategy before broad live
paging integration; do not repeatedly reset a user's viewport as a product design.

## Indexed saved windows (Pi adapter)

[`SavedHistoryIndex`](../../../agents/pi/src/history/pages/indexed.rs) is an
opt-in reader for an already-identified v3+ file. It scans the pinned file once,
retaining record IDs and byte ranges, confirmed active-branch message order, and
opening metadata (first user title, last name update, and active-branch recorded
selection). It drops old JSON and normalized bodies. Tail and inclusive or
exclusive anchor reads decode only the selected ranges, in append order. A
cursor and all metadata are invalidated by a detected source change, including
a replacement of the admitted locator. Incomplete ancestry is not empty history.

Index construction has separate limits (up to 512 MiB input including header
read-ahead, 256 Ki records, 16 MiB per line, and bounded opening metadata). A
refusal publishes no partial index and does not change what the compatibility
full reader can open. The service requests lower build limits and owns reuse
and retirement for strict saved-Pi bookmark queries; see the
[service policy](service-history-pages.md#strict-saved-pi-bookmarks). Building
an index still scans the file; the cheap catalog page open never builds one.
Ordinary cold opens do not use the index yet. The adapter now exposes two
separate operations on the pinned index:

- `saved_window` supplies a byte/count-bounded suffix, exact omitted-record and
  omitted-timeline counts, full canonical message IDs, recorded settings,
  name/title, prefix context occupancy and the bounded subagent observation
  index. It accepts ordinary `toolCall`, non-detached `toolResult`,
  `compaction`, `branch_summary` and non-detached `custom_message` records in
  the omitted prefix, and returns `None` only if the omitted prefix contains
  detached background-task/subagent records, unknown records, malformed
  `context_edit`, broken ancestry, or oversized opening facts. A compaction
  inside the retained suffix is decoded unchanged. The original full-open path
  remains available for those compatibility cases.
- `read_exact_history` materializes all records, or exactly the records after
  a native ID, in append order. It is not constrained by the page limit. Both
  reads check the same source stamp before and after I/O and never advance or
  update the saved source.

The suffix is not a `HistoryApplyMode::Full` input. Before enabling it in the
service, account for resident index admission and release, use the pinned
branch evidence for unread/mark-read/bookmarks, deliver explicit full results
without leaving a second resident batch, and rehydrate the original reducer
before admitting commands that can start a runtime. A second transport window
already preserves the omitted counts and timeline offset of an upstream window.

In an isolated debug adapter probe with 2,048 records and the same 32-record
tail, enlarging only the old bodies from 15.57 to 61.69 MiB of JSONL increased
full-open live allocations from 52.36 to 190.72 MiB. The index plus tail retained
0.34 MiB in both cases (median of five fresh-process runs per mode and size).
This measures requested live Rust allocations, not daemon footprint, cold disk
latency, or current product behavior.

## Evidence and commands

Unit tests cover limits, opaque cursors, object safety, unsupported default with
panic-on-hydration, exact scope routing, stale membership, and Pi count/byte/scan
limits, replay/reset, malformed/oversized input, CRLF/Unicode/branches, untouched
large prefixes and FIFO refusal. The native integration target consumes only a
newly generated fixture; it never discovers or opens user history.

```sh
cargo ck -p octarium-agent-protocol -p octarium-agents -p octarium-pi
cargo ckt -p octarium-agent-protocol -p octarium-agents -p octarium-pi
cargo nextest run -p octarium-agent-protocol -p octarium-agents -p octarium-pi --locked --offline
cargo clippy -p octarium-agent-protocol -p octarium-agents -p octarium-pi --all-targets --all-features --locked --offline -- -D warnings
```

Native fixture generator: `crates/pi/tests/support/history-page-fixture.mjs`
uses the installed stock SessionManager in an explicit new empty directory,
1002 messages including a branch, no provider/network. Set
`OCTARIUM_PI_HISTORY_FIXTURE` to that generated manifest and run:

```sh
cargo test -p octarium-pi --test history_pages installed_native_file_pages_match_session_manager_without_modification -- --ignored --nocapture
```

Verification on 2026-11-16:

- Three affected packages: check/test-check and scoped all-target/all-feature
  Clippy pass. Nextest: **314 passed, 1 opt-in native test skipped**. That native
  test was separately executed and passed against a newly generated stock
  SessionManager 1.5.2 fixture: 1002 records, 420,924 bytes, 65 pages.
- Protocol/Pi doctest commands pass (no doctests present). Independent source
  review found no blocking contract/adapter issues; the weaker unscoped catalog
  forwarding path was subsequently closed with explicit refusal and tests.
- Workspace format gate is blocked by concurrent UI formatting. Workspace check
  and Clippy are blocked by missing `octarium_ui_theme::occlusion::region` in
  `apps/octarium-client/src/nsh/ui/shell/inspector.rs:34` and
  `apps/octarium-client/src/nsh/ui/shell/sidebar.rs:64`. Full workspace tests were
  not run after this compile blocker; do not read scoped success as full green.
- Logs: `/private/tmp/octarium-generic-pages-tests.log`,
  `/private/tmp/octarium-generic-pages-native-8PL0QT/{native,rust}.log`, and
  `/private/tmp/octarium-generic-pages-workspace-{check,clippy}.log`.

This checks all entries/parents exactly against native `getEntries()` over 65
bounded pages and unchanged source bytes, now via `&dyn AgentCatalog`'s generic
page source. It does not validate daemon/client page adoption or a 500 MB native
resident-memory target. See [window proposal](session-history-window.md) for the
remaining recovery, loading, retention and acceptance work.
