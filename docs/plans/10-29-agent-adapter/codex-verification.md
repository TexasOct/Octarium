# Codex App Server — verification record

## Commit preparation — 2026-11-02

The frozen combined source snapshot passed workspace format-check, all-target
`cargo check` and all-target/all-feature Clippy with `-D warnings`. Workspace
tests were interrupted and are **not green acceptance**. The partial rerun
reported failures in Desktop navigator rename/snapshot retention, repaired-store
writer authority, and UI-app foreign-owner rejection. The known cross-row table
Copy regression remains open; its earlier baseline reproduction is not a pass
for this snapshot. No opt-in installed or real-provider controls were run during
commit preparation. Subsequent changes remove diagnostic-only test printing and
clarify documentation provenance; they do not fix these failures. The records
below remain scoped to their original snapshots, including superseded migration
compile errors, and do not constitute current full-workspace acceptance.

## Current integration status

The adapter now uses opaque native home/thread identity and public native catalog,
resume and history APIs. Backend persists the immutable local agent/session/native
binding; the adapter no longer writes transcript descriptors or projection snapshots.
Older descriptor/cache results below are **historical**, not current persistence
claims.

The current hook/state/settings/policy batch establishes:

- `hook/started` and `hook/completed` have typed independent observations, not raw
  action boundaries or inferred tool outcomes. Exact identities, bounded retention,
  omission notices and unknown/future fallback remain explicit.
- Message/tool/retry/compaction outcomes originate in adapters. Result-owned state
  and payload survive activity updates, and derived execution-code previews retain
  source state through cache refreshes. UI does not infer success, failure or
  interruption from missing output or conversation settlement.
- Default Codex policy requests workspace-write/never/user with network disabled;
  explicit read-only remains available. Returned effective authority is checked.
  Native temporary roots do not imply unrestricted filesystem access.
- Live model/reasoning setters require the correlated native acknowledgement and
  fresh effective selection. Same-value changes require a post-acknowledgement
  public read. Provider, cwd and security authority cannot drift; no hidden turn,
  resume or replacement thread is used.
- The shared usage tooltip uses an aligned latest/cumulative grid and separate
  context occupancy, retaining lowercase `k`/`m` and exact internal counters.
  Painted controls cover both locales, light/dark themes and unknown capacity.

Current scoped validation:

| Batch | Result | Evidence |
| --- | --- | --- |
| Domain, agent-protocol, Pi, Codex, UI-message, UI-sessions, UI-subagents and i18n combined suites | 1191 passed; 4 default installed controls skipped in this batch | `/tmp/octarium-hooks-owned-combined-final.log` |
| Explicit installed Codex 0.165.0 controls, before subsequent independent catalog API edit | 4 passed; 24 unrelated tests filtered | `/tmp/octarium-hook-final-installed2.log` |
| Related-package all-target/all-feature strict Clippy | Passed | `/tmp/octarium-hooks-owned-clippy-final.log` |
| Full conventional workspace suite, earlier snapshot | 2804 passed, 11 failed, 4 default ignored; not a green workspace | `/tmp/octarium-hooks-final-workspace-tests.log` |
| Follow-up for eight of those failures | 8 passed: source-state expectations, observation projection fixtures and corrected native-owner/logging fixtures | `/tmp/octarium-hook-ui-final-fixtures2.log` |
| Focused read-only hook/state/settings/policy review | No concrete introduced bug found in bounded scope | Source review, not runtime acceptance |

The four installed controls check returned read-only/default-write policy, live
model/effort mutation on the same thread, native stream/public resume, and a real
workspace command's canonical/public-history output. They use isolated local
Responses peers, not user credentials or hooks. They do not establish external
provider behavior, real-hook execution or native Desktop interaction.

**Recovery limitation:** public native history does not expose past hook run
outcomes, token-usage notifications or file output seen only in live notifications.
A fresh host does not reconstruct these observations from labels, private rollout
files or guessed identities. It restores the native conversation/tool records
that the public APIs actually return; unavailable observations remain unknown.
Hook context items are distinct from hook lifecycle outcomes. Superseded snapshot
restore algorithms and their restore-only tests were removed; live bounds, native
injection rejection and historical replay controls remain.

