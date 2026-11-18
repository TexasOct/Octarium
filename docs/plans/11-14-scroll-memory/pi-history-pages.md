# Agent-neutral bounded history paging

Status: neutral port and Pi saved-file adapter implemented. Service/wire page
requests, recent-only retention, client loading/anchor states and cache eviction
are NOT implemented by this change. ACP/Codex do not claim paging support yet.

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
| `max_bytes()` | 512 KiB | 2 MiB returned source representation, not heap or wire bytes |
| `max_scan_bytes()` | 2 MiB | 4 MiB input work, including skipped records, read-ahead and repeated reads |
| Continuation payload | adapter-defined | 4 KiB, reader-scoped, redacted Debug, no serde |

Validated constructors/private fields prevent zero or unbounded caller budgets.
Adapters may refuse smaller unsupported budgets. Enforce budgets before decoding
or fetching huge source records. Returned `source_bytes` and `scanned_bytes` are
accounting values, NOT unique heap residency. Derived projections/raw values and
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
| Pi | Implemented: regular v3+ saved JSONL file, reverse block reads, native decoding, header/source validation. Generic continuation privately contains Pi's native boundary. |
| Codex | Unsupported default. Future implementation may own native remote cursors/versioned snapshots; must bound response fetch/parse, not exhaust all turns then slice. |
| ACP | Unsupported default. `session/load` activation is not read-only paging. Requires a non-activating bounded source/index or explicit refusal. |

New adapters implement this port without importing Pi, interpreting Pi offsets,
changing the catalog trait or exposing their native cursor schema to consumers.
A stable index/immutable remote snapshot is valid; Pi's metadata policy is not a
requirement for other agents.

## Pi implementation and limits

Sources validate an admitted native identity, exact recorded session/workspace,
regular-file kind and bounded first-line header. On Unix `O_NONBLOCK` prevents a
FIFO replacement from waiting for a writer before regular-file rejection. No SDK
lookup/model discovery, runtime start, migration or source write occurs.

Reads use 4 KiB reverse blocks. All physical input is budgeted before JSON
parsing. Unknown/hidden records and parent IDs are preserved. Cursors are exclusive
and allow replay, with bounded source reads independent of total file length.
Current validation detects duplicate IDs within one page, not across all pages.

The reader compares descriptor/path metadata before and after operations. Any
observed append, truncate, replacement or ordinary same-size modification resets
it. This is detection, not an atomic filesystem snapshot or protection against an
adversarial metadata-preserving writer. Non-Unix identity detection is weaker.
Active growing files will need a stable-tail/index strategy before broad live
paging integration; do not repeatedly reset a user's viewport as a product design.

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
