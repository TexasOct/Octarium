# Shared snapshots, payload versions and bounded chat rasters

Status: implemented in the main working tree after explicit user approval of
items 1/2/3. Scoped behavior tests and synthetic allocation checks passed;
native process memory/latency acceptance remains open. No user process was
restarted, no release executable was replaced and no commit was created.

This follows the [memory plan](plan.md) and [historical W1 baseline](baseline-w1.md).
The baseline is an earlier isolated-worktree measurement, not the current source.
The main checkout contains unrelated concurrent changes; results below describe
only the named checks at this checkpoint, not an immutable whole-repository release.

## Implemented ownership changes

1. `BackendSnapshot.sessions` and `BackendEvent::SessionChanged` carry
   `Arc<SessionSnapshot>`. Backend creates one immutable version after projecting
   the queue; hub, all event listeners, bootstrap and retained clients share it.
   The EventHub cursor/overflow/resync algorithm and event ordering are unchanged.
   Client read/unread/runtime summary presentation is separate from the shared
   snapshot, so local UI changes never trigger a whole-snapshot COW clone.
2. Domain `NormalizedMessage`, `EntryMeta` and `ActivityItem` own shared payload
   versions, with copy-on-write on mutation. Snapshot construction still copies
   collection/index structures, but shares unchanged message bodies, original
   entry JSON and activity output. Earlier snapshots remain immutable. Projection
   reuses matching cached source owners, and fingerprinting streams Debug into a
   hasher instead of allocating a complete temporary Debug string. History message
   projection no longer clones entry raw only to discard it.
3. Chat image tiles, gallery images, viewers and attachment previews use
   `image_memory` mounted leases rather than GPUI's permanent image asset cache.
   Thumbnails only downsample, to at most 512 pixels per edge. The viewer requests
   full resolution on demand. Limits: 32 MiB encoded input, 16 megapixels, static
   first frame, separate 128 MiB thumbnail/viewer CPU-pixel reservation pools and
   two shared concurrent display decoders. Corrupt/over-budget images use readable
   fallbacks. Unmount cancels pending waits; successful decoded leases release
   pixels and defer GPU atlas removal. Original encoded payloads remain intact.

Main owners:

- `crates/api/src/{events,snapshots}.rs`
- `crates/backend/src/backend/session.rs`
- `crates/ui-sessions/src/resource/{client,observation}.rs`
- `crates/domain/src/session/{message,history,activity,projection}.rs`
- `crates/ui-message/src/{projection,image_memory,image_tile,image_viewer,content}.rs`
- `crates/ui-sessions/src/panel/attachments.rs`

## Behavior evidence

Commands use `--locked --offline`; tests use `-- --test-threads=1`.

| Check | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | Passed at the implementation checkpoint; final rerun blocked by an unrelated missing `crates/ui-syntax/resources/syntax/grammars/GraphQL.sublime-syntax` included at `crates/ui-syntax/src/tests.rs:411` |
| Final `cargo check --workspace --lib` | Passed despite the unrelated all-target test resource blocker |
| Domain `--lib` | 42 passed |
| API `--all-targets` | 11 unit + 20 service semantics + 1 settings test passed |
| Backend `--lib backend::tests` | 330 passed |
| Pi `--test domain_projection` | 28 passed |
| Message `--lib` | 49 passed |
| Sessions `--lib` | 529 passed, 28 existing ignored |
| Subagents `--lib` | 82 passed |
| Framework `--test ui_architecture` | 19 passed |
| Strict Clippy, Domain/API/Message/Sessions/Subagents `--lib` | Passed |
| Strict Clippy including all targets for the same packages | Blocked by unrelated `crates/ui-sessions/src/panel/tests/transcript/payloads/style.rs:327`, `needless_range_loop`; not suppressed or modified |
| Focused rustfmt on ownership modules/new modules | Passed |
| `git diff --check` | Passed |

New controls prove actual publication shares pointer identity across observers and
bootstrap, client activity flags do not mutate backend observations, payload COW
isolates old versions, and unchanged projection sources retain their backing owner.
Image tests cover size/channel preservation, no small-image upscaling, first-frame
animation, budget/permit release, original click payload, stable repaint identity,
unmount removing atlas entries and releasing pixels, and cancellation of a waiting
decode without retaining its encoded source. The main and child host image/stream
controls are included in the suites above.

Two failures found during implementation were repaired rather than ignored:

- `DynamicImage::thumbnail` upscaled tiny images beyond the exact reservation.
  Scaling now runs only when an edge exceeds the thumbnail limit; a small-raster
  regression and six main-session image tests pass.
- A cancellation test dropped a GPUI entity outside an App update and asserted
  before GPUI processed deferred entity release. The test now drops inside an
  update and drains tasks; its Weak assertion passes. Production mounted-frame
  release is independently exercised by the atlas lifecycle test.

