# All-member structure cleanup result

## Outcome

All17 dedicated package audits completed in the primary checkout. Their16
no-cleanup recommendations were accepted without redundant write-only resumes.
The Subagents owner resumed once to consolidate one fully identical helper.
Parent then repaired one stale architecture reference found by current tests.
There are three changed product/test files across two packages, no product-file
additions/deletions or mode changes, and561 of564 entry files remain byte-equal.

The source and native gates below are complete. Independent review found no
blocking source issue in this bounded delta and identified subsequent real
staged-entry changes requiring the preservation qualification below. This record
does not mark AC-B5 or the task complete.

## Per-package disposition

| Package | Actual disposition |
| --- | --- |
| Domain | Preserve neutral identities, projections, persisted values and semantic facades. |
| API | Preserve typed protocol and distinct observation/admission/cancellation contracts. |
| Pi | Preserve runtime facade, process/protocol/history layers and paired Rust/Node resources. |
| i18n | Preserve typed registry, catalogues, formatting and diagnostics. |
| Backend | Preserve policy/authority layers; no complete equivalent deletion was demonstrated. |
| Syntax | Preserve registry/parser/resource boundaries, all resources and licenses. |
| Shared UI | No module cleanup; parent fixes the obsolete architecture-test caller path. |
| Text | Preserve canonical engines, immutable documents, selection/Copy and test instrumentation. |
| Terminal | Preserve input/paint/registry/physical settlement and unique original integration assertions. |
| Shell | Preserve chrome, geometry, notices and retained layout/focus boundaries. |
| Sessions | Preserve typed adapters/composer/stream; unique unmounted status helper remains honestly unmounted. |
| Workspace | Preserve nine substantive neutral navigation/Dock/registration/snapshot files. |
| Files | Preserve six unmounted mixed-original sources; equivalence is not established. |
| Settings | Preserve nine mixed-original host sources/tests pending real adaptation. |
| Subagents | Merge identical local translation helper; keep all modules and assertions. |
| App | Preserve sole AppView and distinct publication/residency/writer/terminal contracts. |
| Desktop | Preserve concrete authority adapters; real launcher assembly remains deferred. |

These are bounded audit dispositions, not an exhaustive proof that all17 members
contain no further redundancy. Several reports explicitly disclose truncated
bulk reads or incomplete large-body comparisons. Those limitations cannot justify
deletion or be relabeled as complete equivalence coverage.

## Actual implementation and reference repair

- `minipi-subagents-ui/src/controls.rs`: keep the original complete
  `copy(MessageId) -> String` body, make it crate-private.
- `minipi-subagents-ui/src/panel.rs`: import that helper explicitly, remove the
  identical helper and unused `I18n` import. Every invocation still reads the
  current component locale, falls back to English and translates with no
  arguments. No public interface, dependency or assertion changed here.
- `minipi-ui/tests/ui_architecture.rs`: the original guard read absent
  `minipi-files-ui/src/original_panel.rs`. That file was already absent at wave
  entry; Files currently exports `FilesSurface`, not a Dock panel. Retarget the
  guard to actual mounted Sessions, Subagents and Terminal panel callers. Keep
  shared-codec host-dependency and obsolete-Workspace-path prohibitions, and
  require real codec calls plus absence of local duplicate encoders. Rename the
  guard from `serves_both_features` to `serves_feature_panels`; all14 architecture
  cases remain. Do not fabricate a FilePanel or restore absent source.

## Native verification

All Cargo runs were serialized, locked, offline and `-j1` in the current project.

| Gate | Result / exact scope |
| --- | --- |
| `cargo check --workspace --exclude minipi-desktop --all-targets --all-features` | Exit0, final source,16 non-Desktop packages. |
| Matching workspace `cargo clippy ... -- -D warnings` | Exit0, final source. |
| Subagents library and `subagent_stream` integration |18+2 passed; zero failures/ignored. |
| Shared library and `ui_architecture` integration, corrected invocation |25+14 passed; zero failures/ignored, exit0. |
| `rustfmt --check --edition 2024` on three changed files | Exit0. |
| Active native LSP on the three changed files | Three clean outcomes, zero diagnostics. |
| Locked/offline metadata |17 members, sole Desktop default preserved. |
| Full external lock-record comparison | All903 unchanged; no lock update needed. |
| Entry-to-final source inventory | Only the three listed files differ; no additions/deletions/mode changes. |
| Git preservation | HEAD and branch match. Raw index equality was observed before independent review; subsequent actual staged-entry changes are separately recorded below. No parent staging/commit/push/worktree action. |

The first Shared invocation exited101: its25 library tests passed and its
architecture suite had13 passes plus the missing-source guard failure. Keep that
receipt; the corrected invocation independently passes25+14. An initial format
attempt also failed on the newly edited array layout; its receipt remains next
to the corrected pass. Do not erase failed observations or sum reruns.

Three source-delta whitespace checks emitted no findings. `git diff --no-index
--check` returns1 for these differing files; raw statuses are retained and are
not rewritten into command exits0. Source differences are expected here.

## Orchestration and durable evidence

Original workflow: `dd54fe33-fc4c-4f87-8359-88ee3837e326`. All17 audits completed,
but its overly strict `AUDIT_READY` report-prefix admission check stopped the
workflow before any package source writer. Parent read every saved report and
verified source/index preservation, then resumed the actual Subagents owner as
`76432993-4e2f-4d69-b791-8d673279121c`. No completed audit was rerun, no alternative
agent CLI used, and no new implementation authority was inferred.

[Durable verification](./crate-structure-cleanup-receipts/verification.json)
records the baseline/current hashes, exact gate commands, native exits and
artifact hashes. The adjacent receipt directory contains17 audit reports, the
actual writer delivery, complete logs, the original failed workflow receipt and
the exact source delta. Gate hash capture is documented as observed source
stability; it is not a claim of a sealed full-source harness.

## Independent review and index reconciliation

The [independent review](./crate-structure-cleanup-receipts/reports/independent-review.1feb37d1.md)
verifies the three-file source delta, all564 file comparisons, archived source
bytes, native gate scopes and all listed artifact hashes. It finds no blocking
source defect, but observes raw index SHA256
`5137986d0e630baf97d0285d90ee77cc7b8455f580bd6c3da40b94314ecab00e`,
different from entry `2803a21a09bc5278273d989e7852e61465f3fd6c9e230255bb8eb296e842141a`.
The earlier equality checks remain earlier observations, not a current guarantee.

Parent preserved both exact indexes and compared their verified SHA-1 checksums,
version2 headers, entries, flags, extensions, NUL stage/flag manifests and cached
patches using read-only Git with scoped index files. Entry counts changed from
1035 to968:183 paths removed,116 added and18 common entries changed semantically.
This is actual staging activity, not a stat/TREE-cache exception. Its actor is
not established. Additional live-index drift was observed during comparison;
endpoint inequality does not establish which action or actor caused it.

See [reconciliation evidence](./crate-structure-cleanup-receipts/index-reconciliation/reconciliation.json).
Preserve the observed current index; do not restore entry bytes or declare the
new staging semantically equivalent. Index activity does not invalidate the
unchanged, independently checked source/test evidence. A subsequent migration
must capture its own actual source and index observations.

## Acceptance limits

No full Sessions suite, native GUI/PTY/shutdown or production Desktop startup
acceptance was added by this wave. The known missing Desktop
`minipi_workspace_ui::app::open_app` entry remains deferred. Unique unmounted
historical tests remain preserved source, not executed coverage. Prior audit
and passing receipts keep their original source-state scope. AC-B5 and the
existing task remain `in_progress`.
