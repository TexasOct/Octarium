# Scroll memory: analysis and optimization design

**Status: optimization proposal; P0 measurement tooling implemented, full baseline
still incomplete. P1 now includes unchanged-child rows, narrow host models and
immutable row/text-request sharing; demand/windowing, the generic second consumer
and native A/B savings remain unaccepted.** See
[P0 progress](progress.md) for controlled canary results, [records](records.md)
for original observational measurements and limitations,
and the [file inventory](files.md) for proposed ownership and change scope.

## 1. Conclusion

The strongest source-backed issue is not an accumulated list of scroll offsets.
It is that large Rust/reactive reading trees remain retained despite framework
native-content culling, while streaming/model updates can rebuild and copy much
more than the changed message. Ordinary navigation retains
additional derived reading state. Images introduce separately bounded pixel
reservations and additional encoded/native allocations.

The live UI's physical footprint was approximately 1.2–1.3G, with a 1.5G lifetime
peak. Its malloc summary reported about 1.3G allocated across 4.97 million blocks.
These are reasons to prioritize object/allocation attribution; they are not proof
that all those allocations originate in the transcript reader.

Optimize in this order:

1. Establish a controlled, content-safe baseline and ownership counters.
2. Preserve the existing incremental/shared pipeline through the UI boundary.
3. Separate retained input/operation custody from disposable reading resources.
4. Add variable-height reader virtualization and byte-bounded derived caches.
5. Reduce image duplication and evaluate daemon allocator pressure independently.

Do not start by truncating user-visible text, reducing source fidelity, replacing
the allocator, or periodically clearing all caches.

### Final delivery: reusable algorithm, both hosts

The optimization must support both current NSH hosts: AppKit and GPUI, not the
retired GPUI application. Pure height/index/window/anchor computations must not
depend on message/session types or a platform API. Business policies, source
fences, pins and follow stay with consumers; host measurement/scroll handling
stays in thin adapters. Final delivery includes an independent shared module
and a second non-message list consumer, not only a private conversation patch.
See [generalization and dual-host gates](generalization.md). The present shared
S1 probe is measurement infrastructure, not that completed optimization.

## 2. Current memory model

A useful attribution model is:

```text
process memory = live source snapshots and operation state
               + presentation/prepared payloads
               + groups and native-row DTOs
               + mounted text/view/layout/selection state
               + image source, encoded raster and platform resources
               + in-flight projection/decode/encoding allocations
               + allocator retained pages, fragmentation and runtime overhead
```

Shared Arc/Rc contents must be counted once per underlying allocation, not once
per reference. Pixel reservation bytes are an admission metric, not an allocation
that can simply be added to native image memory.

### Reading and disclosure

- The conversation uses ordinary keyed `each` over all rows. Stable keys reuse
  Rust/reactive row owners rather than recreating them per token; offscreen row
  owners remain retained. This is not application-level row-owner virtualization.
- The initial locked NSH 0.5.0 macOS inspection found native content culling
  enabled. This is historical attribution; revalidate the current 0.5.1 and GPUI
  hosts separately before transferring the measurements. Eligible offscreen
  subtrees can defer text measurement and reclaim native views while retaining
  Rust owners, layouts and measurements. Its 1-viewport overscan, 3-viewport reclaim
  distance and 200-node subtree eligibility limit are not a strict native-view
  memory bound. Native-view counts must be measured separately from row scopes.
- Each message recursively composes sections and children. Disclosure hides the
  Rust/reactive subtree instead of disposing it, intentionally preserving
  independent child state; native realization is separately culled. Collapsing a
  long tool output is therefore not an owner-disposal action.
- The scroll callback records current offset/follow intent. Source inspection
  found no obvious offset-history collection growing with every wheel event.
  There is no evidence that each wheel event reparses every message.
- Same-workspace parked sessions can retain their full Rust/reactive reading trees. Workspace
  replacement usually withdraws the noncomposing transcript branch, but keeps
  hosts/composers and other workspaces' worker-side projectors.

### Streaming and publication

- The presentation owner already has canonical-revision checks and incremental
  changed-row tracking. The parent `Transcripts::project` path nevertheless calls
  full group rebuild and full native-row projection on observed/dirty changes.
- The original `row.transcript.as_ref().clone()` copied the Vec and recursively
  cloned DTO containers/metadata. The 2026-11-15 P1 increment makes each
  `TranscriptRow` an immutable Arc-backed record: that boundary now copies only
  the top-level Vec of handles; nested section/child containers stay shared.
  Full authoritative projection still runs on observed/dirty changes; full-value
  reconciliation retains equal old records rather than introducing a delta
  matcher. Newly projected temporary records and a RowId index are still O(N).
