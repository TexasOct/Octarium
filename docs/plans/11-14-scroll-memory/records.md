# Analysis evidence — 2026-11-14

**Status: historical read-only analysis record. These process samples are not
an A/B result or controlled scroll reproduction.** Subsequent P0 source changes
and controlled canary attempts are recorded separately in [progress](progress.md).
Statements below about no source changes or driven scrolling describe the initial
analysis, not the later implementation.

## Scope and reproducibility limits

- Repository HEAD at inspection: `d9a9b17f`. The working tree already contained
  1,039 changed/untracked paths; HEAD does not identify the inspected source.
- Live UI: PID `55455`, executable reported as `target/release/octarium-ui`,
  launched `2026-11-14 13:21:31 +0800`.
- Live daemon: PID `63429`, executable reported as
  `./target/release/octarium-daemon`, launched `2026-11-14 00:22:03 +0800`.
- No `octarium-supervisor` process was found by exact executable name.
- On-disk UI executable timestamp: `2026-11-14 13:22:33 +0800`, size 47,027,936
  bytes. Daemon timestamp: `2026-11-14 00:21:26 +0800`, size 18,669,136 bytes.
  In particular, the UI file timestamp is after process launch. The on-disk
  executable and inspected source are not proof of the running binary's identity.
- No scrolling, navigation, close, provider request, restart or other application
  interaction was driven by this analysis. Workload was uncontrolled and may
  include user interaction or background output. No user transcript, draft,
  credential or heap payload was read. OS process samples contain executable
  metadata and stacks, not a content dump.
- No production source, package manifests or tests were changed. No Cargo build,
  unit suite or legacy allocation probe was run. This plan is documentation only.

## Commands actually run

Read-only process discovery used `pgrep -x` for `octarium-ui`, `octarium-daemon`
and `octarium-supervisor`; `ps` output excluded command arguments.

```sh
# Five observations, two seconds apart; RSS is KiB.
for i in 1 2 3 4 5; do
  date '+%Y-%m-%dT%H:%M:%S%z'
  for p in 55455 63429; do
    ps -p "$p" -o pid=,rss=,%cpu=,time=,etime=
  done
  if [ "$i" -lt 5 ]; then sleep 2; fi
done

/usr/bin/vmmap -summary 55455
/usr/bin/vmmap -summary 63429

# Two-second CPU/footprint samples, not malloc stack logging.
/usr/bin/sample 55455 2 10 -file /tmp/octarium-memory-sample.vsgdiv/sample.txt
/usr/bin/sample 63429 2 10 -file /tmp/octarium-memory-sample.Vmxjk0/sample.txt
```

The memory summaries below retain the tool's rounded `M`/`G` units. They must not
be added to RSS or treated as simultaneous measurements of one unchanged state.

## Results

Five `ps` observations at `2026-11-14T14:06:03+0800` through
`2026-11-14T14:06:11+0800`:

| Process | RSS range | CPU percentage range |
| --- | ---: | ---: |
| UI | 1,938,352–1,993,904 KiB (about 1.85–1.90 GiB) | 116.4–329.1% |
| daemon | 1,658,848–1,898,960 KiB (about 1.58–1.81 GiB) | 12.0–35.9% |

CPU above 100% indicates multi-core activity, not a measured scrolling frame
rate. These observations do not establish monotonic memory growth.

`vmmap -summary`:

| Metric | UI | daemon |
| --- | ---: | ---: |
| Physical footprint | 1.2G | 582.7M |
| Physical footprint peak since process start | 1.5G | 879.6M |
| Malloc allocated bytes | 1.3G | 305.7M |
| Malloc allocation count | 4,970,326 | 333,898 |
| Malloc dirty+swap fragmentation | 84.5M / 6% | 242.6M / 45% |
| Malloc Large (empty), resident | 56.9M | 455.1M |
| Malloc Small (empty), resident | 84.9M | 214.0M |
| CG Raster Data, resident | 25.1M | not reported |
| CoreAnimation, resident | 79.1M | not reported |

Subsequent `sample` summaries reported UI physical footprint `1.3G` (peak `1.5G`)
and daemon `327.3M` (peak `879.6M`). Many release executable frames were `???`;
the stack samples cannot reliably attribute allocations to a Rust function.
CPU stack samples are not allocation traces.

Interpretation:

1. The UI has a substantial malloc population; graphics categories alone do not
   explain its footprint. Which fraction is DTOs, parsed text, native views or
   another owner requires allocation-stack/live-object attribution.
2. The daemon shows substantial allocator retention/fragmentation and changing
   live workload. Its RSS must not be equated with 1.8 GiB of live transcript
   objects, nor explained by UI view retention.
3. Physical footprint, RSS, malloc allocated bytes, reserved virtual memory and
   category resident pages answer different questions. The large virtual address
   space in `vmmap` is not physical memory consumption.
