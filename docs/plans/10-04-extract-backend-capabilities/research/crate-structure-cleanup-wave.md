# All-member internal structure cleanup wave

## Authority and scope

The latest user request is: continue assigning an independent subagent to every
crate for redundant-file and internal-structure cleanup. This wave covers all
17 current workspace members. It continues this existing in-progress task.
Headless members are included for behavior-preserving internal organization;
their policy, wire formats, public contracts and dependency direction remain
protected. Production Desktop wiring remains deferred.

Implementation topology is multi-seam: each package has an independently owned
source boundary. All lanes use `/Users/texas/Workspace/minipi-ui`; the isolation
mechanism is an exclusive serialized write slot in the current checkout.
No worktree is created, consulted, synchronized or removed. Parallel stages are
read-only. Parent integration begins only after the package writers finish.

## Lane board

For every row: read any current owner needed for comparison; write only the
claimed package after its read-only audit and exclusive admission. No child
Cargo/Clippy/test execution, staging, commits, lock edits or task-doc writes.
Parent owns cross-package reference repair, serialized checks and acceptance.
Each owner produces separate audit and actual-cleanup managed artifacts, including
old/new paths, full-body replacement evidence, preserved unique assertions,
dependency edits and the next relevant gate. No-change is valid when justified.

| Lane / exclusive files | Independent decision and anchors | Next parent gate |
| --- | --- | --- |
| `crates/minipi-domain/**` | Neutral identities, projections, persisted models and module facades; preserve field/serde/default/identity behavior. | Domain tests and neutral dependency graph |
| `crates/minipi-api/**` | Typed command/query/snapshot/subscription/error organization; preserve admission and correlation contracts. | API tests and consumer compilation |
| `crates/minipi-pi/**` | Protocol/history/settings/runtime module organization and paired SDK helpers; preserve process/transport behavior and actual fixtures. | Pi/Rust and relevant Node tests |
| `crates/minipi-i18n/**` | Typed messages/catalogue/locale helpers; preserve keys, translations, variables and locale resolution. | i18n catalogue/key tests |
| `crates/minipi-backend/**` | Application/session/file/workspace/persistence implementation wrappers and duplicates; preserve canonical policies and physical lifecycle authority. | Backend tests and headless graph |
| `crates/minipi-syntax/**` | Syntax registry/parser/resource organization; preserve canonical resource bytes, licenses and modes. | Syntax tests/resource parity |
| `crates/minipi-ui/**` | Shared components, theme and UI syntax adapters; require real cross-feature reuse. | Shared tests/architecture |
| `crates/minipi-text-ui/**` | Sole Markdown/plain engines, selection/Copy, caches, leases and geometry tests. | Canonical Text tests |
| `crates/minipi-terminal-ui/**` | Native terminal input/paint/lifecycle/settlement and retained original coordination. | Terminal lifecycle/input tests |
| `crates/minipi-shell-ui/**` | Frame/chrome/geometry/notices; retain meaningful cohesive modules. | Shell tests |
| `crates/minipi-sessions-ui/**` | Session presentation/resource/controller/tests after Text retirement; no restoration of deleted shadow renderers. | Selected session/retained panel tests |
| `crates/minipi-workspace-ui/**` | Nine-file neutral navigation/Dock/registration/placeholder/snapshot surface. | Workspace and snapshot tests |
| `crates/minipi-files-ui/**` | Editor/navigator/surface and mixed original bodies/tests; compare canonical policy adapters before deletion. | Files tests and retained identity controls |
| `crates/minipi-settings-ui/**` | Retained preference state/view and mixed original host coordination; separate unique behavior from replaced pieces. | Settings tests and typed preference consumers |
| `crates/minipi-subagents-ui/**` | Inspector/tree/browser/detail rendering, including newly owned child stream/tests. | Subagents and stream integration tests |
| `crates/minipi-app-ui/**` | Sole production AppView, startup/selected/discovery/terminal/persistence/lifecycle composition. | App tests and feature compilation |
| `apps/minipi-desktop/**` | Concrete Backend/writer/PTY/validation adapters and module wrappers. No forced launcher assembly. | Native adapter targets; qualify known deferred launcher failure |

## Decision and preservation rules

- Inspect actual declared modules and ordinary-named unmounted files, not just
  `original_*`. The preceding Sessions pass removed 24 Text copies and moved the
  child-inspection renderer/tests to Subagents; do not resurrect absent files.
- Prove replacements from complete bodies and assertions. Keep unique behavior
  and tests, or give the parent an exact responsibility-specific move proposal.
  Do not delete unique source because it is undeclared, or rename it to conceal
  incomplete adaptation. Previously approved undeclared preservation remains an
  honest intermediate status when equivalence is not established.
- Simplify wrapper-only layers. Keep substantive cohesive modules, legitimate
  public facades and externally consumed semantic contracts. Repair internal
  imports, visibility, path attributes and embedded/test fixture paths.
- No new `mod.rs`, production `include!`, second AppView, NoOp runtime, reverse
  dependency, generic owner getter, copied schema or artificial consumer.
- Preserve cancellation, deadlines, original resource/Arc identity, physical
  cleanup receipts, command ordering, focus/selection/undo/history/Copy and saved
  wire compatibility. No assertion weakening, ignored tests or version churn.
- Ambiguous ownership, non-mechanical contract changes or missing equivalence
  need a supervisor decision before mutation. The parent can resolve routine
  decisions within the user-approved cleanup scope.

## Entry evidence and sequence

Entry HEAD is `e9843457cb025c9e89810c84e4d2248dd95dac5a`, branch
`feat/file-language-resources`. The observed index, staged/unstaged diffs,
17-member manifest, all903 external lock records and 564 current package files
were captured under `/tmp/minipi-crate-structure-baseline-fjr7ia2g` before this
wave. This is a safety snapshot, not a development checkout or accepted result.
Preserve the observed current staging rather than an older task baseline.

1. Parallel read-only audits by the 17 dedicated owners.
2. Resume each same owner once for its exclusive package write slot, serially.
3. Parent inspects all actual deliveries, repairs cross-package references and
   narrowly synchronizes local lock records if needed, preserving all external
   records and the sole Desktop default.
4. Parent runs serial locked/offline `-j1` checks, strict Clippy and meaningful
   affected tests on stable source, then required independent review. Historical
   full Sessions failures and the deferred Desktop launcher are not waived or
   relabeled by a structural pass.
5. Save the final per-owner disposition and scoped evidence; keep AC-B5 and the
   task in progress until their full acceptance is actually established.
