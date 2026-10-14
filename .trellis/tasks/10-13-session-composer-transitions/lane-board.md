# Composer repair lane board

Topology: multi-seam. Attached runtime settings and visible UI draft transitions are independently testable boundaries. Run component writers serially in the existing dirty checkout; no concurrent source or Cargo owner.

| Lane | cwd/ref | Decision and claimed contract | Isolation/authority | Next gate | Durable handoff | Independence |
| --- | --- | --- | --- | --- | --- | --- |
| Backend writer | `/Users/texas/Workspace/minipi-ui`, current `feat/file-language-resources` worktree | Attached settings initialization, backend.rs/private backend modules and Backend tests | Serial shared-checkout owner; before bytes `/tmp/minipi-composer-baseline-hdDUXi`; Backend source only, no git mutation | Settings/first-prompt/session tests | `backend-handoff.md` managed artifact | Owns runtime receipts and confirmed capabilities; does not own editor behavior |
| UI writer | same checkout/ref, after Backend handoff | Visible queue -> idle payload transfer and legacy queue merge; panel, controller, UI session tests | Serial shared-checkout owner; same baseline; UI session source only, no git mutation | Painted input, draft/image/queue tests | `ui-handoff.md` managed artifact | Owns composer binding and restoration; does not own runtime initialization |
| Integration checker | same checkout/ref, after both handoffs | Verify and repair in-scope integration only against baseline and applicable contracts | Serial shared-checkout owner, no git mutation; may fix minor integration/test issues, not redesign either component | Package tests, architecture, compilation, formatting, strict Clippy and diagnostics | `integration-check.md` managed artifact | Owns combined gates after durable component handoffs |
| Independent reviewer | same checkout/ref, after integration handoff | Review all task changes, preserved baseline and actual receipts | Fresh context, read-only source/index; no Cargo mutation unless a cited gap needs a bounded check | PASS/REWORK with at most five cited findings and final receipt verification | `independent-review.md` managed artifact | Required independent acceptance against exact final source |

Cargo artifacts/logs: `/tmp/minipi-composer-validation-3qqGwT/`, shared serial target. Parent owns task/spec documentation and final dispositions. Handoffs do not authorize acceptance; the parent checks receipts and task-only source deltas. Any lifecycle/tool failure preserves the current owner and artifacts and pauses the dependent stages.

Backend ownership refinement: controlled-runtime setup/response helpers in `crates/minipi-backend/src/app/backend_host/binding/tests.rs` are authorized solely to account for automatic attachment reads. No app/retirement production edits, lifecycle timeout increases or semantic assertion weakening. See execution evidence for causal investigation and steering.

UI ownership refinement: private pending-import retargeting and necessary callback lookup in `panel/attachments.rs`, plus its focused tests, belong to the same visible draft transfer. Only current-session non-retained jobs for the exact resource-driven queue -> idle transfer may move to Prompt. Explicit mode switches, retained/admitted preview jobs and sibling slots keep their owner.

UI compile prerequisite: the same sole UI writer may add only the missing `gpui_kit::AppContext as _` import in `ui/subagents/control.rs`, after checking current imports. This is a documented build prerequisite for concurrent subagent-feature inputs, not ownership of that feature. Preserve the already-fixed Agent branches in workspace Dock/restore code.

## Final dispositions

All four lanes completed. Backend recovery `c02dd096-9855-4465-ad7c-a9d30cd5251e` delivered its source-bound555-test component PASS. UI recovery `afd26297-848e-4369-a0d4-bdc05578c561` delivered553 session and12 architecture passes. Integration `982568e9-0f64-48b2-8a8d-fa4a47bbb19e` verified588 distinct current passes and static gates; fresh read-only reviewer `c95281d8-bdd0-46a7-9325-65f3283b8e56` delivered independent scoped PASS with no required source rework. Root workflow `3a87ad44-64cc-4f58-bf9b-454ec21e7f9a` is complete with three completed child entries.

Parent retained terminal reports/native artifacts/session logs and original failure cutoffs at `/tmp/minipi-composer-validation-3qqGwT/final-handoff/`, with89 byte/mode-verified file copies. Final task documentation and evidence qualifications are in [acceptance](./research/acceptance.md). Only the already-authorized anonymous trait import was restored after a preserved live E0599/exit101; the restored-input live compilation passed. Later Agent feature bodies remain outside that source cutoff. No new Cargo owner, source lane, Git mutation or archive was launched.
