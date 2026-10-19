# B5 warning cleanup and module decomposition

## Scope

Continue the existing B5 task in the dirty checkout at
`e9843457cb025c9e89810c84e4d2248dd95dac5a`. The user explicitly requires warning
cleanup and decomposition to cover `cfg(test)` as well as production code.
Preserve B1–B4 behavior, staged inputs, persistence and existing assertions.
This pass does not complete the remaining feature-crate extraction.

Entry recovery and original diagnostics:
`/tmp/minipi-warning-split-t3wHNE`. The entry index is retained as `index.before`;
the original staged source remains accessible through that unchanged index.
Durable source/log copies are retained under
`/Users/texas/Workspace/.minipi-ui-recovery/b5-ui-capabilities-74z5ai13/warning-cleanup-t3wHNE`.

## Source changes

- Sessions controller tests now place the fake transport in `tests/runtime.rs`
  and Backend worker driving in `tests/driver.rs`. Existing scenario modules
  continue to use the same controller, runtime and original worker queue.
- Files editor coordination has child modules for syntax configuration,
  external-change polling, draft capture/restore/retirement, and asynchronous
  I/O dispatch/outcome adoption. Resource and request identity checks, operation
  order, manual test dispatch, and injected panel callbacks remain in place.
- Font settings tests have their own module. The test-only opening-controller
  factory has a named function type. Remove unused fixture surfaces/imports and
  narrow private visibility instead of retaining obsolete adapters.
- Startup tests assert the already-expected `Busy` result from `ensure_runtime`
  rather than discarding its `Result`. Clippy fixes use equivalent empty checks,
  direct function references, and existing `Copy`/borrow semantics.
- Removed the two internal `adopt_history_preview` re-adoption methods, whose
  only reference was the forwarding wrapper itself. Initial saved-history
  construction and the active presentation state remain. No new warning
  suppression is retained.
- The duplicate inner module for three ignored maintenance pointer scenarios
  is named `legacy_scenarios`; their test bodies and ignore reasons remain.
- Architecture tests resolve Sessions sources in `minipi-sessions-ui` and
  catalog/sidebar composition in `minipi-workspace-ui`. Their existing dependency
  assertions remain; only the inspected ownership paths changed.

## Verification receipts

All Cargo commands are serial, locked, offline and use `-j1`. Tests use
`--test-threads=1`. The live target is `/tmp/minipi-b5-target-74z5ai13`, with stable
`TMPDIR`, `TMP` and `TEMP` set to `/tmp`.

- Initial workspace/all-target check: exit 0, with 44 distinct source warnings.
- `io-clippy`: workspace/all-targets/all-features Clippy with `-D warnings`,
  exit 0 and no project compiler diagnostics. This includes `cfg(test)`.
- `ui-tests`: complete Sessions unit run, exit 101: **420 passed, 107 failed,
  40 ignored**. Its Cargo invocation stopped before running Workspace UI.
  All 107 failures are in controller scenarios; preserve the complete log.
- Workspace UI whole-library execution: exit 101 / SIGABRT before a final test
  summary. Before the abort, 105 cases passed, 12 failed and 10 were ignored.
  `selected_panel_end_uses_product_close_coordinator` panicked because its
  workspace was not registered, then fixture cleanup panicked on a poisoned
  mutex. Do not report this as a completed suite or extrapolate those counts.
- Final source: `verified-clippy` exit 0, no compiler diagnostics;
  `files-tests` exit 0, **70 passed / 0 failed / 0 ignored** for `ui::files::`.
  These focused tests do not replace the failed whole-library receipt.
- Final scoped read-only rustfmt and whitespace checks: exit 0 for all 36
  changed/new Rust paths, including the architecture test file.
- `moved-bodies.json`: all 54 relocated method bodies match the staged originals
  after whitespace removal. This is a mechanical move comparison, not behavior
  acceptance or a Rust token parser.
- `control-sessions`: original staged controller scenarios rebuilt in an isolated
  target, exit 101: **23 passed, 107 failed, 40 ignored**, 397 non-controller
  cases filtered out. Its entire 107-name failure set matches `ui-tests` exactly;
  neither set contains an additional failure. All seven local compiler artifacts
  in this first control build were `fresh: false` from the control source.
- `control-workspace`: the original staged
  `selected_panel_end_uses_product_close_coordinator` also reports an unregistered
  workspace, then cleanup's poisoned mutex and SIGABRT. The other twelve observed
  whole-library failures were not individually replayed in the control.
- The control target was cloned from dependency artifacts, then all nine local
  packages were cleaned before rebuilding. Later control artifacts can reuse
  those freshly built control outputs. No live target was cleaned.
- `architecture`: original path-based failure, **11 passed / 3 failed**;
  `architecture-updated`: **14 passed / 0 failed**, with the existing assertions
  reading the new feature owners.
- Final primary LSP probe: all eleven selected production/new-module/test paths
  confirmed clean. An earlier stale missing-module report for newly created
  `io.rs` disappeared after opening it and probing again; the first mixed-server
  probe was inconclusive for seven paths and is not a clean receipt.

Complete Sessions execution predates the final deletion of the two uncalled
methods; final Clippy and Files tests follow that deletion. The original
Workspace abort and Sessions controller failures reproduce before this cleanup;
this pass does not repair those B5 fixtures or certify their intended behavior.

Final preservation verifies the exact raw Git index matches `index.before`.
The original-source control has 942 blobs equal to the staged originals; its only
two overlays are the live `offline-settings.mjs` and `offline-settings.test.mjs`,
held equal across current/control runs. Those independent Pi edits and their
related settings-contract documentation are outside this cleanup's ownership.
The recovery packet includes source archives, failed-name comparison, control
executable hashes, compiler provenance, final source hashes and full logs; it is
not a duplicate of all external dependencies or an exact compiler input graph.

Cargo continues to report upstream future incompatibilities in `block 0.1.6`
and `nix 0.28.0`. Dependency versions and resolution are unchanged. Strict
project Clippy success does not mean those dependency notices disappeared.

## Acceptance limits

The subsequent [continued testing record](./b5-continued-testing.md) covers the
current test revisions, remaining integration/native-width targets and all 330
Workspace test names, while retaining the original suite abort and failures.

Do not record a whole-suite PASS while behavioral failures remain. Keep original
failed commands distinct from focused checks and from the control build. Source
decomposition and warning cleanup do not establish native rendering, provider,
SDK or whole-B5 acceptance. The task remains in progress.
