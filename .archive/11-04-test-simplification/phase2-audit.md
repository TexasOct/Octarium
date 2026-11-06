# Phase 2 audit: duplication and ownership

[Test simplification plan](README.md) · [History matrix](history-matrix.md)

## Method

Three static checks over the current test tree:

1. Exact test-body hash after whitespace/comment normalization.
2. Six-token shingle Jaccard over test bodies with at least 40 tokens.
3. Test-name token overlap across crates.

The audit covers every Rust test attribute under `crates/` and `apps/`.

## Findings

- **Exact duplicate bodies:** one group of ten `inventory_valid` /
  `event_inventory_is_valid` tests. Each validates a different crate's
  `INVENTORY` constant through `octarium_logging::validate_inventory`, so they are
  not removable duplicates.
- **Near-duplicate bodies:** only two pairs at Jaccard ≥ 0.82 in 3,010 tests
  (one `ui-app`, one `ui-syntax`); both still cover distinct scenarios.
- **Cross-crate name matches (Jaccard ≥ 0.55):** nine pairs. The exact-name
  pairs are layer-specific:
  - `backend` / `api` `snapshot_and_subscription_share_one_revision_barrier`:
    one drives `EventHub` directly, the other composes `LocalBackend`.
  - `agent-protocol` / `pi` model-selection tests: same scenario shape over
    `ModelCatalog` and `OfflineSettings`, two separate implementations.
  - Other pairs are different layers (UI vs backend, UI text vs sessions).

There is **no safe bulk-deletion target**. Removing tests would drop coverage of
a real layer or a separate implementation.

## First Phase 2 pilot

The `ui-text` reference-boundary family had two mirrored pairs:

- `reference_label_ast_boundaries_nested_direct_link` and
  `..._nested_reference_link`
- `reference_label_ast_boundaries_mixed_nested_direct_link` and
  `..._mixed_nested_reference_link`

Each pair differed only by source text and one extra copy-range assertion. The
shared scenario body now lives in:

- `crates/ui-text/src/markdown/references/tests.rs`: `nested_link_boundary`
- `crates/ui-text/src/markdown/html_literals/tests.rs`:
  `mixed_nested_link_boundary`

Both original test names and all assertions are preserved. Diff: 59 insertions,
76 deletions across the two files. Validation:
`cargo ck -p octarium-ui-text --tests` and
`cargo nextest run -p octarium-ui-text --lib 'reference_label_ast_boundaries'`
→ **8 run, 8 passed**.

## Decision

Phase 2 will not delete tests by name or similarity alone. The remaining
levers, in order:

1. **Shared scenario helpers / case tables** where bodies are structurally
   identical but inputs differ (the pilot above).
2. **Ownership-based assertion pruning**: read one contract across layers and
   keep one owner-level proof per invariant plus at most one seam test.
3. **Move tests to their owner** when a downstream test only re-asserts an
   upstream transformation.

Candidates for the next ownership read: `history`/projection, `tool_timing`,
and `queue_control`. Each requires manual review of the actual assertions; the
static analysis cannot certify redundancy.

## Tool-timing layer audit

Reviewed the timing tests in `domain`, `backend` (`sessions/resource`),
`ui-message`, `ui-sessions`, and `pi`:

- `domain` tests normalized projection retention of local timing.
- `backend` tests local reception intervals, monotonicity, unmatched ends,
  background runs, interruption, detached projection and generation reuse.
- `ui-message` tests presentation caching, name/history matching and sidecar
  removal.
- `ui-sessions` tests visible work-time formatting and timer continuity.
- `pi` tests source-duration decoding and saved-history projection.

Each layer asserts a different transformation; no assertion tree is redundant.
The earlier name-level similarity is shared vocabulary, not duplicate coverage.

## Helper consolidation

A body-identical helper search found repeated `draw(panel, cx)` definitions in
`ui-sessions` panel tests. A shared version now lives in
`crates/ui-sessions/src/panel/tests.rs`; `reading_layout` and `work_time` use it.

A caution from the first attempt: textually identical helpers can resolve
different imported aliases. `images`, `scroll_layout`, `row_layout` and
`transcript/groups` used `paint_revealed`, not the parent `paint`, so their local
helpers were restored. Validation after correction:
**56 affected tests run, 56 passed**.

The remaining Phase 2 work is manual owner review, not bulk removal. The next
high-value phase is Phase 3 (GPUI test reduction), because 1,016 tests still use
the virtual-window harness and 340 of them call no render/input/layout API
directly; converting those requires fixture-level redesign, not mechanical
edits.
