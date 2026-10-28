# P0/P1 checkpoint: snapshot allocation attribution

Status: **W1 structural baseline measured; P0/P1 incomplete; no production optimization selected.**

This checkpoint belongs to [the memory plan](plan.md). Work is isolated in
`/Users/texas/Workspace/minipi-ui-memory-optimization`, branch
`perf/memory-optimization`, based on `9b7a7e4502f324aada999b0d51e69a00f43a1947`.

## 1. Inputs and preservation

The worktree inherited five tracked working-tree changes in ui-component and
ui-sessions, the untracked `native_single_line_input.rs`, and the plan. These
were copied to match the main checkout, not introduced as memory optimizations.
Their bytes were checked against the origin manifest and remained unchanged at
this checkpoint. The inherited formatting differences were not rewritten.

New work consists of the plan navigation, this record, and a standalone
[diagnostic probe](probe/README.md). Production API, Domain, Backend and UI
implementations are unchanged by P0/P1. No application restart, model request,
user-history read, dependency upgrade or main-worktree source edit was performed.
The main checkout remains independently editable; its later changes are not
silently synchronized into this experiment.

### Build identity

| Field | Value |
| --- | --- |
| Platform | macOS 27.0, build 26A428, arm64 |
| Rust | 1.100.0-nightly, bba531001, 2026-09-20 |
| Cargo | 1.100.0-nightly, 495c385d0, 2026-09-16 |
| Probe profile | release, no additional features, locked/offline, one Cargo job |
| Probe Mach-O UUID | `D4E3F45D-1875-37BA-8F42-004C7FB7EB5C` |
| Probe binary SHA-256 | `f2b3922759830d2476644b0a1654b67c105119c03fbae0d6f4498eac05a2dea2` |
| Workspace Cargo.lock SHA-256 | `37f0a732f0ec10bed5a9f9cfddf4b15d8563632e9b344f650ebfd78bfe8190fa` |
| Probe Cargo.lock SHA-256 | `d62f33283aa33ff78b6f4f8685c9cbb89e45ce775614dec3afe722810d0768cd` |
| Probe main.rs SHA-256 | `15a4683d8eec937427f7ac6cea03d88253fa300098b9c34922f3e1d0ee5b3e43` |
| Probe accounting.rs SHA-256 | `040273fa75fd6d392a6e8b3bebb0971eefb1778858a898119a05e8ff37923076` |

The standalone graph contains the local API/Domain crates, serde_json 1.0.151,
sha2 0.10.9 and their resolved dependencies. It is **not** the full application
feature graph. Relative to versions present in the workspace lock, its resolution
also contains libc 0.2.191 rather than 0.2.189, syn 3.0.9 rather than 3.0.6,
and unicode-ident 1.0.27 rather than 1.0.26. The application lock was not changed.
This limits native/performance extrapolation; any future comparison must use a
common frozen graph for both variants.

## 2. Fixed fixture and measurement scope

`w1-history-v1`: 2,000 synthetic history messages × 256 ASCII text bytes, or
512,000 normalized text bytes. The retained model also includes owned normalized
message/raw JSON/history-entry representations. Text byte count is not total
model size. Full fixture content identity:

```text
3b086a8594c175303e0f25f7e44924fe295025edd7d1ec366acee028f2b14a4d
```

The probe counts requested Rust allocation bytes and logical allocations/frees
through a process-local wrapper of System. Its allocator self-check, exact-drop
checks, real EventHub ordering/overflow controls and initial/final timeline and
history equality all pass. Details and measured boundaries are in
[probe/README.md](probe/README.md).

All scenarios publish 256 updates with unchanged history. Queue capacity is256;
we deliberately drain at intervals1/8 rather than retaining all256 versions.
The8-update bound was fixed before the final measurement set to avoid unnecessary
multi-GB pressure. Four scenarios were alternated, each repeated three times,
with a fresh process per run. Each process warms projection/clone paths once.
These are short structural samples, **not** the plan's60-second native warm-up
plus5-minute process observation, W0, or a30-minute acceptance run.

## 3. Results

All twelve final runs exited0. Allocation-byte and queue-boundary counts were
identical across the three repetitions of each scenario. Instrumented timings
varied; they are not used to declare latency/CPU acceptance.

### First projection and subsequent copy

| Operation | Requested bytes per instance | Allocation operations |
| --- | ---: | ---: |
| `ConversationSnapshot::from(&state)` | 9,308,010 (8.877MiB) | 68,003 |
| `SessionSnapshot::clone()` | 9,308,096 (8.877MiB) | 68,008 |