Validation is snapshot-scoped: the 1191-test batch and related-package Clippy
completed before the next independent catalog API change. The subsequent installed
rerun, remaining-failure probe and workspace doctests stopped at
`crates/codex/src/catalog.rs:128`: `error[E0063]: missing field binding in initializer
of SavedOpening`. See `/tmp/octarium-hook-owned-installed-final.log`,
`/tmp/octarium-hook-current-other-blockers.log` and
`/tmp/octarium-hook-owned-doctests-final.log`. Those attempts executed no tests and do
not supersede or extend the earlier installed pass. A later readiness check
(`/tmp/octarium-hooks-handoff-readiness.log`) then stopped at
`crates/backend/src/agents.rs:753:31`: `error[E0422]: cannot find struct, variant or
union type SavedSessionBinding in this scope`. The moving migration was still not
buildable at that check; neither error was bypassed or assigned a fabricated binding.

The earlier full-suite failures still requiring native-identity/persistence owner
follow-through are the Desktop capture fixture's obsolete `.codex.jsonl`/SavedFile
opening and the recovery fixture's success expectation for an inactive generation's
writer. The longstanding cross-cell table-copy failure remains separate. The
follow-up eight-test batch does not claim these three passed. Full-workspace strict
Clippy was also interrupted by the independent `SessionId: Ord` test change in
`crates/backend/src/agents/tests/discovery_scope.rs`; related packages passed their
own strict check. Full format-check still reports independent migration files;
owned hook/state/settings/policy files were formatted explicitly without rewriting
those files. A clean current workspace hand-off requires the other writer's
migration to settle, followed by fresh full gates.

## Prior restart/tool/token milestone (historical; superseded storage scope)

All statements and counts until the next historical milestone describe that
source snapshot. In particular, descriptor snapshots, saved usage and live-only
file-output recovery no longer describe the current adapter.