- Ordinary keyed reconciliation still traverses all inputs. Reducing deep copies
  alone will not make this whole pipeline proportional only to changed rows.
- The original retained-host publication cloned the whole model before filtering,
  giving roughly H×S session clone/filter work. The earlier narrow `HostModel`
  increment selects the matching session before clone; preserve that boundary.
  Traversal/model publication elsewhere is not made O(delta) by row sharing.
- TextDocument clones share preparation, but new immutable requests have new
  OnceCells. The P1 increment retains a section's request within its source-keyed
  owner while display source and full definition context stay equal, converts
  Arc-backed source directly into NSH SharedString, and defers raw Copy materialization
  until revalidated activation. Rich native Document cloning/retained selection
  remain separate costs; this is not a global text cache or native-memory bound.

### Retained state and budgets

- The 128-host bound is a per-window admission bound for session/incarnation
  owners, not an LRU, message bound, projector bound or byte budget.
- Projectors cover all observed sessions, including those without an open reading
  pane; ordinary workspace navigation preserves other workspaces' entries.
- No overall byte bound was found for transcript text/rows/projectors on the
  inspected paths. A count bound alone cannot constrain one very large output.
- Host retirement is deliberately strict. Hidden, absent from a current
  observation, or no longer selected does not mean safe to discard operation
  custody. Unknown receipts, unacknowledged edits and composition must survive.

### Images

Current input policy admits at most 32 MiB encoded source, 16×1024² pixels and
32768 pixels per edge. Thumbnails are at most 512 pixels per edge. Two decoder
permits are shared between thumbnail/full preparation. Two process-level pools
reserve up to 128 MiB of RGBA-equivalent bytes each.

These reservations do not bound the whole image pipeline:

- Thumbnail preparation can decode/orient the full source before downscaling.
- Native output is PNG plus a base64 data URI. PNG is separately capped at
  80 MiB; base64 adds about one third. At that encoded limit a URI is about
  106.67 MiB plus its prefix, excluding String capacity and native copies.
- For an output with width w, height h and PNG length P, encoding can temporarily
  involve roughly `4*w*h + P + 4*ceil(P/3)` payload bytes, before codec scratch,
  source bytes, allocation capacity and native decoding. Two jobs may overlap.
- NativeRaster retains the pixel reservation after RGBA is dropped. This protects
  admission until the last raster/listener lease ends, but does not make URI
  bytes fit inside the RGBA reservation.
- Repeated occurrences share original source bytes but not their decoded/native
  raster. A new full-image modal loads again; ordinary scrolling of an already
  mounted occurrence is not proven to regenerate its URI.

### Other scroll surfaces

- Files tree rows use eager Rust `each` over the currently expanded projection,
  with framework native culling rather than application-level row-owner
  virtualization; this does not mean the entire disk tree is loaded.
- The current native file editor already windows its line views. Its full text,
  syntax/undo state and content-dependent width caches need separate attribution;
  implementing a second line virtualizer is not the first step.
- Terminal rendering captures the visible grid. Default primary-screen history is
  10,000 lines per terminal, not a byte bound; retained terminal count has no
  product cap. Hidden terminals still retain/parse their execution observations.
  Stopping that parsing or retiring a PTY is not a harmless UI-memory eviction.

## 3. Ranked hypotheses and discriminating experiments

These are proposals for controlled experiments, not established allocation causes.

| Rank | Hypothesis | Prediction / falsification |
| --- | --- | --- |
| 1 | Retained reading owners, layouts and derived payloads dominate long-history steady state | With fixed synthetic history, owner/retained-byte counts and footprint grow with retained rows; disposing only the reading subtree drops those resources while composer custody remains. Count realized native views separately because framework culling is already enabled. If counts/bytes do not fall, investigate other owners. |
| 2 | Full projection, DTO/model copies and text preparation amplify streaming peaks | With constant history and one changing tail row, allocations/update scale with history or retained-host count. An isolated shared/incremental change should reduce that slope. |
| 3 | Parked derived reading/projector state accumulates across navigation | With a fixed set of sessions, first visits grow caches but revisits should plateau; cold-cache eviction should reduce derived bytes without changing authoritative state. Continued live-object growth on identical revisits needs allocation tracing. |
| 4 | Duplicate raster/URI work explains image-heavy peaks | Repeated occurrences of the same admitted image retain multiple raster/URI allocations; owner-scoped sharing should reduce this component while source bytes remain unchanged. |
| 5 | Allocator retention explains part of post-activity RSS | After drain/close, live allocations return but RSS remains high and empty/fragmented malloc pages remain. If live allocations themselves continue growing, allocator tuning is not the remedy. |