These values demonstrate that a subsequent full snapshot clone is almost as
expensive in allocation bytes as generating the first projection. After dropping
the sampled object, live bytes and blocks return exactly to the original counters.

### End-to-end ownership-chain attribution

The delivery loop mirrors the current Backend publisher's copy topology and uses
the real public EventHub for fan-out. It is not the private publisher, real UI
adoption, concurrent execution or a replay of current user traffic.

| Listeners | Drain interval | Requested bytes over256 updates | Queue-boundary extra live | After drain: remaining live delta |
| ---: | ---: | ---: | ---: | ---: |
|1|1|9,533,051,776 (8.878GiB)|9,312,028 (8.881MiB)|896B|
|1|8|9,533,050,752 (8.878GiB)|74,490,784 (71.040MiB)|1,728B|
|4|1|16,684,022,272 (15.538GiB)|37,248,112 (35.523MiB)|3,584B|
|4|8|16,684,018,176 (15.538GiB)|297,963,136 (284.160MiB)|6,912B|

GiB totals describe repeated allocation churn over the run, **not simultaneous
physical consumption**. The queue-boundary measurement is taken after publication
and local snapshot drop, before drain; it excludes temporary coexistence during
projection and fan-out and is not the true peak. Small post-drain deltas are
retained empty queue capacities; dropping all subscriptions and hub returns exact
live bytes/blocks to their baseline. This is duplication/queue amplification,
not evidence of a new lifetime leak.

Instrumented publish-only p95 medians (range across three runs) were:

| Listeners / drain interval | p95 median | Range |
| --- | ---: | ---: |
|1 /1|6.390ms|5.884–6.502ms|
|1 /8|5.571ms|5.344–5.648ms|
|4 /1|9.827ms|9.576–10.639ms|
|4 /8|10.528ms|10.177–10.894ms|

These times include allocator-counter atomics and exclude first projection and
local snapshot drop. No UI-frame, native-input latency, sustained CPU or candidate
performance conclusion follows from this table. Baseline runs were not isolated
from other system/build activity; use an uninstrumented timing phase later.

## 4. Production representativeness

Source inspection currently finds one long-lived typed subscription per workspace
Sessions controller, not one per session/tab. The API permits more clients;
bootstrap replacement can briefly overlap subscriptions. Events are service-wide
and filtered by the typed client rather than a server-side session filter.

The UI drains with a4ms/64-observation budget plus bounded lookahead; it does not
synchronously drain after every1/8 producer updates. The producer can also dedupe
changed session IDs before publishing. Settings/opening/editor/runtime changes can
publish without changing transcript sources revision.

Consequently:

- the1-listener case has structural relevance, but its rates/queue depths are
  not measured production workload;
- the4-listener case is a scalability stress case, not evidence that the current
  user process holds four copies per session;
- the fixed-history updates isolate copying, not sparse-token parsing or real
  publish-to-adoption latency;
- neither the284MiB queue case nor the8.878GiB churn total is a promised saving
  from the currently running application's roughly529MiB live heap.

Source routes:

- [Backend publisher](../../../crates/backend/src/backend/session.rs): `publish_session`.
- [EventHub](../../../crates/api/src/events.rs): bootstrap/publication/listener clone.
- [Snapshot payload](../../../crates/api/src/snapshots.rs): owned `conversation`.
- [Domain projection](../../../crates/domain/src/session/projection.rs): full projection and Clone.
- [Typed client](../../../crates/ui-sessions/src/controller/typed_client.rs): subscription and filtering.
- [Controller drain](../../../crates/ui-sessions/src/controller/authority.rs): observation budget.

## 5. Behavior baseline and failed gates

| Check in isolated worktree | Result |
| --- | --- |
| API + Domain all-target tests | API11 unit +20 service semantics +1 settings display; Domain41;73 distinct passes |
| ui-text complete library tests |149 passed,0 failed |
| Markdown file-host lifecycle filter |2 passed; subset of149, not extra cases |
| ui-sessions `markdown` filter |6 passed,5 failed,537 filtered; exit101 |
| Standalone probe release build | exit0 |
| Standalone probe package-scoped fmt check | exit0 |
| Standalone probe all-target strict Clippy | exit0 |

Current five failed session controls, with no assertion edits:

1. `panel::tests::markdown_rendering::ordinary_output_routes_inline_references_setext_and_optional_pipe_tables`
2. `panel::tests::retained_commands::markdown_document_select_all_precedes_retained_code_leaf_commands`
3. `panel::tests::transcript::expanded_long_skill_read_output_reuses_retained_markdown_state_through_wheels`
4. `panel::tests::transcript::multiple_markdown_code_blocks_copy_independently_through_wheels_and_mutation`
5. `panel::tests::transcript::prose_and_plain_output_render_markdown_structure`

