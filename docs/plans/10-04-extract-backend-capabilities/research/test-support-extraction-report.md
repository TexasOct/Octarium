# Shared test support extraction

Implementation, consumer integration and independent source review are complete.
No extraction-source blocker was identified. After the review's current-source
finding, refreshed check/Clippy and36 consumer tests pass at the new observed
checkpoint. The earlier expanded run remains86 passed/3 failed, retained below.
This does not accept all Sessions tests, Desktop assembly or B5.

## Result

`crates/minipi-test-support` was added after the seventeen-member checkpoint.
Current metadata observes19 members following concurrent `minipi-ui-framework`
registration; Desktop remains the sole default. Its substantive modules are `backend`, `pi`, `performance` and
optional `app`. Sessions/Subagents use it only in dev-dependencies with `ui` and
private cfg(test) crate aliases. Both former local support trees (eight files)
are deleted. There are six new library/manifest files and ten modified existing
product/config/test files; concurrent foreign edits are not this migration.

- `backend::compose` and `compose_with_spawner` retain real RuntimeService,
  FileServiceAdapter, registry, controlled worker, admission and initial-state
  chronology. `ControlledBackend` retains its actual EventHub, shared request
  sequence, queues, outcomes, cancellation and every original helper assertion.
- `pi::session_summary` deduplicates two identical bodies and uses Domain
  directly, preserving every field/default/identity.
- PerformanceCounters/RenderSample retain all seven cells/vectors, Rc ownership,
  Instant sampling and Drop behavior. Their new test-library exports compile
  normally because a dependency does not inherit its consumer's cfg(test).
  Production Sessions fields/imports remain test-gated.
- `app::init_sessions_app` preserves Kit -> settings -> themes -> selection;
  `init_themed_app` preserves Kit -> themes only. Four Sessions callers use the
  renamed initializer. No owner-private probe, production API or policy changed.

[Full token/body comparisons](./test-support-extraction-receipts/fixture-parity.json)
preserve string literals, complete assertions and signatures with explicit
visibility/import/cfg adjustments. The initial comparison's unaccounted canonical
theme alias is retained in `fixture-parity.initial.json`; the verified correction
uses the original root's actual minipi_ui::theme import. No code assertion changed.

## Dependency and compile evidence

[Actual Cargo metadata](./test-support-extraction-receipts/dependency-graph.json)
shows that every original member's normal/build graph excludes support, both
consumers select it only as dev, and Domain/API/Pi/i18n/Backend normal/build/dev
graphs contain no GPUI. Standalone support without default features compiles and
its native normal/build tree also contains no GPUI. Its optional ui feature
selects Shared UI and the existing exact Kit0.7.0 test support. No reverse feature
dependency, external package/version change, copied product policy or new hidden
production feature was added. All903 complete external lock records are equal.
The intended migration delta is three local records (two consumers plus the new
package). The observed final lock also carries Terminal's new Workspace UI dev
edge from concurrent structural work; its exact writer/timing is unestablished.
Preserve that fourth local-record difference rather than rewriting it away.
The post-review observation additionally includes Framework/Workspace records:
the final six differing local records are Sessions, Subagents, test support,
Terminal, Framework and Workspace. Current external-record equality remains903.

Native recorded gates:

| Check | Result and actual limit |
| --- | --- |
| Rustfmt,11 changed Rust files, skip_children | Corrected pass; initial import-order failure retained |
| Post-review rustfmt, same11 changed files | Pass, check-only; no source formatting write |
| Support headless default check/tree | Pass; no GPUI |
| All17 non-Desktop packages, all targets/features check | Pass at its recorded aggregate source fingerprint |
| Same workspace strict Clippy | Pass at that fingerprint |
| Fresh selected3 packages plus their11-crate dependency closure, all targets/features check and strict Clippy | Both pass with full per-file PRE/POST inventories stable |
| Post-review19-member metadata, production exclusions and headless graphs | Pass;903 external records match; two support consumers remain dev-only |
| Post-review selected3 packages/11-crate closure check and strict Clippy | Both pass with exact per-file PRE/POST snapshots stable; these supersede the stale current-source claim, not the historical receipts |
| Active LSP,11 files | No errors; five new files have stale unlinked-file hints, two platform-inactive hints remain; do not claim clean IDE coverage |