Active LSP probes reported no errors for the changed ownership/image paths.
One intermediate six-path probe timed out on one path; the final repeat with a
2-second budget confirmed all six paths clean. Cargo evidence above remains
necessary; LSP results do not replace behavior tests.

## W1 synthetic requested-allocation evidence

The [probe](probe/README.md) was migrated to current constructors and Arc delivery,
without changing the frozen content. Fixture SHA-256 remains:

```text
3b086a8594c175303e0f25f7e44924fe295025edd7d1ec366acee028f2b14a4d
```

2,000 history messages × 256 normalized text bytes; 256 unchanged-history updates;
1/4 listeners; drain every 1/8 updates. Each candidate scenario ran three times in
fresh processes. Allocation/queue counts were identical across repetitions; all
cursor/equality/overflow/drop controls passed. Raw synthetic results are retained
in `sharing-candidate-results.json`. No user history or memory contents are included.

| Operation | Historical baseline requested bytes | Candidate requested bytes |
| --- | ---: | ---: |
| One `ConversationSnapshot::from` | 9,308,010 | 240,020 |
| One owned `SessionSnapshot::clone` | 9,308,096 | 240,106 |

The clone row deliberately measures the owned DTO, not an Arc clone. Actual
published-version fan-out uses Arc clones. First-projection requested bytes fell
97.42% for this fixture; remaining allocation includes collection/index copies.

| Listeners / drain interval | Historical total allocated bytes over 256 updates | Candidate total | Historical queue-boundary extra live bytes | Candidate extra live bytes |
| --- | ---: | ---: | ---: | ---: |
| 1 / 1 | 9,533,051,776 | 62,258,560 | 9,312,028 | 908 |
| 1 / 8 | 9,533,050,752 | 62,257,536 | 74,490,784 | 1,703,846 |
| 4 / 1 | 16,684,022,272 | 62,288,896 | 37,248,112 | 3,632 |
| 4 / 8 | 16,684,018,176 | 62,284,800 | 297,963,136 | 1,709,318 |

Extra live is measured relative to a ready hub, after local snapshot drop and
before drain; it excludes already-retained history and is not true peak memory.
The immediate case shares the event with the hub's current version, hence its
small delta. All owners dropping returns counted live bytes/blocks to baseline.

The probe lock hash matches the historical baseline:
`d62f33283aa33ff78b6f4f8685c9cbb89e45ce775614dec3afe722810d0768cd`.
Candidate executable SHA-256 at measurement:
`f5d546fd2b170ba64c52da8b8d157ee509fb405c63c2caae931600cbf9848f9d`.
This is a comparison to recorded baseline counts, not a newly interleaved A/B run.
It does not isolate the contribution of snapshot Arc from Domain COW, simulate
real UI scheduling, or establish native RSS, footprint, peak or latency savings.

## Follow-up 3: child-history retention byte budget

Child-history captures withdrawn from a reader were retained under count limits
only (8 per parent session, 256 globally). Eight small captures and eight very
large ones counted the same, so one oversized child history could occupy the
whole cache.

`crates/backend/src/backend/child_history.rs` now also retains a capture only
while the estimated total stays within `MAX_RETAINED_BYTES` (64 MiB):

- `RetainedBatch` stores a `bytes` estimate computed once at retention time.
- `retained_bytes` measures that estimate by streaming the batch's `Debug` output
  into a counting sink, so it covers every retained field without allocating a
  copy; escaping makes it slightly conservative.
- `retain_child_batch` keeps the previous identity de-duplication and the 8/256
  count limits, then evicts oldest-first until the byte budget holds. The capture
  just retained is never dropped, even when it alone exceeds the budget.
- Lookup, refresh fallback, lease validation and the watcher lifecycle are
  unchanged; the budget only shortens how long an already-withdrawn capture can
  be reused for a refresh.

Evidence at this checkpoint:

| Check | Result |
| --- | --- |
| `cargo test -p octarium-backend --lib child_history` | 14 passed, including byte-estimate, oldest-first eviction, single-oversized-capture retention and the 8-per-session count limit |
| `cargo test -p octarium-backend --lib backend::` | 392 passed |
| `cargo clippy -p octarium-backend --all-targets -D warnings` | Passed |
| `cargo check --workspace --all-targets` | Passed |

Remaining limits:

- The budget is a heap estimate, not an exact accounting; GPU/native buffers do
  not exist on this path, but Rust allocator metadata is not counted.
- 64 MiB is a fixed policy value, not a measured optimum. A capture larger than
  the budget is still retained because a reader may need it immediately.
- This bounds withdrawn-capture retention only; an active pending read is bounded
  by its own request window and timeout.

## Follow-up 4: cold panels discard and rebuild

