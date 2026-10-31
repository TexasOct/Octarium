# Codex App Server — verification record

## Current integration status

The sections headed **Initial-slice evidence** below retain their original scope;
their passes do not certify subsequent feature expansion. Current source uses
persistent threads/descriptors and public resume/history hydration, model/reasoning
and rename paths, tool/image normalization and a dedicated bounded approval reply
channel. Desktop now registers Pi and Codex. Backend owns per-project defaults,
immutable session bindings and agent-first model access. See the
[session settings contract](../../spec/sessions/session-settings-contract.md#project-agent-selection-and-immutable-session-ownership).

Latest explicit Codex run: **14 passed, none skipped**, including the installed
read-only persistent-thread smoke with descriptor checks and no model turn.
`actual_backend_accepts_codex_registration_and_normalized_reply_without_pi` now
waits for completed settings/history synchronization, explicitly releases its
exact lease, and verifies a new generation resumes the same descriptor with both
turns retained. The previous five-second automatic-disposal assumption was not
the current application lifetime contract. A temporary trace confirmed that
settlement arrived while attached settings/history were still pending; the
conservative idle seam did not arm. Production lifetime/retirement rules were
not weakened to satisfy the test.

New architecture/selection controls passed: six Backend directory/ownership tests,
creation agent/model isolation, original preference-success/refusal, same-group
new-tab publication without source mutation, and stale source/page rejection.
These use real GPUI components and real Backend ownership where identified;
they are not native Desktop or authenticated provider acceptance.

Default Codex execution remains read-only/never. Workspace-write effective-policy
negotiation, real setting overrides, tool/image/approval interaction acceptance,
real provider turns, host/app restart continuation and native Desktop remain open.
No capability is certified merely because its path or declaration exists.

### Latest agent-boundary and observer validation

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
  unchanged. Logs: `/tmp/minipi-pi-facades-final-*.log` and
  `/tmp/minipi-pi-facades-node-all-installed.log`.

### Prior failure-repair validation (historical batch)

- Final conventional-harness run: **2708 passed, 1 failed, 4 default ignored** in
  212.5 seconds. The sole failure is table cross-cell drag selection, described
  below. `minipi-component`/`minipi-ui-theme` are excluded from this nextest command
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

Repair logs: `/tmp/minipi-repair-final-{workspace-tests,codex-final,fmt,workspace-check,clippy}.log`,
`/tmp/minipi-repair-{excluded-libs,native-controls,docs,added-coverage,public-observer-installed}.log`,
`/tmp/minipi-repair-pi-evidence-required.log` and four
`/tmp/minipi-repair-repeat-*.log` controls. Counts identify individual batches,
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

Local logs: `/tmp/minipi-multiagent-handoff-{fmt,workspace-check,clippy,contracts}.log`,
`/tmp/minipi-multiagent-final-{ui-tests,backend-targets,affected-tests,workspace-tests}.log`,
`/tmp/minipi-multiagent-isolated-failures.log` and
`/tmp/minipi-multiagent-codex-regression.log`. Logs are ephemeral; named
source/test boundaries and the bounded results above are the durable evidence.

## Initial-slice evidence (historical)

### Implemented scope

[`minipi-codex`](../../../crates/codex/README.md) implements the neutral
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
  `codex app-server generate-json-schema --out /tmp/minipi-codex-schema-0.165.0`.
- Official protocol: https://developers.openai.com/codex/app-server/ .
- Public reference: https://github.com/openai/codex/tree/main/codex-rs/app-server .

Generated schemas are local development evidence, not a build dependency or a
claim that upstream main exactly matches the installed executable. No unsupported
ACP mapping, protocol version equality gate or private Codex source hook is used.

### Initial automated evidence (historical)

```sh
cargo ckt -p minipi-codex --offline
cargo nextest run -p minipi-codex --no-fail-fast --locked --offline
cargo nextest run -p minipi-codex --test app_server --run-ignored only \
  -E 'test(installed_codex_initializes_a_read_only_ephemeral_thread)' --locked --offline
cargo nextest run -p minipi-agent-protocol --test architecture --locked --offline
cargo test -p minipi-codex --doc --locked --offline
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

Local logs: `/tmp/minipi-codex-slice1-{check,tests,installed,architecture,fmt,workspace-check,clippy,docs}.log`.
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
