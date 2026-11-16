# Chunk numeric-array cost evaluation

Date: 2026-11-16. Status: evaluation completed; subsequently implemented as
[protocol-5 binary Chunk](binary-chunks.md). The original evaluation below
describes the pre-migration baseline, not the current production format.

## Decision

Optimize the representation of chunk bytes: the measured extra numeric-JSON
encoding/decoding cost is material enough to justify implementation design.
Do not replace `Vec<u8>` merely because traversal is O(n). Reading any incoming
representation remains O(n); the avoidable work is serializing each byte as a
JSON number and parsing that number again.

This decision does not establish that chunk decoding caused the observed live
8-GiB peak, or that a production UI will become ten times faster. It is a bounded
CPU/encoded-size decision, not memory or end-to-end acceptance.

## Reproduction

The only added code is the opt-in integration evaluation:
`crates/protocol/tests/chunk_overhead_perf.rs`.

```sh
cargo test -p octarium-protocol --release --locked --offline \
  --test chunk_overhead_perf evaluate_chunk_representation_cost \
  -- --ignored --nocapture
```

No user conversations, daemon, socket, UI window, live restart or extra dependency
is needed. Builds used matching nightly cargo/rustc 1.100.0-nightly, an isolated
`CARGO_TARGET_DIR=/private/tmp/octarium-chunk-cost-1qQ2vv/target`, empty rustc
wrappers, and four build jobs. Workspace release uses opt-level `s`, thin LTO,
16 codegen units; this is not a separate throughput-tuned build.

The deterministic snapshot-shaped fixture has ordinary/escaped/Unicode text,
tool arguments and raw JSON alongside normalized text. It is not a WireDTO-schema
fixture. Baseline uses the actual splitter, frame codec, JSON ChunkFrame decoder
and bounded assembler. The experimental variant keeps metadata, 64-KiB splitting,
owned chunk bytes, assembler and final typed JSON decode, but uses benchmark-only
length-prefixed JSON metadata plus raw payload bytes. It even retains a temporary
payload-to-frame copy. It is NOT a supported protocol-4 format or safe untrusted
parser: fixture-only slicing is intentionally not a production decoder.

Each variant warms once, then runs five trials in alternating order. Frames are
streamed and dropped, not collected into one large Vec. Every run checks exactly
one completion, target identity, byte-for-byte source equality and typed snapshot
equality. No fragile timing threshold is installed in CI. A separate nonignored
correctness test covers small and multi-chunk fixtures.

## Results

Final-source release run, five trials per cell. Sizes are approximate target
source sizes; actual serialized bytes are reported by the command.

| Target source | Numeric pipeline median | Experimental raw median | Local ratio |
| --- | ---: | ---: | ---: |
| 64 KiB | 1.203 ms | 0.115 ms | 10.46x |
| 1 MiB | 18.491 ms | 1.825 ms | 10.13x |
| 8 MiB | 144.828 ms | 14.578 ms | 9.94x |
| 32 MiB | 590.858 ms | 58.687 ms | 10.07x |

The 32-MiB fixture serializes to 33,596,037 bytes and 513 chunks.
Numeric framed bytes: 123,882,636 (3.6874x source).
Experimental raw framed bytes: 33,652,870 (1.0017x source).
That is approximately 72.8% fewer framed bytes in this fixture, not 72.8% less
process memory.

Independently computed stage medians at 32 MiB:

| Timed stage | Numeric JSON | Experimental raw |
| --- | ---: | ---: |
| Snapshot serialization | 25.612 ms | 26.027 ms |
| Chunk encoding/framing | 231.212 ms | 1.594 ms |
| Frame/chunk decoding | 305.377 ms | 0.962 ms |
| Assembler push | 0.814 ms | 0.495 ms |
| Final typed snapshot JSON decode | 28.926 ms | 29.447 ms |