A fixed-content scroll loop must also test the possibility of an actual native
leak: stop streaming/output, fix window/font/layout, repeat the same path, wait
for quiescence, then compare retained owners/bytes and allocation stacks. The
initial investigation did not execute such a red-capable loop. Later diagnostic
canaries and incomplete attempts are recorded in [P0 progress](progress.md); they
do not yet satisfy the full baseline.

## 4. Implementation sequence

### P0 — measurement and a trustworthy feedback loop

Owners: client runtime/window, ui-message, ui-text, ui-terminal; daemon measured
as a separate process.

Build a synthetic NSH reader fixture using the production projector and mounted
reader, with no real provider, user session store, existing drafts or production
daemon. Freeze source/build identity, font, theme, viewport and fixture checksum.
Use actual native input for scroll experiments; an empty attach-only shell or a
Rust-only allocation probe is insufficient.

Record:

- Physical footprint/current/peak and RSS, separately for UI and daemon.
- Live allocation bytes/count and allocation rate per publication/cycle; native
  allocations need native tooling, not only Rust's global allocator.
- Total/mounted/visible rows, sections, native text owners and parked readers.
- Projector count, projected/prepared live bytes, hits/misses and revision counts.
- Full versus incremental group rebuilds; projected rows; DTO/source clone bytes.
- Host count, active/pinned/parked state and clone work per publication.
- Image source/PNG/URI lengths, reservations, jobs, listeners and release counts.
- Terminal count, history lines and cell/storage estimates.

Do not log message contents, paths from messages, command arguments, image data,
clipboard contents or drafts. Metrics are counts/bytes/scope-local opaque IDs.
Use bounded rings or streaming aggregation so the diagnostic does not itself
retain an unbounded history.

### P1 — remove avoidable copying and preserve incremental work

1. Keep transcript data shared at the UI boundary. Use shared immutable row
   storage/lightweight handles rather than recursively cloning all DTOs merely
   to feed `each`; do not mutate old snapshots observed by callbacks.
2. Select the host's session before cloning a whole Model. Separate shared shell
   data from host-local session state, or introduce a narrow host projection.
   Preserve error propagation, source identity and watermark delivery.
3. Connect topology-stable changed rows to `ActivityGroups::refresh`, then update
   only affected DTOs/group headers. Rebuild on topology, namespace, definition
   dependencies or locale changes when required. Verify every input affecting a
   row; do not infer dirty state from text equality.
4. Reuse immutable prepared text and Modern documents for unchanged
   section/kind/context requests. The key must account for complete Markdown
   definition context, request lineage and style-sensitive output. Do not move
   worker-local Rc preparation across threads.
5. Delay expensive Copy aggregation/string materialization until needed, while
   retaining immutable source capture and exact activation-time revalidation.
6. Replace repeated recursive row lookup during disclosure cleanup with a
   per-revision ID index if allocation/CPU counters justify it.

Expected direction: fewer transient objects and lower streaming peak/CPU. These
changes alone do not bound total history or retained Rust owners, layouts and
derived reading payloads. Measure
individual changes before combining them.

### P2 — separate reading retention from input/operation custody

Retain the permanent composer/native-input owner and operation controller. Move
large disposable reading resources behind a separate lifecycle:

```text
retained host custody
  -> selected/visible reading demand
     -> projected/prepared payloads
        -> mounted viewport reading tree
```

- Park only the reading subtree after it becomes invisible and unpinned; debounce
  short switches to avoid repeated parse/mount churn.
- Preserve lightweight source identity, disclosure state, follow/pause intent and
  logical reading anchor outside the disposable tree. Restore by stable RowId /
  source plus local offset, not absolute pixel position alone.
- Native text selection, active modal/focus and pending interactions require an
  explicit pin/settlement policy before unmounting. Do not silently discard a
  selection or change copy semantics to claim lower memory.
- A background session can continue updating execution state without eagerly
  rebuilding a native reading tree.

Optimize worker projection demand separately: continue observing authority,
status, permissions, recovery and exact receipts, but lazily create expensive
reading data for actual consumers. Demand must aggregate all panes and child
readers, not just one global selected tab.

Introduce byte-accounted cold derived caches. A **64 MiB inactive-derived-data
budget** is an initial experiment parameter, not a proven product default or a
process limit. Count shared payloads once. Active/pinned readers are not blindly
evicted; large active content is handled by viewport/block-level preparation.
If data is required for presentation identity/streaming handoff rather than
reconstructible formatting, keep a small identity skeleton or prove reconstruction
before eviction. Do not drop an entire projector simply because it looks cached.
Namespace/source replacement must still reject stale callbacks after rebuild.