4. Process-lifetime peak is not the peak of a controlled scroll cycle. The samples
   prove neither a scrolling leak nor its absence.

## Source evidence

Line references describe the working tree at analysis time and may move.

| Finding | Current source |
| --- | --- |
| Reading rows are copied out of the shared transcript into an owned Vec | `apps/octarium-client/src/nsh/ui/conversation.rs:55-61` |
| Scroll handler updates offset/follow state; layout follows to end when permitted | `apps/octarium-client/src/nsh/ui/conversation.rs:370-426` |
| All transcript rows enter ordinary keyed `each`, without viewport filtering | `apps/octarium-client/src/nsh/ui/conversation.rs:455-463` |
| Sections and recursive children retain Rust/reactive owners; disclosure hides rather than disposes; native realization is separately culled | `crates/ui-message/src/view.rs:73-82`, `crates/ui-message/src/view.rs:112-159` |
| Observed/dirty presentation triggers full group rebuild and row projection | `crates/ui-message/src/transcripts.rs:111-126` |
| Incremental group refresh already exists, but is not used by that parent path | `crates/ui-message/src/groups.rs:260-289` |
| All observed sessions are projected, not just selected/open reading panes | `apps/octarium-client/src/nsh/runtime/projection.rs:88-105` |
| Other workspaces' projectors survive ordinary navigation | `crates/ui-message/src/transcripts.rs:81-90` |
| Host publication clones the model before filtering sessions | `apps/octarium-client/src/nsh/window/session/hosts.rs:264-284` |
| Host retirement requires authoritative retirement, publication withdrawal, native noneditability and no pending custody | `apps/octarium-client/src/nsh/window/session/hosts.rs:474-495` |
| Sections create new immutable text/context requests from copied source strings | `crates/ui-message/src/view.rs:297-312` |
| Rich reading clones the prepared Document before Modern projection | `crates/ui-message/src/view.rs:434-441` |
| TextDocument clones share Rc; preparation belongs to each immutable request | `crates/ui-text/src/document.rs:9-24`, `crates/ui-text/src/document.rs:92-104` |
| Native PNG/base64 transport retains a resident-pixel reservation but has separate encoded allocations | `crates/ui-text/src/image/native.rs:14-63` |
| Folder rows use scroll + ordinary each over the expanded projection | `crates/ui-files/src/view/files.rs:114-127` |
| Current file editor uses native editor rather than mounting one view per file line | `crates/ui-files/src/view/editor.rs:653-677` |
| Terminal frames capture visible-grid cells, not the whole scrollback | `crates/ui-terminal/src/frame.rs:33-50` |

The locked registry source inspected by the read-only investigation was under
`/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`:

- `nsh-core-0.5.0/src/element/flow.rs:414-462`: keyed reconciliation eagerly
  traverses inputs and retains matching Rust/reactive owners; it is not
  application-level row-owner virtualization.
- Follow-up source verification: `nsh-platform-macos-0.5.0/src/app.rs:412-416`
  explicitly enables native `content_culling`.
  `nsh-core-0.5.0/src/core/cull.rs:12-23,378-397,460-493` uses 1-viewport overscan,
  3-viewport reclaim distance and a 200-node eligibility limit, supports deferred
  estimated text measurement and eligible native-view reclamation, but retains
  Rust owners/layouts/measurements. These rules do not establish a strict native
  allocation bound; row-scope counts are not native-view counts.
- `nsh-core-0.5.0/src/scroll.rs:107-157` and
  `nsh-core-0.5.0/src/core/watch.rs:258-301`: current scroll state/last-event
  replacement, not an obvious unbounded history of visited offsets.
- `nsh-base-0.5.0/src/editor/view.rs:696-739`: windowed editor rows.
- `nsh-base-0.5.0/src/editor/display.rs:815-864`: content-dependent character /
  grapheme width maps; no local capacity eviction observed. Fixed-content scroll
  repetition is different from continually introducing new content.
- `alacritty_terminal-0.25.1/src/term/mod.rs:359,414`: default main-screen history
  of 10,000 lines, used by `crates/ui-terminal/src/controller/runtime.rs:217`.

No obvious scroll-offset history cache is not a proof of no native/framework
leak. A fixed-content repeated-scroll experiment remains required.

## Existing evidence that must not be reused as current acceptance

`.archive/memory-optimization/probe/README.md` describes a separate Rust allocator
probe: 2,000 synthetic messages, 256 unchanged-history publications, immediate /
backlog delivery and one/four listeners. It does not exercise the current NSH
reader, native layout, images, physical footprint or scroll cycles. Its custom
allocator excludes allocations bypassing Rust's global allocator.

Historical GPUI performance fixtures and terminal examples are not currently
registered NSH acceptance targets. No historical PASS or savings number is claimed
for this analysis.