Separate stage medians need not sum to the median trial total. In the median-total
numeric trial, chunk encoding + decoding is 90.70% of the timed total. The
assembler's byte copy is comparatively small; changing its Vec container is not
the first optimization supported by this experiment.

Three earlier full process runs produced 32-MiB numeric/raw medians of
1030.299/109.706, 617.360/60.369 and 649.446/61.415 ms. Their local ratios were
9.39x, 10.23x and 10.57x. Absolute timing varied with machine conditions, so the
first 1.03-second result must not be presented as a universal latency. All runs
support the same direction. The last source change only black-boxed the release
configuration guard to satisfy Clippy; the final source was rerun.

## What is and is not measured

Pipeline means the sum of individually timed serialize/encode/decode/push/final
parse stages. It excludes fixture construction, deep equality, most bookkeeping,
split/assembler setup and final object drops. It is not complete elapsed latency.
Some internal temporary drops remain inside phase timings. Raw framing uses
exact-size allocation whereas numeric encoding grows and trims a buffer: the
comparison evaluates the whole existing encoding path, not exclusively the
arithmetic cost of parsing one decimal byte.

No allocator counter, peak RSS/footprint, socket bandwidth, queue age, concurrent
producer, subscription refresh or domain projection was measured. Repeated
synthetic records do not prove a representative real snapshot distribution.
No base64 implementation or custom SIMD JSON-byte parser was benchmarked, so
there is no measured claim about their relative speed. End-to-end improvement
will be limited by remaining JSON/domain work and workload frequency.

## Implementation direction and gates

Prefer a bounded binary chunk envelope with raw bytes as the next design candidate,
while keeping business snapshots JSON for now. The evaluation does not select an
implementation or require changing all snapshot serialization.

1. Specify all chunk metadata and target identities, maximum header/data lengths,
   checked arithmetic, exact trailing-data rejection, object/aggregate reservations,
   fragment order, timeout and cancellation/resync behavior. Keep current authority
   and command-result semantics; do not relax limits to hide overhead.
2. Resolve protocol compatibility before wiring it in. Current rules forbid
   retyping existing Chunk fields; unknown frame kinds are errors. A binary body
   or new frame kind needs an explicit version/handshake migration under the
   protocol decisions, or a rigorously negotiated capability. Updating only one
   sender is unsafe. Do not silently reinterpret protocol-4 JSON Chunk.
3. Add malformed/truncated/oversized/interleaved-transfer tests and paired
   client/daemon compatibility tests. Retain old refusal guarantees. A benchmark
   fixture decoder is not eligible to be copied into production as-is.
4. Repeat the benchmark through the selected production codec, then use fixed
   history/update-rate and one/multiple-lane integration scenarios. Record actual
   transfer bytes, encode/decode time, queue bytes/age and concurrent reservations.
5. Measure UI/daemon peak and settled footprint separately. This optimization
   cannot remove the need for byte-budgeted queues, reduced full-snapshot fanout,
   reading viewport windowing or inactive-cache budgets.

## Validation and artifacts

- Protocol `cargo ck` and `cargo ckt`: PASS.
- Protocol all-target/all-feature Clippy with `-D warnings`: PASS.
- Protocol nextest library: 53/53 PASS.
- Protocol complete test targets: 53 library + 1 evaluation-correctness + 5 existing
  large-object integration tests PASS; manual performance case ignored by default.
- Final-source release performance case: PASS and all byte/equality checks held.
- Independent read-only benchmark audit: supports evaluation decision; explicitly
  excludes production-parser, memory and end-to-end claims.

Logs: `/private/tmp/octarium-chunk-cost-1qQ2vv/` (`perf.log`, `perf-2.log`,
`perf-3.log`, `perf-final.log`, `clippy-final.log`, `lib-tests.log`, `all-tests.log`,
`final-check.log`, `final-check-tests.log`). Full-workspace gates were not run for
this evaluation-only change; no production protocol or dependency was modified.
