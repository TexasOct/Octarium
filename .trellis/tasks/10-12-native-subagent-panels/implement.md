# Native subagent implementation

## Ordered implementation seams

Execution is direct in the parent session under the user's later instruction prohibiting further development/review subagents. The owner labels below describe source boundaries and historical deliveries; they do not authorize delegation. Keep the task `in_progress` until the outstanding native acceptance is resolved.

1. Protocol owner: add bounded typed version-1 models in domain, decode recognized widget events in Pi, project snapshots/replies through conversation/resource, and add the observational controller admission/command method. Own `minipi-domain/src/session/**`, `minipi-pi/src/**`, minimal backend session routing changes if necessary, and `ui/sessions/controller` inspection facade. Write `research/protocol-handoff.md` with APIs and receipts. Compile/check affected crates and test parsing, retraction, bounds, foreign/late correlation inputs and draft-safe dormant refusal.
2. Surface owner: add `ui/subagents/**` and its module declaration plus typed i18n keys/catalogs. Build a reusable retained Entity with an injected inspection sink, using the protocol handoff. It must compile without new workspace payloads or AppView layout edits. Write `research/surface-handoff.md` documenting constructor, events, availability, locale and host APIs. Add meaningful model/GPUI interaction tests for tree folding/scoped identities, reply correlation, absent/truncated/stale data, Copy and retained state.
3. Integration owner: wire the surface into AppView and shell, Dock adapter, neutral workspace identity/payload/restore, session/workspace cleanup and localized placement controls. Own workspace domain/backend files and UI composition, not the preceding owners' implementations except a clearly documented integration correction. Write `research/integration-handoff.md`. Test restore parity, no-owner pruning, placement transfer, narrow overlay/focus, empty sidebar and close-owner versus close-auxiliary behavior.
4. Whole-change check: read PRD/design and all handoffs, review every task delta against the preserved baseline and current specs, fix task-owned findings only, run affected checks and regression gates serially, then write `research/acceptance.md`. Keep unknown external baseline failures separate.

## Validation

- Use the current manifests and quality specs for exact commands. Expected gates include `cargo check --workspace`, focused domain/Pi/backend tests, i18n contract tests and native GPUI subagent/layout tests.
- Keep command output in logs/artifacts and summarize counts, exit codes and failures. Do not run concurrent Cargo jobs or edit while a build/test is active.
- Probe changed paths with native LSP when available; empty diagnostic cache is not a clean result.
- Preserve the exact Git index; record task file changes and source hashes with the final receipts.
- Native screenshots require an actual app launch/capture; virtual-window tests alone do not establish desktop visual acceptance.

## Completion

All PRD criteria must have explicit evidence or a candid outstanding limitation. Do not mark this task complete or archive it before native placement, lifecycle, empty-state and inspection behavior are verified. No blanket commit of this dirty checkout.
