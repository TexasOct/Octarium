# UI component foundations and module registration

## Goal

Implement six UI foundations in isolated parallel lanes, register their modules, verify them, and defer production call-site migration until confirmation.

## Requirements

- Implement the six candidates from the source-backed component scan: sidebar tabs / pane headers, icon actions, image tiles, setting triggers, extension-dialog binding, and composer draft binding.
- Register the implementations as private or UI-restricted Rust modules without replacing existing production call sites in this delivery.
- Run independent implementation lanes with exclusive ownership and preserve existing staged and unstaged changes.
- Keep shared widgets independent of feature controllers. Keep Session-specific presentation and binding modules inside the Session panel.
- Validate the new foundations before requesting confirmation for a later unified migration.

## Acceptance Criteria

- [x] All six implementations are present and registered, with useful contracts rather than placeholder modules.
- [x] New tests exercise observable rendering, input, or state-binding behavior through the new contracts.
- [x] Existing production renderers, state fields, callbacks, and lifecycle paths remain unchanged except for module declarations and additive control helpers.
- [x] Focused foundation tests, UI architecture tests, all-target UI compilation, and strict UI Clippy pass, or any inherited blocker is documented with its actual failed receipt.
- [x] Final independent source review has no unresolved in-scope blocking findings.
- [x] Preserve unrelated working files and staged work during this task's mutations. Concurrent owner updates to staging do not block a source-PASS commit under the user's continuation instruction.
- [x] The delivery states that production migration and native visual acceptance remain pending.

## Notes

- The user explicitly authorized implementation and parallel work after reviewing the scan, and requested confirmation before unified replacement.
- This task uses the separate Trellis context `pi-ui-foundations-20261012`; it does not replace the backend task's session state.
- The initial stage excluded commits and staging. The continuation user subsequently authorized a task commit after source PASS and instructed the parent not to block on other concurrent modifications. Dependency upgrades, desktop launch and production migration remain outside this stage.
- Final results: nine zero-exit gates, 35 distinct tests, independent source PASS. The review host's concurrent-index rejection remains recorded separately; it is not relabeled as an accepted host delivery.
- The scoped source-review PASS is produced by native run `75619541-026d-4867-819e-86613fb79af0`. Current source still matches its accepted gate inputs. See `research/acceptance.md` for receipts and the later staging observation.

## Authorized production adoption

The user confirmed the migration gate with “开始替换”. Adopt the six accepted
foundations in their real consumers while preserving feature-owned callbacks,
focus, entity identity, domain payloads and backend admission. The foundation
stage above remains historical acceptance; migration needs its own receipts.

- [x] Files/Subagents headers and tabs use the shared pane recipes.
- [x] Matching icon actions use the shared control and retain caller overrides.
- [x] Information thumbnails and message galleries use cached ImageTile.
- [x] Model/Thinking triggers use the shared focus/Confirm wrapper.
- [x] SessionPanel owns ExtensionBinding and DraftBinding instead of duplicate state.
- [x] Migration regressions, all-target check, architecture, strict Clippy,
  changed-file formatting and independent source review pass within the stated scope.
- [x] Full UI tests execute with raw failure evidence and unchanged original assertions.
- [x] Unrelated working changes and current staging are preserved.
- [ ] The whole UI suite is green: four failures remain in the fixed verification,
  and exact original-implementation controls reproduce each one.

Native appearance and OS accessibility remain separate acceptance. This request
does not require a desktop launch, dependency changes, staging or a commit.

Production adoption has qualified scoped acceptance. The fixed full UI run is
783 passed/4 failed; architecture adds 12 distinct passes. All 25 live owned
files match verified bytes. See research/migration-acceptance.md for original
control failures, copied-build provenance and the independent review cutoff.