The tool exposes no Rust server reload command. Native Cargo actually registers
and compiles the package. No diagnostics setting was disabled to hide hints.

## Test accounting

After review,36 current consumer cases pass: Subagents18+stream2, image tiles5,
setting triggers2, resource observations4, retained-read2 and retained Sessions
integration3. Native discovery again finds the same450 Sessions names. These
cases overlap the earlier expanded run: do not add them into125 unique cases or
use them to clear its three failed cases. No failed case was retried to get green.

Exact pre/post discovery preserves all450 Sessions and18 Subagents case names.
Discovery is not execution. Native execution records89 unique cases:86 passed,
3 failed,0 ignored. Do not add repeated discovery or compile counts to execution.

Passing cases: Subagents18+stream integration2; Sessions resource4, retained
read2, projection7 of9, typed-client9, no-prompt1, typed-read10, image tiles5,
setting triggers2, text layout1, retained commands8, retained integration3;
Shared architecture14. These preserve Copy/focus, request identity, draft and
initialization assertions. No test was deleted, ignored or weakened.

Failures remain native Cargo101 receipts, not passes or waived acceptance:

1. `controller::tests::projection::a_mismatched_get_state_identity_quarantines_and_stops_the_generation`
   fails at projection.rs:713 with canonical Crashed/empty timeline.
2. `controller::tests::projection::identity_mismatch_ignores_already_queued_history_response`
   fails at projection.rs:798 with the same `fake-4` receipt identity.
   These names were already known open gaps before this wave; this wave does not
   provide a fresh before-execution comparison or declare them fixed.
3. `controller::tests::performance::session_performance_fixture` fails at
   tests/fixtures/session_performance_fixture.rs:43, request_poll(), before the
   metrics assertions. The unchanged driver returns `step()>0`, counting executed
   queued jobs rather than directly acknowledging the seeded session rows.
   Pre-migration execution of this case was not captured: its migration causality
   is unestablished. Do not classify it as a confirmed historical failure, retry
   until green or change chronology/assertions to hide it. Its full log is kept.

See the [independent review](./test-support-extraction-receipts/independent-review.md)
and [native receipts](./test-support-extraction-receipts/verification.json) for
exact commands, exits, observed source footprints, complete logs and hashes.

## Concurrent source and preservation limits

Entry is `/tmp/minipi-test-support-before-8vlb8ssh`:564 observed files,17 original
members,903 external records and the actual index observation. Before parent
integration, the component changed only its six new files; every existing entry
file was byte/mode-equal. Parent writes only the admitted migration paths and
task/spec/evidence documents. No staging, index restore, commit or worktree action.

Subsequently observed Files/Settings/Terminal changes exceed formatting against
entry, including original-file removals and new feature modules/tests. Preserve
them; no actor is established here. The first surface normalization proof failed
and the attempted full old-checkpoint reconstruction also failed. These failed
claims remain explicit; no whole current-source acceptance is inferred from them.

Earlier native commands each observed a stable aggregate product fingerprint;
later foreign edits are outside that fingerprint. Fresh check/Clippy validate the
actual migrated11-crate closure with exact per-file stable inventories, rather
than rebinding earlier whole-source receipts. Native test results retain their
recorded input observation. The full old aggregate checkpoint is not reconstructed
from actual beforefiles, so this is not a sealed whole-source acceptance harness.

Independent review then identified further Root/lock and20 Sessions-file changes,
which made those first11-crate receipts stale. That observation remains in the
unmodified review. Parent re-read current19-member metadata and executed separate
post-review check/Clippy, discovery and36 consumer cases with exact stable source
inventories; no foreign source was reverted. This is the final bounded checkpoint,
not verification of the concurrent framework/feature deliveries or future edits.

[Scope observations](./test-support-extraction-receipts/source-scope.json),
[failed narrower drift proof](./test-support-extraction-receipts/format-audit/reconciliation.json)
and the source archive retain exact observed before/after evidence. Current
foreign work and staging remain intact. Desktop wiring, full450 Sessions, OS GUI
and physical shutdown acceptance remain open under the existing task.
