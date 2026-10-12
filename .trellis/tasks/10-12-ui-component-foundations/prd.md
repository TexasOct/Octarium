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
