# Binary Chunk migration

Date: 2026-11-16. Status: implemented in the working tree; focused validation
passes; workspace acceptance remains blocked. No live UI or daemon was restarted.

## Scope and compatibility

[Cost evaluation](chunk-cost-evaluation.md) justified replacing numeric JSON
byte arrays, not replacing the Vec container or all business serialization.
Protocol version/minimum are now **5/5**, ALPN remains `octarium`. Both peers must
upgrade together; v4 is explicitly rejected in framing and both handshake
messages. Existing running v4 processes are not silently upgraded.

The production [codec](../../../crates/protocol/src/chunk/codec.rs) encodes bounded
big-endian metadata followed by at most 64 KiB raw bytes. Request/result backend
identity is at most 1024 UTF-8 bytes; lengths, UTF-8, target and trailing bytes
are checked before copying owned target/data. Encoders allocate exactly one frame.
See the [wire decision](../11-10-quic-direct-remote/reference/protocol-decisions.md#protocol-5-chunk-payload-kind-13)
for layout. Business request/result/event objects remain JSON.

Client request generation, client reader, daemon writer/reader and scripted
client fixture all use this codec. There is no remaining production JSON Chunk
encoder/decoder in the reviewed call chain. The benchmark deliberately retains
numeric JSON as a reference. Client request generation also borrows fragment
slices instead of first copying all fragment payloads, but still collects the
encoded request frames; this is not a complete request-memory budget.

Object ceilings (80 MiB maximum, negotiated downward), aggregate partial-object
reservations (96 MiB), fragment ordering/interleaving and deadlines remain the
assembler's responsibility. An oversized object declaration with a bounded valid
fragment reaches target-scoped `Oversized` before object reservation, rather than
being misclassified as malformed framing and closing the lane. Tests cover both
negotiated and global overflow, then completion of a subsequent valid transfer.
Malformed/truncated/unknown-target envelopes fail closed. Oversized output results
still produce an explicit failed operation, not fabricated success.

## Production-codec experiment

Five warm, alternating release trials through the actual codec and assembler:

| Approximate source | Numeric JSON median | Binary median | Local ratio |
| --- | ---: | ---: | ---: |
| 64 KiB | 1.209 ms | 0.116 ms | 10.44x |
| 1 MiB | 19.990 ms | 1.803 ms | 11.09x |
| 8 MiB | 168.699 ms | 15.547 ms | 10.85x |
| 32 MiB | 655.928 ms | 64.277 ms | 10.20x |

The last source serializes to 33,596,037 bytes. Numeric framed traffic is
123,882,636 bytes; production binary is 33,621,174 bytes (about 72.9% fewer).
These are synthetic pipeline-phase sums and encoded bytes, **not** measured
socket latency, process-memory savings or tenfold real UI responsiveness. Every
trial checks target, reassembled bytes and typed fixture equality. No timing
threshold is installed in CI.

```sh
cargo test -p octarium-protocol --release --locked --offline \
  --test chunk_overhead_perf evaluate_production_binary_chunk_cost \
  -- --ignored --nocapture
```

Log: `/private/tmp/octarium-chunk-production-perf.log`.

## Validation and remaining failures

- Protocol complete test command: 58 library + 1 benchmark-correctness + 5 large
  object integration tests PASS; 2 opt-in performance cases ignored by default.
- Protocol + transport nextest: 85 PASS, 2 opt-in cases skipped.
- Focused client remote/typed-control/preferences and daemon payload tests:
  37 PASS. Selection deliberately excludes independently changing heartbeat
  control-turn tests; it is not a replacement for workspace acceptance.
- Client/daemon/protocol scoped check and test-check PASS.
- Final workspace all-target check PASS after an earlier concurrently changing
  heartbeat test failed to compile against private state.
- Workspace all-target/all-feature Clippy with `-D warnings`: PASS at the sampled
  working-tree state. Owned-file rustfmt and `git diff --check`: PASS.
- Workspace fmt fails on concurrent non-Chunk edits; no blanket reformat applied.
- Full isolated-HOME workspace run with `--no-fail-fast`: **3090 PASS, 7 FAIL,
  16 ignored** across 60 reported summaries, plus a custom native target failure
  outside those summaries. This is NOT an all-green workspace.

Failures in that last run:

1. Two client discovery tests: Busy (`service state is busy` / `mutation owns
   the session`).
2. Architecture controls scanner flags `Input::new` in concurrent PTY fixture code.
3. Two daemon Pong-priority/reserved-budget tests fail their scheduling assertions.
4. Temporary daemon `offline_lengths` target lacks its required environment.
5. Pi installed-SDK discovery reports missing `semver` and nested regex assertions.
6. Custom terminal `window_reentry` target expects 66 admitted input events but
   observes 4 (not represented in the seven standard failed-test count).

An earlier full attempt also failed two concurrently added client heartbeat
control-turn tests; those no longer failed in the later run. Earlier failures
are retained as history, not erased by the later result. No tests were weakened,
product fixes for unrelated writers were not applied, and no causal innocence is
inferred solely from a test name.

Artifacts: `/private/tmp/octarium-chunk-final-gates-19onouas/` (`results.json`,
`tests.log`, `check-final.log`, `chunk-focused.log`, `protocol-transport.log`,
`workspace-no-fail-fast.log`, and corresponding result files).

## Next memory work

Binary framing removes amplification, not the full-history source. Concurrent
`SessionUpdated` work omits unchanged fields against a delivered baseline; changed
conversation/transcript fields still replace their retained contents in full.
Bootstrap/resync and subscription baselines still retain full snapshots. That
concurrent work is not validated by the Chunk test results above. Each client
lane can still hold assembly/parse/model/projection allocations. A
[bounded session-history design](session-history-window.md) must change retention
and publication together, with explicit historical paging rather than receiving
full snapshots and trimming afterward. Native before/after footprint and latency
acceptance, including the below-500-MB target, remain open.
