# Dev-only shared test support extraction

## User scope and current evidence

The user requests all local `test_support` infrastructure in one dedicated
crate, imported only for tests. Continue the existing B5 task in this checkout.
The explicit new member is `minipi-test-support`; the target workspace has18
members, with Desktop remaining the sole default. This updates the previous
17-member packaging checkpoint without authorizing production Desktop assembly.

Current local support is eight files in two feature crates. They contain real
Backend composition, an API-controlled Backend, identity-only session summaries,
test performance cells/RAII samples and two distinct GPUI initializers. These
helpers do not require private Sessions/Subagents state or a dependency on either
leaf crate. The existing minimal `cfg(test)`/`test-support` observation methods
that access their owners' private state remain with those actual owners.

## Concrete ownership and mappings

| Existing source | Canonical new owner / treatment |
| --- | --- |
| Sessions `src/test_support.rs` | Remove the local module declaration/file after consumer qualification. |
| Sessions `src/test_support/backend.rs` | `minipi-test-support/src/backend.rs`: preserve both actual-service composition functions. |
| Subagents `src/test_support/backend.rs` | Same backend module: preserve the complete controlled Backend, queues, receipts, event hub and every helper assertion. |
| Sessions and Subagents `src/test_support/pi.rs` | `minipi-test-support/src/pi.rs`: one identical summary body, using Domain directly. |
| Sessions `src/test_support/performance.rs` | `minipi-test-support/src/performance.rs`: same cells, Rc ownership, Instant sampling and Drop. Export from this test-only library without inner `cfg(test)`. |
| Sessions `src/test_support/app.rs` | `minipi-test-support/src/app.rs::init_sessions_app`: preserve Kit -> settings actions -> themes -> selection registration order. |
| Subagents inline `src/test_support.rs::app` | Same app module's `init_themed_app`: preserve Kit -> themes only. |
| Subagents `src/test_support.rs` | Remove the local module file after consumer qualification. |

The new library uses substantive `lib.rs`, `backend.rs`, `pi.rs`, `performance.rs`
and optional `app.rs`, with no `mod.rs`/include/consumer-source dependency. Public
visibility is limited to its test-library API; private implementation fields and
methods remain private. Do not construct replacement production controllers.

## Dependency and cfg contract

- Existing consumers add `minipi-test-support` only to `[dev-dependencies]`,
  enabling its `ui` feature for their GPUI tests. Under `#[cfg(test)]`, their
  root imports `minipi_test_support as test_support`; retain private module paths
  where compatible and change Sessions initializer calls to the explicit new
  initializer name. Remove the two local support trees after replacement proof.
- New support defaults to headless API/Domain/Pi/Backend fixtures. Its `ui`
  feature alone enables Shared UI and exact existing GPUI Kit0.7.0 test support.
  Keep the already-existing Backend `test-support` feature available to these
  fixtures; add no new production test feature or privileged public accessor.
- No support dependency on Sessions, Subagents, App, Workspace, Desktop or other
  feature views. No production normal/build consumer may reach test support.
  Domain/API/Pi/Backend/i18n normal/build/dev trees remain GPUI-free.
- A consumer's `cfg(test)` does not propagate to this dependency: fixture exports
  compile as normal library items inside the dev-only support crate. Owner-local
  performance fields and imports stay test-gated in Sessions.
- Preserve all external versions/features/resolution; Root registration and only
  necessary local lock records may change. Compare all903 full external records.

## Write ownership and sequence

This is a tightly coupled extraction with one active source writer at a time.
One dedicated component implementer owns only `crates/minipi-test-support/**`,
reading complete current helper originals in the primary project and retaining
their bodies/assertions. No child Cargo, source changes elsewhere, lock edits,
staging, task edits, worktree operations or further delegation.

Parent owns Root manifests/local lock synchronization, existing consumer
manifests/imports/callers, old-file retirement, validation and integration.
Component handoff must name every old/new function/type, visibility/import/cfg
adaptation, preserved assertion and the initializer distinction. Parent verifies
actual code/diff before integration and completes meaningful gates before review.

1. Preserve actual current source/modes, index observations and external records;
   record test discovery before edits. Entry packet is
   `/tmp/minipi-test-support-before-8vlb8ssh` (564 files,17 members,903 records).
   Observed index SHA256 is
   `9231ddfe7e51aedd0f56a4456adf9abb5f6edf8c2c302105668e9267eae6b817`;
   this is not equivalent to the older cleanup index. Never restore either.
2. Implement the new support crate while original consumers remain unchanged.
3. Parent registers member/dependency, migrates consumers and qualifies complete
   normalized helper bodies/assertions before deleting eight old support files.
4. Preserve original tests/case identities and execute scoped actual consumers;
   do not fabricate tests, weaken assertions or fix unrelated historical failures.
5. Validate dependency graphs, all-target/all-feature non-Desktop compilation,
   strict Clippy, changed-source format/LSP, scoped tests and independent review.

## Acceptance and limits

- One substantive support crate owns all eight former local support sources;
  summary duplication is removed and distinct initializers stay distinct.
- Only dev imports activate these fixtures; release/production normal/build
  graphs exclude support, and protected headless graphs exclude GPUI.
- Actual discovered Sessions/Subagents tests and original assertion semantics
  remain; native targeted execution is accounted separately from discovery and
  historical full-Sessions failures. A green compilation is not native GUI proof.
- Default Desktop, HEAD/branch, existing dirty work and all903 external records
  remain protected. Index observations are reported honestly during concurrent
  staging activity; no restore/stage/commit/push is performed.
- No new application policy, lifecycle/wire change, real Desktop startup,
  historical failure waiver, task completion or archive.