The first reports missing actual Markdown mounting, the long-skill case an
observed ID suffix mismatch, and others missing expected ElementIds. Their names
match the prior checkpoint, but this record only establishes current failures;
it does not diagnose or close them. Full Sessions, Backend, workspace checks and
native process acceptance were not run. The active LSP probe returned two
**inconclusive**, not confirmed-clean outcomes for the standalone Rust files;
the successful explicit Cargo build/Clippy are the available language checks.

### Unsuccessful measurement/tool attempts retained separately

- The initial smoke failed an exact-drop assertion by40 bytes: the probe dropped
  its own pre-baseline subscription Vec allocation. It was corrected to clear
  subscriptions while retaining that capacity. The failed log is not evidence
  against product lifecycle behavior.
- The first report claimed too-broad bootstrap payload equality. Final source
  explicitly checks and names initial/final timeline/history equality; it does
  not claim all fields or every event's payload were validated.
- An unscoped `cargo fmt --all -- --check` also inspected inherited input-file
  differences and failed. It made no edits. Final package-scoped fmt passes;
  unrelated formatting failures remain untouched.
- Context-mode JavaScript/Python runtime launches later failed with ENOENT;
  its shell runtime worked and was used to generate the evidence summary. These
  were tool failures, not successful verification or product faults.
- The initial12 successful runs predate the final equality clarification. They
  are preliminary only; this table uses the separate12 final runs rebuilt from
  the recorded source identity.

## 6. Candidate comparison and decision boundary

| Candidate | Current evidence | Missing evidence | Disposition |
| --- | --- | --- | --- |
| A: share immutable snapshot payload | Real DTO clone cost and real EventHub amplification quantified | Actual publish/adoption queue profile; old/new snapshot isolation and editor/settings/opening controls; candidate comparison | First candidate for a bounded P2 experiment, **not selected for production** |
| B: retire readonly parse checkpoints | Source shows per-leaf prior parse ownership; SyntaxSet itself is shared | W2 retained-byte split, code-language/streaming reparse cost, actual leaf counts | Keep pending; no savings estimate |
| C: reclaim settled retired subagents | Source shows retired collection and accepted-control retention constraints | W3 ownership/settlement counts and bytes | Keep pending; no blanket clear |
| D: trim rebuildable inactive caches | Source shows retained workspace features | W4 cache bytes, share ownership and restore latency/identity proof | Keep pending; no general trim framework |

A can reduce copies after first projection; it does not automatically remove the
first9.3MB projection or protect against indefinite retention of shared versions.
Possible alternatives to compare are sharing conversation only, sharing a broader
immutable observation, and avoiding redundant projection by a correct full-state
revision cache. Event coalescing is excluded from the first experiment because
editor intentions and independent settings/opening transitions require stronger
semantics. No candidate code is in this worktree yet.

Next steps:

1. Complete P0's native W0 recipe/controlled observation and refresh relevant
   broader behavior gates, preserving current failures.
2. Add a representativeness experiment using real Backend publication and typed
   drain scheduling before translating synthetic copy numbers into product savings.
3. Freeze a common dependency graph, add immutable old-snapshot/independent-intent
   controls, then compare **one** sharing candidate at the same public seam.
4. Measure uninstrumented timing separately; only after passing behavior/memory
   criteria produce a P3 choice record. W2–W4 may enter based on measured value.

## 7. Evidence locations

Raw commands, exit manifests, stdout/stderr, build/source hashes and features are
under `/tmp/minipi-memory-optimization-20261027/`; these local files may expire.
`w1-baseline.json` ties final12 output hashes to the measured source and executable.
No user messages, auth values, memory-object content dump or private paths from
user histories were captured. Keep this summary and the probe reproducible if
external raw data is removed; do not relabel a future rerun as the original one.

Selected raw-log SHA-256 values:

| Log | SHA-256 |
| --- | --- |
| probe-build-final.log | `aeac6309e46119362581e37619d398267d5e28b7791e4aac3cd164e5eaf7b6cc` |
| probe-clippy-final.log | `b60811d56f371a2e7760818f1c5c8ac799d66e2e1d8c8ff97caf0df37b27b971` |
| p0-api-domain-tests.log | `7b15acbaccfffed656f7f0140dd0335573382856ca7851268280b083a7e0e415` |
| p0-ui-text-full.log | `2940b3bcabd698e66d60df20d6f0f1b713fe9370a91f5f17b2af4d0979d4ef51` |
| p0-ui-sessions-markdown.log | `829aaa4879ed41fa2310c693488e5b2d0452202354c2ab520e0d1d854da224d2` |
