# All-subagent observation implementation plan

## Entry conditions

The user approved implementation in an independent worktree after reviewing the design. This task is `in_progress` on `feature/all-subagent-tracking`. Keep the earlier panel task and its outstanding acceptance separate. The additional HTML styling/motion work applies to the retained native surface and can proceed independently while producer coverage is being verified.

Implementation proceeds directly in the parent session, following the existing instruction against development/review subagents. Research workers do not authorize implementation delegation.

## Ordered stages

### P0. Freeze contracts and producer delivery

- [ ] Acquire a maintained `pi-subagents` source checkout or reviewed version with the proposed observation contract; record exact version/commit and install provenance. Do not mutate the installed package manually.
- [ ] Read the current public contracts, producer tests, local specs and task artifacts completely. Confirm actual modes/runners against the coverage matrix.
- [ ] Read oversized manifest inputs through EOF explicitly. The local context injector caps a file at 32,768 bytes; the protocol and UI guideline files exceed that limit. A validated manifest is not complete read coverage, and no global injection setting is changed for this task.
- [x] Fix owner/epoch/run/child identity, capabilities, bounds, history cursors, detail errors and command encoding. Local public types/constants are now exported; this does not claim an upstream release.
- [ ] Establish independent producer fixtures at the observe/inspect interface for foreground single/parallel/chain, delegation, mixed nesting and detached foreground. Existing private Fleet implementation is evidence, not a consumer contract.
- [ ] Verify source hashes and preserve the staged index/unrelated edits before code work.

### P1. Producer all-run observation

- [ ] Allocate and publish identity before the first meaningful progress on all launch paths.
- [ ] Normalize modes, host steps, runner observations and nested parent association; retain routes for outliving descendants.
- [x] Add capability-advertised read-only observe/inspect methods and coalesced invalidation; keep old RPC/Fleet/async protocols compatible.
- [x] Add bounded canonical detail with explicit attribution/truncation and exact request/target correlation.
- [ ] Record detach without duplicating execution; record resume lineage without rewriting previous attempts.
- [ ] Write and recover the compact observer index using bounded asynchronous single-owner writes; diagnose persistence failure.
- [ ] Pass producer interface tests for every mandatory matrix row and adverse lifecycle case before consumer adoption.

### P2. MiniPi bridge and Pi adapter

- [x] Generalize the existing app-owned extension lease, preserving `--extension` argv placement/lifetime semantics and captured runtime policy. Verify the private app entry and both modules.
- [x] Implement capability discovery, invalidation/refresh, bounded request timeout and exact listener/timer cleanup.
- [x] Inject the bridge with argv values; leave global/project settings unchanged.
- [x] Decode dedicated new snapshot/detail frames in `minipi-pi`; preserve async-v1 and generic unknown fallbacks.
- [ ] Add typed legacy evidence adapters only for documented structured result/update/custom-message fields. Preserve stable foreground index and tool-call identity when present.
- [x] Implement the bounded saved observer reader with exact session ownership and canonical index containment off GPUI. Inline history reads do not open artifact references; full artifact history acceptance remains open.
- [x] Test extension load order, shutdown/replacement, emit/retract batching, malformed/oversize data and old/new feed deduplication.

### P3. Domain and session integration

- [x] Add neutral observation identity/capability/freshness/history types and reducers. Reconcile live/history without inventing terminal state.
- [x] Keep lifetime decisions with the existing authoritative provider; observation counts/history/timers have no retirement authority. Outliving-descendant provider acceptance remains P5 work.
- [x] Extend the current controller's observational facade for new live queries and separate saved detail reads. Preserve startup refusal, drafts and queue semantics.
- [x] Bind request authority to session, runtime generation, epoch, target and request ID; test stale/foreign/replaced owner cases.
- [x] Preserve retained last-known state on exit; invalidate live requests and distinguish detached work from confirmed foreground termination.
- [x] Expose observations through the current owning facade. Do not create a parallel backend/controller runtime authority.

### P4. Retained native surface

- [x] Reuse the existing Dock/sidebar/floating Entity and state transfer.
- [ ] Render all modes/runners and honest freshness/capability labels with typed localized text.
- [ ] Count unique agent executions and preserve same-name siblings, visual folding and nested selection.
- [x] Add bounded inline history loading and task/transcript/output/raw detail states. Copy exact received live source and label incomplete pages; saved raw detail is the serialized artifact entry.
- [ ] Keep closed panels closed across resize; owner removal clears only that owner's views/requests.
- [x] Add meaningful GPUI interaction tests through actual retained selection and inspector paths. The wider placement/focus/desktop acceptance stays open.
- [x] Align row/background ownership, tree geometry and running motion with the copied, unchanged M3 HTML sources; verify actual painted fills and reduced-motion frame scheduling.