### P3 — variable-height message and block virtualization

Implement this stage through the [generic geometry interface](generalization.md),
first validated in the reader and then by a second non-message consumer. Neither
`TranscriptRow` nor `SessionKey` belongs in the shared geometric core.

Mount the visible window plus an initial **1–2 viewport overscan per side**,
calibrated by native measurements rather than a fixed arbitrary row count.

- Keep a stable index by RowId/SectionKey and measured/estimated heights, with
  leading/trailing extents and logical anchor correction.
- Invalidate heights on width/font changes, disclosure, image load and changed
  rich content. Follow-to-end only when the captured source still owns follow;
  paused reading must not jump on incoming content.
- Support long single messages/tool outputs at section/block granularity. Merely
  virtualizing top-level messages cannot bound one enormous rich document.
- Keep whole-message Markdown definitions/source mapping available to mounted
  fragments; do not parse isolated slices as unrelated documents.
- Preserve native keyboard selection, focused items, accessibility traversal,
  Copy actions and modal return targets. Native selection cannot be assumed to
  work across evicted owners; define and test the policy before rollout.
- Offscreen native trees should be bounded by viewport/overscan/pins, while
  source history may still scale with document size. Do not claim O(1) total
  application memory or silently truncate history.

If needed, apply the measured approach to large expanded file trees later. Do
not rewrite the already-windowed file editor or terminal grid without evidence.

### P4 — image peak and cache control

- Share admitted raster preparation across identical immutable source and
  resolution/orientation policy, independently of occurrence-specific actions.
  Use byte-bounded, owner-scoped single-flight caching; keying by request label
  alone or retaining global unbounded image hashes is not acceptable.
- Add actual encoded/native transport accounting alongside existing pixel
  reservations. Admission should happen before creating a large PNG/URI, with a
  bounded in-flight byte/concurrency policy and readable over-budget fallback.
- Avoid decoding images for unopened, invisible reading branches. Release full
  modal resources when the last safe listener/owner ends.
- Evaluate decode-time downsampling where the format/decoder supports it; do
  not assume all formats can avoid full-resolution scratch.
- Consider a binary/native image transport only after verifying the installed
  NSH/platform integration. No unsupported API or larger global frame ceiling
  is proposed here.

Keep input limits, format sniffing, orientation, no-upscale thumbnails, decoder
permits, immutable bytes and listener-lease accounting intact.

### P5 — daemon/terminal and allocator follow-up

The daemon's allocator retention needs an independent stopped-output workload:
measure serialization, full-snapshot projection, wire buffers and queue depth
before considering allocator replacement or explicit page reclamation. The client
latest-model mailbox is already latest-state, so do not assume it queues every
streamed history. Source-level sharing and bounded work come first.

For terminals, expose per-terminal retained history and total count/bytes. A
future configurable history budget may be useful, but changes user-visible
scrollback and requires a separate product decision. Hiding a terminal must not
kill its process, lose parser state or treat absent observation as retirement.

## 5. Behavioral invariants

All stages must preserve:

- Full original source, safe literal/Markdown rendering and exact Copy identity.
- Correct canonical/live handoff, grouping, language/context and locale changes.
- Full SessionKey/service/incarnation/namespace fences and stale callback refusal.
- Independent group/child disclosures and logical reading restoration.
- User pause, jump-to-latest and source-scoped follow behavior.
- Native IME, focus, selection, undo and original composer parent continuity.
- Exact draft/ACK/watermark and Unknown-operation custody; no replay, fabricated
  success, observation-as-close or eviction-as-execution-cancellation.
- Existing image admission and last-listener resource lifetime.

## 6. Non-goals and decisions still needed

This proposal does not migrate frameworks, change visual design, truncate source,
change daemon execution ownership or promise a fixed memory-saving percentage.
The following remain implementation gates rather than assumed answers:

1. Complete the native baseline: the real mounted S1 canary now exists, but
   30-cycle/three-run acceptance, 5,000-message startup, applied-command evidence
   and native owner attribution remain open; see [P0 progress](progress.md).
2. Allocation-stack attribution of the live UI's large malloc population.
3. Exact cross-virtualization native selection/accessibility behavior.
4. Which presentation identity data is safely reconstructible after eviction.
5. Product cache budgets and terminal-history policy after the controlled baseline.

[Acceptance gates](implement.md) define how to turn these proposals into evidence.