An inactive tab used to keep its whole derived presentation resident: projected
rows, prepared payloads, reading documents, execution caches and per-disclosure
scroll handles. That is the largest rebuildable cost of a long session that is
not currently on screen.

`SessionPanel` now reclaims it after the panel has stayed inactive for a grace
period (`COLD_RECLAIM_AFTER`, 30 s), so quick tab switching stays warm:

- `TranscriptState::reclaim_derived` captures the reading position, drops the
  projection and activity groups, clears detail scroll handles and geometry, and
  empties the virtual list so the next rebuild cannot append a second copy.
- It also clears the `synchronized_*` markers, so the rebuild is a normal source
  sync rather than a special path.
- `is_cold_reclaimed` makes the host skip projection work while the panel is
  cold; without it the notify that follows a reclaim would immediately rebuild
  what was just released. A warm inactive panel keeps syncing exactly as before.
- `Panel::set_active(true)` cancels a pending reclaim, syncs once, then
  `restore_cold_anchor` returns the reader to the captured offset, or to the tail
  when they were following it.

Retained across a reclaim: the shared `Arc<SessionSnapshot>`, drafts, disclosure
state, the session resource and the runtime. Rebuilt on demand: rows, prepared
images and JSON views, Markdown documents, layout measured by the virtual list,
and per-row text state.

Evidence at this checkpoint (`--locked --offline`, tests
`-- --test-threads=1`):