### P5. Integration acceptance

- [ ] Execute each mandatory matrix row and the referenced historical fixture; preserve actual producer/live-RPC receipts.
- [ ] Check quiet long tools, busy/idle parents, hidden tabs/panels, paused roots with active descendants, rapid completion and nested terminal ordering.
- [ ] Check disconnect/reload/reopen, unavailable provider/artifacts, caps/omission, history write errors and incompatible capabilities.
- [ ] Re-run affected original native panel acceptance; do not mark its unrelated gates complete.
- [ ] Probe changed Rust paths with active LSP diagnostics when available and run affected checks serially.
- [ ] Record source hashes before/after gates, distinguish writer checks from independent acceptance and preserve baseline failures.

### P6. Current-workspace aggregation

See [the addition's design and source map](research/workspace-agent-window-design.md). The user selected independent MiniPi Dock tabs and clarified the all/named-conversation selector. This stage does not replace P5.

- [ ] Add one explicit current-workspace selector with All conversations / named conversation choices. Do not add All/Subagent/Workflow category tabs.
- [ ] Project live observations from backend-owned session resources and bounded saved observations for dormant catalog entries, without mounting Stream or starting runtimes.
- [ ] Route selection and inspection to the captured owning session, lease and target. Keep expansion/selection/scroll stable while scope or placement changes.
- [ ] Test duplicate names across sessions, old/new feed normalization, intact workflow subtrees, dormant reads, owner removal and workspace-switch races.

### P7. Exact child steering and dedicated agent view

- [x] Dedicated agent views are independent internal MiniPi Dock tabs; the user confirmed this presentation.
- [ ] Add a producer-owned exact-target steering route and separately advertised capability. Resolve one live child callback/inbox atomically; never parse a visual node key in MiniPi or broadcast by run/name.
- [ ] Keep steering separate from read-only observation. Reuse bounded validation/correlation, with duplicate-request protection and explicit queued/delivered/rejected/unknown outcomes.
- [ ] Add an additive typed backend command with owning-session lease/admission/dispatch checks, transport-only Pi bridge and correlated control receipts. Do not send a parent prompt or start a dormant runtime.
- [ ] Retain per-execution agent-view state, bounded attributable transcript reads and independent text drafts. Reuse the reader/editor components without ordinary session model/thinking/launch/queue controls.
- [ ] Enable Send only for a producer-authorized existing child; keep terminal/history/unsupported views readable, with input limitations. Closing a view neither cancels an accepted steer nor stops the child.
- [ ] Verify same-name siblings, workflow/nested targets, supervisor-ask refusal, stale replacement, duplicate clicks, uncertain receipts and child-outlives-parent control/lifetime behavior.
- [ ] Run meaningful focused tests, changed-path diagnostics, required compile/lint gates and actual desktop input/focus/clipboard acceptance. Preserve original full-UI failures until a new full-suite receipt exists.

## Validation commands

Producer commands must come from the acquired checkout's manifest and documented tests; no nonexistent package test command is assumed here. Preserve the selected command, source version, exit code and bounded summary.

Rust commands from the local protocol/quality specs:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo test -p minipi-domain --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-pi --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-backend --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-i18n --lib --locked --offline -j1 -- --test-threads=1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
```

Select focused meaningful test names from actual implemented test targets. Run Cargo serially and do not edit while checks are active. Full workspace regression is warranted when shared session lifetime/projection changes; preserve original failed receipts rather than replacing them with a passing subset.

## Evidence and rollback

Retain producer contract receipts, wire fixtures and saved-session provenance under task research. Desktop screenshots establish native rendering only when captured from the actual app; virtual-window tests establish their own interaction scope.

A missing upgraded producer blocks full-mode acceptance. The old producer remains a compatible limited-coverage fallback. Rolling back the bridge/decoder capability restores that fallback without relaunching agents or changing Pi JSONL. Do not start implementation merely because this plan exists.

## Docked conversation selector refinement

- Combine the selector and placement buttons in the retained browser's toolbar;
  share one spacing step and preserve control reachability in narrow hosts.
- Filter sources and All-scope hydration by active-workspace main Dock tabs,
  including current main-tab placeholders and excluding auxiliary-only owners.
- Update affected virtual fixtures to explicitly mount their main Session tabs;
  exercise exclusion, tab removal/reopening, retained scope and no-runtime reads.
- Run the workspace Subagents and surface tests, UI all-target compilation,
  strict UI lint, scoped formatting and active changed-path LSP diagnostics.
- Record this refinement without closing broader all-run/native acceptance.