The sections headed **Initial-slice evidence** below retain their original scope;
their passes do not certify subsequent feature expansion. Current source uses
persistent threads/descriptors and public resume/history hydration, model/reasoning
and rename paths, tool/image normalization and a dedicated bounded approval reply
channel. Desktop now registers Pi and Codex. Backend owns per-project defaults,
immutable session bindings and agent-first model access. See the
[session settings contract](../../spec/sessions/session-settings-contract.md#project-agent-selection-and-immutable-session-ownership).

Latest explicit Codex run: **61 passed, none skipped**, including three installed
controls. The installed Codex **0.165.0** tests drive native reasoning and text
through an isolated local Responses peer, check neutral streaming and exact
live-to-canonical reconciliation, stop the original process, resume its native
thread through public history, then send a second turn to the same peer. They also
check native latest/cumulative usage, saved usage after resume, and a newer
observation on the second turn. A separate installed control verifies a real
command's live result, exact canonical output and public-history resume. This
establishes installed protocol translation and process-restart continuation, not
external model quality, authenticated provider behavior or native Desktop parity.
No real credentials or user configuration participate; the local peer is not an
OS network sandbox.

`actual_backend_accepts_codex_registration_and_normalized_reply_without_pi` also
checks live text, canonical thinking, completed tool activity, absolute usage,
reported plan steps and a summary-less canonical compaction before permitting
its deterministic peer to finish. It waits for settings/history synchronization,
explicitly releases its exact lease, and verifies a new generation resumes the
same descriptor with both turns retained. Production lifetime/retirement rules
were not weakened; settlement alone does not authorize disposal.

New architecture/selection controls passed: six Backend directory/ownership tests,
creation agent/model isolation, original preference-success/refusal, same-group
new-tab publication without source mutation, and stale source/page rejection.
These use real GPUI components and real Backend ownership where identified;
they are not native Desktop or authenticated provider acceptance.

Default Codex execution remains read-only/never. Workspace-write effective-policy
negotiation, installed setting overrides, full tool/image/approval interaction,
external provider turns and native whole-app restart/interaction remain open. Active
native-turn rejoin is explicitly refused until authoritative live restoration is
implemented. Common observations described below are implemented, but they do
not imply manual compaction, plan execution, billing estimates or broader request
support. No capability is certified merely because its path or declaration exists.

### Prior restart, tool presentation and token-display validation

- Newly admitted tabs are captured in their original workspace/Dock scope. A weak,
  exact-entity observer captures the eventual native locator, not every token;
  deferred publication revalidates the mounted registration and scope. Restored
  pathless tabs also observe locator arrival without overwriting incomplete
  startup layout. A cold two-owner Desktop-resource regression restores Codex
  messages and drafts after the project default changes to Pi, without starting
  a native process or rewriting its descriptor.
- A deterministic fresh-process regression changes ambient `CODEX_HOME` between
  create and resume. Resume now launches with the captured descriptor home and
  retains native initialization identity checks. The original wrong-home failure
  was reproduced before the fix; no PID-only cleanup or identity bypass was used.
- `octarium-domain::session::tool` owns neutral presentation facts. Pi/Codex own tool
  vocabulary, argument extraction, command facts and typed output. Generic
  `ui-message` owns category-to-layout mapping, not concrete tool lists or native
  JSON codecs. History, live partials and child streams use the same facts.
  Sidecars require exact tool ID/name and a running activity; they cannot start,
  settle or rewrite a completed execution. UI cache identity includes name/kind.
- Pi public partial tool-call records retain their actual ID/name, argument
  fragments and evolving presentation. Unknown/namespaced tools keep conservative
  scalar previews; Pi workflow designation remains source-owned and exact.
  Child history only reconstructs a missing invocation from one exact ID/name
  match; duplicate or conflicting calls refuse reconstruction.
- Codex common tools retain file targets, command input, terminal/error semantics,
  embedded images and distinct nested metadata. Output-only function results do
  not invent a start or join key. File output chunks accumulate independently of
  patch snapshots. Successful completion retains execution output plus the final
  diff; bounded Octarium sidecars reattach on public hydration only to one unchanged
  native thread/turn/item record. Capacity refusal preserves active evidence for
  exact retry. Offline reopening and two public resumes preserve both channels.
- All Pi/Codex token counts in the shared usage UI use lowercase `k`/`m` (including
  latest, cumulative and context capacity); integer counters remain exact. Boundary,
  rounding and `u64::MAX` controls avoid overflow. Unknown capacity/model changes
  retain the information tooltip instead of inventing a context percentage.
- Latest conventional-harness workspace run: **2776 passed, 1 failed, 3 default
  ignored** in 212.8 seconds. All three installed Codex controls passed in the
  explicit **61 passed, none skipped** run. The sole failure is the existing
  cross-cell table Copy assertion (`"ther"` versus `"ther\nalp"`); it remains
  visible, not weakened or ignored. The earlier native-menu timeout did not recur
  in this batch; this is not a claim that every timing sensitivity was repaired.
- Format, workspace all-target compilation and all-feature strict Clippy passed.
  Component/theme libraries passed separately (**40 tests**); all three native
  targets and all four workspace doctests passed. External Cargo.lock entries and both
  staged/unstaged whitespace checks remain unchanged/clean.
- Latest logs: `/tmp/octarium-agent-tool-final-{codex2,fmt2,workspace-check2,clippy2,workspace-tests2,excluded2,native-input2,native-markdown2,native-width2,doctests2}.log`.
  Deterministic red/green logs include `/tmp/octarium-codex-home-{red,green}.log`,
  `/tmp/octarium-codex-file-complete-{red,green}.log` and
  `/tmp/octarium-codex-observed-budget-red.log`. They are ephemeral evidence, not
  persisted user conversation data. No native Desktop/external-provider parity
  claim follows from these bounded controls.

### Prior usage and common-observation validation

- Text, reasoning summary/content and plan deltas become neutral messages. Exact
  native thread/turn/item/projection tuples reconcile canonical entries once;
  interleaved previews and repeated identical items from another turn stay
  distinct. Prose is not duplicated as an additional Source payload.
- Known thread/remote-control/account/MCP lifecycle facts no longer become Unknown
  transcript rows. Warnings are neutral notifications; malformed/future facts
  remain evidence. Native retry/error reasons do not invent attempt counts.
- `thread/tokenUsage/updated` crosses the neutral Domain → Backend → UI route as
  a bounded absolute snapshot, not a chat row or per-event history entry. Latest
  and cumulative input/cache/output/reasoning counts remain separate; they are
  replaced rather than accumulated on replay. Codex context occupancy uses
  `last.totalTokens`; cumulative totals and overlapping subsets are not added.
  Capacity is associated with the effective turn model. Unknown capacity or a
  changed model leaves reported totals available through an information tooltip.
- Saved usage is read-only metadata. Exact native item/turn correspondence and
  the observed boundary gate restored occupancy; stale or historical subscription
  frames cannot regain it. Same-source observation ordering prevents older
  history from rolling newer live snapshots back. Omitted history usage is not
  a clear observation, while an explicit projection reset still clears usage.
- `turn/plan/updated` becomes a bounded, localized read-only plan shelf, separate
  from the transcript. Reported statuses are not auto-completed at turn end.
  Native `contextCompaction` produces an exact-identity live/history row and
  activity even without an exposed summary; no message or summary is fabricated.
  Deprecated `thread/compacted` cannot settle the current operation.
- Command output accumulates rather than replacing earlier chunks. Interrupted
  command/patch/MCP activities retain observed progress, but do not fabricate
  successful or canonical tool receipts. Native nonzero exits, MCP error facts
  and interrupted collaboration stay failures. Images never trigger unrequested
  remote fetches or native-path reads.
- Resume first validates paginated terminal turns, then item history. Duplicate
  buffered lifecycle/deltas do not resurrect hydrated turns. Unfinished tools and
  status-less items without recorded completion evidence are not committed merely
  because their containing turn ended.
- Red/green controls demonstrated the original startup Unknown rows, missing
  reasoning/retry translation, cross-turn false reconciliation, interleaving loss,
  historical replay restart, discarded tool output and unsupported completion
  inference before their fixes. New usage regressions also demonstrated missing
  occupancy, absent-history rollback and stale restoration after an item-less
  turn before their fixes. All **48 Codex tests** now pass, with installed
  controls explicitly enabled. Painted UI tests cover exact usage details,
  unknown-capacity/model-switch fallback and bounded plan geometry. Domain tests
  cover absolute replacement, history ordering and compaction activity handoff.
- That batch's workspace validation: format, all-target compilation and all-feature
  strict Clippy passed. Conventional-harness nextest: **2746 passed, 2 failed,
  2 default ignored** in 208.3 seconds. Both ignored installed Codex controls
  passed in the explicit **48 passed, none skipped** run above. Failures remain:
  the existing cross-cell table Copy assertion (`"ther"` versus `"ther\nalp"`),
  and `navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store`
  timing out while waiting for native-menu persistence. The menu control passed
  one isolated repeat and failed the next; it is unresolved, not counted as a
  pass. Neither assertion was weakened or ignored.
- An earlier affected-package batch exposed a missing i18n fixture argument for
  the new token strings; the strict fixture was extended, and all 21 i18n tests
  then passed. Its unrelated Backend admission `Busy` failure passed three
  isolated repeats and the final workspace run; no admission policy was changed.
- Component/theme libraries passed separately: **40 tests**. All three native
  targets exited successfully, including 384 CoreText single-line checks;
  workspace doctests passed. Those targets are separate because nextest cannot
  enumerate their `harness=false` entrypoints.
- Logs: `/tmp/octarium-codex-usage-final-{codex,fmt,workspace-check,clippy,workspace-tests,excluded-libs,native-input,native-markdown,native-width,doctests}.log`,
  `/tmp/octarium-codex-usage-final-menu-repeat-{1,2}.log` and
  `/tmp/octarium-codex-usage-i18n-binding.log`. Counts describe these batches, not a
  completely green workspace.

### Sources for usage and common observations

- [Official App Server documentation](https://developers.openai.com/codex/app-server/)
  supplies transport/lifecycle rules and recommends version-matched generated
  schemas. The installed **0.165.0** schemas define `ThreadTokenUsage`,
  `TokenUsageBreakdown`, `TurnPlanUpdatedNotification` and `contextCompaction`.
- [Version-matched native protocol source](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/protocol/src/protocol.rs):
  `TokenUsage::tokens_in_context_window` returns `total_tokens` of the latest
  usage; `TokenUsageInfo` keeps that latest observation separate from cumulative
  consumption. Its CLI-specific percentage baseline is not copied into generic
  Octarium UI policy. These sources do not authorize invented monetary costs.

### Prior agent-boundary and observer validation

- Backend/UI production dependency graphs remain concrete-adapter-free. Shared
  message/history/activity values now use domain directly; model catalogs,
  recorded selections and observation metadata use agent-protocol. Pi's root
  runtime forwarding module, command forwarding exports and shared-type public
  re-exports were removed; native wire compatibility decoding remains.
- Affected protocol/Pi/Backend/UI packages: **2002 passed, none skipped**. The new
  Pi architecture guards also passed in the subsequent workspace run.
- Final conventional-harness workspace run: **2710 passed, 1 failed, 1 default
  ignored** in 207.5 seconds. The sole failure remains cross-cell table Copy;
  it was not weakened or ignored. The ignored Codex installed smoke passed in
  the separate **14 passed, none skipped** Codex run. Component/theme libraries,
  three native targets and workspace doctests passed separately. These runs
  used the full working tree, including independent input/text repairs; those
  repairs are not part of the agent-only commit.
- A full-run client editor/fence test exposed opening-worker cleanup contention
  before its semantic assertions. It now uses the existing ordered fixture;
  all version, draft and stale-fence assertions remain, and the held-reader
  asynchronous control stays threaded. All four client-presentation controls
  passed five repeated runs, then the final full workspace batch.
- All Node controls with explicit installed SDK/plugin paths: **94 passed, none
  skipped**. Foreground, detached and nested public-observer scenarios ran
  against the real SDK and unchanged stock plugin with an offline provider.
  They establish independent captures, live-to-canonical public receipts,
  parent settlement with child activity/liveness, and separate runner-close
  proof—not capture-to-execution joins, steering, real-provider turns or native
  Desktop acceptance. The obsolete fork-bound ignored tests/harness were
  deleted rather than counted as passing current capabilities.
- Format, workspace all-target compilation, all-feature strict Clippy and both
  staged/unstaged whitespace checks passed. External lockfile records remained
  unchanged. Logs: `/tmp/octarium-pi-facades-final-*.log` and
  `/tmp/octarium-pi-facades-node-all-installed.log`.

### Prior failure-repair validation (historical batch)

- Final conventional-harness run: **2708 passed, 1 failed, 4 default ignored** in
  212.5 seconds. The sole failure is table cross-cell drag selection, described
  below. `octarium-component`/`octarium-ui-theme` are excluded from this nextest command
  because their `harness=false` native targets cannot be listed by nextest; their
  libraries ran separately: **40 passed**. All three native targets ran through
  Cargo and exited successfully, including 384 CoreText single-line checks.
- The Codex ignored installed control was explicitly run and passed. The three
  Pi evidence-gated ignored controls were explicitly attempted and failed their
  prerequisite: no source-bound wire/control/outlive receipt environment values
  are available. No synthetic receipts or old source bindings were substituted.
  Existing installed stock-Pi public-observer foreground/detached controls also
  ran: **2 passed, none skipped**. They do not replace exact wire/control/outlive
  receipt acceptance.
- Workspace doctests: **4 passed**. The earlier 90-second cutoff was insufficient;
  its last Backend test independently completed successfully in 30.1 seconds.
- Empty bootstrap history confirmation no longer advances an unchanged source
  fence and rejects an unsent Prompt. A deterministic red/green public-owner
  regression and a clearing-existing-history negative control cover the fix.
  Nonempty changes and empty replays clearing old authority remain fenced.
- The held validation/cancellation control uses the existing stepped genuine
  Backend; all original immutable deadline and late-join assertions remain.
  The removal diagnostic control joins its writer and permits a bounded fresh
  scenario only on proven sink loss/incomplete logging shutdown. Those controls
  plus shared-session lifetime passed four repeated runs and the full batch.
- Heading spacing expectations follow locked Base 0.8.1's 0.35em heading gap.
  Single-cell formatted Copy now removes only the known structural terminator,
  preserving selected whitespace, word selection and exact document Source Copy.
  **Cross-cell drag remains red**: the locked Base confines a gesture to its
  anchor cell (`"ther"` instead of `"ther\nalp"`). There is no public disable
  switch. Restoring it requires a separate table-selection/rendering integration
  while preserving current measurement, scrolling, inline formatting and Source
  Copy; no registry patch, dependency upgrade, ignored test or weaker assertion
  was used here.

- Final workspace formatting, all-target compilation and all-feature strict
  Clippy passed. External Cargo.lock records remain unchanged. Temporary debug
  instrumentation was removed.

Repair logs: `/tmp/octarium-repair-final-{workspace-tests,codex-final,fmt,workspace-check,clippy}.log`,
`/tmp/octarium-repair-{excluded-libs,native-controls,docs,added-coverage,public-observer-installed}.log`,
`/tmp/octarium-repair-pi-evidence-required.log` and four
`/tmp/octarium-repair-repeat-*.log` controls. Counts identify individual batches,
not an invented combined complete-workspace pass.

### Multi-agent architecture validation (prior milestone)

| Check | Result |
| --- | --- |
| Workspace format, all-target compile, all-feature strict Clippy | Passed |
| agent-protocol/API unit and integration contracts, including architecture guard | 48 passed |
| Affected Backend ownership/catalog/reservation/preview/capability/dependency tests | 82 passed |
| UI-App, UI-Sessions, i18n and Desktop library tests | 720 passed |
| Codex fixture syntax / tracked diff whitespace | Passed |
| External Cargo.lock registry records | Unchanged |
| Full README workspace runtime command | Incomplete: 90-second safety deadline in Backend history/idle test |

A larger affected-library run was also bounded at 100 seconds: 1239 passed,
three assertion failures and four signal-terminated tests, with 413 not run.
The UI assertion required waiting for the new asynchronous admission and was
corrected without removing the captured-Dock-group assertion. That test and the
two Backend failures passed isolated; concurrent-run failures remain recorded,
not converted into a complete-suite pass.

Local logs: `/tmp/octarium-multiagent-handoff-{fmt,workspace-check,clippy,contracts}.log`,
`/tmp/octarium-multiagent-final-{ui-tests,backend-targets,affected-tests,workspace-tests}.log`,
`/tmp/octarium-multiagent-isolated-failures.log` and
`/tmp/octarium-multiagent-codex-regression.log`. Logs are ephemeral; named
source/test boundaries and the bounded results above are the durable evidence.

## Initial-slice evidence (historical)

### Implemented scope

[`octarium-codex`](../../../crates/codex/README.md) implements the neutral
profile/catalog/factory/runtime ports without a Pi or GPUI dependency. Desktop
composition is unchanged and still selects Pi only. This is not completion of
Codex product integration.

Native stdio starts `codex app-server --listen stdio://`, sends
`initialize`/`initialized`, and creates a fresh read-only ephemeral thread.
Startup validates returned thread identity, effective canonical cwd,
`approvalPolicy:"never"`, and `sandbox.type:"readOnly"`. The adapter never
answers approval requests with accept. Known requests receive typed cancellation
or empty permission grants; unsupported requests are explicitly refused.
No authentication/login/config file is modified by adapter code.

Text Prompt, exact-turn Abort, effective selection, bounded live model list,
command discovery (empty) and observed committed-history reads are supported.
Completed native items cross typed `SessionEvent`/`SessionEntry`; raw evidence
stays with the adapter and does not select generic projections. Thread/turn/item
scope supplies entry identity. The single generic streaming slot is not shared
between concurrent native items. Interrupted partial text is retained as live
evidence, not invented as a committed native history record. Failed turns remain
failed after settlement.

Each accepted request reserves one bounded terminal event slot. Refusal/transport
loss cannot silently drop its receipt. A dedicated readiness-driven worker owns
all writes/protocol state; a separate physical reaper signals actual exit.
Shutdown closes admission, settles outstanding receipts, terminates only the
owned process group when necessary, and retains terminal events for poll.
Startup failures retain unfinished cleanup ownership and block replacement.
Wait errors are not promoted into confirmed process exits. No queue-custody
capability or drain proof is advertised.

### Initial protocol evidence (historical)

- Installed executable: `codex-cli 0.165.0`.
- Exact installed schema generated using
  `codex app-server generate-json-schema --out /tmp/octarium-codex-schema-0.165.0`.
- Official protocol: https://developers.openai.com/codex/app-server/ .
- Public reference: https://github.com/openai/codex/tree/main/codex-rs/app-server .

Generated schemas are local development evidence, not a build dependency or a
claim that upstream main exactly matches the installed executable. No unsupported
ACP mapping, protocol version equality gate or private Codex source hook is used.

### Initial automated evidence (historical)

```sh
cargo ckt -p octarium-codex --offline
cargo nextest run -p octarium-codex --no-fail-fast --locked --offline
cargo nextest run -p octarium-codex --test app_server --run-ignored only \
  -E 'test(installed_codex_initializes_a_read_only_ephemeral_thread)' --locked --offline
cargo nextest run -p octarium-agent-protocol --test architecture --locked --offline
cargo test -p octarium-codex --doc --locked --offline
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

| Check | Result |
| --- | --- |
| Codex default tests | 12 passed, 1 installed control skipped |
| Explicit installed initialize/thread control | 1 passed; no model turn submitted |
| Concrete-adapter production dependency guard | Passed, now excludes both Pi and Codex |
| Scoped test compilation, doctest harness | Passed; no Codex doctest cases |
| Workspace all-target compilation / strict Clippy / formatting | Passed |
| Fixture `.mjs` syntax and `git diff --check` | Passed |
| External Cargo.lock records | Unchanged; only the local Codex package added |

The Backend test constructs actual persistence/workspace admission and
`LocalBackendHost` from `RuntimeDependencies::from_registration`, delivers a
Prompt to a deterministic native subprocess, and asserts the resulting typed
`HistoryMessage`. It does not replace the Backend with a fake or decode Codex
JSON in generic production code. Subprocess controls also cover interruption,
malformed frames, receipt settlement, normal tail/exit, forced stop, unsafe
policy refusal, startup timeout, unresolved-turn Abort and pre-admission input
bounds.

Local logs: `/tmp/octarium-codex-slice1-{check,tests,installed,architecture,fmt,workspace-check,clippy,docs}.log`.
These paths are convenience artifacts; source/tests and the bounded results above
are the durable record. Existing whole-workspace UI/native/Backend test failures
were previously diagnosed and deferred by the user. Those are not repaired or
promoted to passing acceptance by this slice; no fresh complete workspace runtime
test pass is claimed here.

### Initial product gates (historical; superseded by current status above)

1. **Persistent thread/resume and lifecycle continuity.** The current ephemeral
   generation cannot resume after stop, automatic idle retirement, host
   replacement or app restart. Reusing that local session in the same host is
   explicitly refused, not silently replaced with a fresh context. The guard is
   host-local and does not substitute for durable opaque native ownership.
2. **Saved catalog/history policy.** The offline catalog is deliberately empty;
   no native file layout is guessed and unsupported saved sources are refused.
3. **Real provider execution.** The installed smoke initializes and creates a
   thread but submits no model turn. Authentication, real model output, quota,
   tools and network/provider failure remain unverified.
4. **Feature expansion.** Image input, tool lifecycle, reasoning/model setters,
   queues, compaction, subagents and a typed approval channel remain unsupported.
5. **Desktop adoption.** Add explicit captured adapter selection and chosen-agent
   dependency diagnostics only after continuity is solved. No Codex UI/selector
   or startup toggle is delivered here.

At this initial milestone, switching registration alone would have lost the
ephemeral context. Subsequent persistent-resume and agent-directory work changes
that source scope; use the current status above, not this historical gate list.