| Check | Result |
| --- | --- |
| `cargo test -p octarium-ui-sessions --lib panel::tests::transcript::cold` | 3 passed: warm window within the grace period, cold release with the same reading position and draft, tail-following resumes, and a cancelled reclaim never rebuilds a warm panel |
| `cargo test -p octarium-ui-sessions --lib` | 541 passed, 28 existing ignored |
| `cargo test -p octarium-ui-message --lib` | 52 passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy -p octarium-ui-message -p octarium-ui-sessions --all-targets --no-deps -D warnings` | Passed |
| Focused rustfmt / `git diff --check` | Passed |

An unmodified crate outside this change (`crates/backend/src/sessions/service.rs`,
`large_enum_variant` under feature unification) fails strict Clippy when backend
is linted as a dependency of Sessions; it was not modified or suppressed here.

### Why full history windowing is not implemented in this slice

Windowing the *source* history — keeping only a window of the conversation in
memory and reading older spans back from the Pi JSONL on demand — is the item-1
lever that ChatGPT gets for free from its server-backed model. In Octarium the
retained domain conversation is shared by every reader through
`Arc<SessionSnapshot>`, so a per-panel window cannot be dropped unilaterally:
it would need a windowed observation contract (window identity, cursor/anchor,
on-demand read ordering, and a replacement rule for `Copy`/export that currently
assumes the whole timeline). That is a protocol-level design change, not a local
cache. This checkpoint therefore implements the discard/rebuild half that the
current contract supports, and leaves the windowed-read contract as the next
design step rather than half-implementing it.

## Remaining limits

- Independent raw/normalized representations within one source still coexist;
  independently decoded equal records are not content-interned. Streaming tails,
  hidden/unknown payloads, map keys and some derived caches still allocate.
- COW isolates mutations by copying a shared object's backing data. Mutating a
  previously published large message/activity can still be expensive; this work
  targets unchanged committed history and fan-out, not every mutation path.
- The image limits bound retained CPU pixels and display decoder concurrency,
  not total process memory. Codec scratch space, resize/orientation temporaries,
  encoded bytes, frame transitions and GPU/driver capacity are separate.
- Attachment import validation/conversion now has its own two-worker FIFO
  admission and cancellable job ownership; see the follow-up below. Its permits
  are separate from the display decoder pool, so up to two import and two display
  workers can execute. Queued clipboard bytes and accepted draft payloads still
  have no process-wide byte budget; per-input and per-slot count limits remain.
- A running synchronous codec cannot be forcibly interrupted; unmount cancels
  waiting/delivery ownership, while an already-running bounded decode may finish.
- Animation previews now use their static first frame; original encoded bytes
  remain preserved. Oversized/full-budget images fall back rather than allocating
  without limit. No native visual/performance acceptance is implied.
- No event coalescing, history truncation, inactive-tab unloading, allocator
  replacement or dependency upgrade was added.

## Follow-up: attachment import admission and cancellation

Implemented after the user requested continuing memory work:

- Private `panel/attachments/import.rs` owns a process-wide two-slot FIFO pool,
  waker-based admission (no polling timer), RAII worker permits and cancel signals.
- `ImportJob` retains its `Work`; removal/preview invalidation/panel drop cancel
  pending work and release captured sources instead of leaving detached tasks.
- Reads, raster validation, conversion and base64 preparation check cancellation
  at stage boundaries. Already executing synchronous I/O/codecs are not preempted;
  their permit remains held until the worker actually returns.
- Original job IDs, current-slot lookup, selection-order commits, settlement
  transfer and independent sibling/explicit-mode ownership are unchanged.
- Supported raster dimensions are checked before decoding; retained base64 length
  is checked before allocating another decoded vector.

Verification at this follow-up checkpoint:

- `cargo test -p octarium-ui-sessions --lib panel::attachments --locked --offline -- --test-threads=1`: **24 passed**, including FIFO/wake/cancellation, worker-held permit, completion self-removal, real-panel queued-preview release and panel-drop release.
- Composer transitions filter: **5 passed**.
- `cargo clippy -p octarium-ui-sessions --all-targets --locked --offline -- -D warnings`: passed.
- Changed attachment paths: active LSP **5 clean**, scoped format and diff whitespace checks passed.
- Final `cargo check --workspace --all-targets --locked --offline`: passed.
  An intermediate run encountered an unrelated concurrent edit at
  `crates/ui-app/src/app/removal.rs:297`; that blocker was absent on the final
  rerun. No unrelated source was changed by this task to bypass it. One unrelated
  `unused_mut` warning remained at `crates/ui-app/src/app/navigation.rs:298`.
- The recurring cached backend test diagnostic at line 5395 was independently
  rechecked with `cargo check -p octarium-backend --tests`; exit 0. Large-file LSP
  cannot refresh that entire file, so the old cache is not a current compiler error.

This validates bounded execution and release, not a measured native MB reduction.
It does not add a global queued-payload byte budget or unify display/import slots.

Next: rebuild/restart explicitly when the user is ready, verify the new executable
identity, and measure the same native session/viewport workflow. Do not attribute
this probe's percentage reductions to the currently running old process.

## Follow-up 2: child evidence key and idle syntax worker

Two further low-risk sources of retained state removed after the first follow-up.
Neither added a new cache, protocol field or retained owner.

1. Child conversation change detection used `format!("{batch:?}:{live:?}")` in
   `crates/ui-subagents/src/stream.rs`, `stream/canonical.rs` (`sync_messages`) and
   `subagents/control.rs` (inside render). That built a copy of the whole child
   history on every frame and then kept it as the transcript's revision key.
   `evidence_key` now streams the identical `Debug` bytes into two independent
   `DefaultHasher`s and keeps only 32 hex characters. Equal content still yields
   an equal key and changed content yields a different key; the two-hasher key
   makes an undetected change impractical for UI change detection. `ChildTranscript`,
   `TranscriptRevision::Child` and every adoption/ordering rule are unchanged.
2. `ReadonlySyntax::highlight` cleared scopes on plain/unknown output but kept its
   worker channel, so the worker thread retained the previous document's per-line
   `ParseState`/`ScopeStack` checkpoints until the leaf died. Plain output now drops
   the sender as well, which ends that worker and releases its checkpoints; a later
   language starts a fresh worker and reparses. Dropping a leaf behaves as before.
3. The digest was still recomputed on every frame. `ChildEvidenceCache::derive`
   now produces the live projection, the bounded producer messages and the three
   revision keys (`history`, live `messages`, reply `messages`) once per adopted
   inspection. Every production assignment of `observed_reply`/`reply` goes through
   `set_observed_reply`/`replace_reply`, which refresh the cache, and the render
   path only clones a 32-character key. That removes the per-frame live clone and
   the per-frame O(history) hash. `sync_messages` now takes the precomputed key
   instead of hashing its slice itself.

Evidence at this checkpoint (`--locked --offline`, tests
`-- --test-threads=1`):

| Check | Result |
| --- | --- |
| `cargo test -p octarium-ui-subagents --lib` | 85 passed (includes 3 new evidence-key controls, one of which hashes a >100 kB synthetic history and asserts the key stays 32 characters) |
| `octarium-ui-subagents` control tests | 26 passed; the multi-phase inspection adoption test now also asserts the cached key equals a freshly derived key after every adoption |
| `cargo test -p octarium-ui-subagents --test subagent_stream --test public_stream_live` | 5 passed |
| `cargo test -p octarium-ui-syntax --lib readonly` | 6 passed, including worker release and on-demand restart |
| `cargo clippy -p octarium-ui-subagents -p octarium-ui-syntax --all-targets -D warnings` | Passed |

Remaining limits:

- Evidence keys are derived when an inspection is adopted, not per frame. A new
  adoption still hashes the adopted content twice (live and messages variants);
  that cost is proportional to one capture, not to frame count.
- Content equality is now a 128-bit digest comparison rather than a textual
  comparison. A collision would delay one UI refresh; it grants no authority.
- Releasing the syntax worker means a de-highlighted leaf that becomes code again
  pays a full reparse. Sparse checkpoints for very large read-only code were
  deliberately not added.
