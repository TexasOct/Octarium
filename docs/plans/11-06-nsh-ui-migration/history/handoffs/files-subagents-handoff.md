# Files/Subagents: integrated in the current NSH structure

> 状态：**历史**交接。标题中的 current、旧测试暂停及路径只指交接当时；当前入口见 [current-status.md](../../current-status.md)。

## Current scope and owners

The user first requested normal controller integration while the neighboring
agent recovered an accidental deletion and rebuilt UI toward Modern. Only the
client UI candidates were initially reference input. The later instruction was
to operate in the **existing migrated structure**, not restore reference modules
or old App/session trees. The current result follows that instruction.

Production owners:

- `apps/octarium-client/src/nsh/controller/files.rs`: one dedicated read-only
  directory actor consumes the existing acquired `RemoteFiles`, original
  `FilesTreeModel` and `TreeProjectionModel`. It does not acquire another
  workspace/Backend, enumerate the local filesystem or duplicate tree policy.
- `controller/connection.rs`: bounded exact-scope intent admission, actor attach
  on workspace acquisition, projection intake, retained admission diagnostics and
  withdrawal on replacement/failure/stop. File IO cannot block the connection
  event loop or native engine. `Model.files` is the authoritative view; a passive
  recovery mirror copies that same post-error-merge value, not raw actor mail.
- `controller/connection/files_tests.rs`: seven actor controls are in the actor's
  adjacent tests; this connection module supplies three restored admission/
  nonstalling regressions and a fourth passive-mirror fence regression. Test
  workers follow the current `connection/support.rs`, not a recreated old module.
- `model.rs`, `controller/session/subagents.rs`: actual `SessionSnapshot` facts
  become immutable `SessionRow.subagents`. No observer/controller/runtime
  authority is granted by this projection.
- `ui/files/panel.rs`: the current App-mounted Modern pane now reads `Model.files`
  reactively, retaining the existing shell geometry. Scoped/keyed rows update
  their labels and disclosure, show loading/Worker/immediate refusal facts, and
  submit exact expand/collapse/manual Refresh intents. Collapsed directory
  Refresh is disabled. Files are metadata-only, not fake editor/Open actions.
- `ui/subagents/panel.rs`: the current App-mounted Modern pane calls shared
  `inventory_rows`, rather than recursively rendering raw native runs. It follows
  actual `model + selected`, never composition-pinned `current`. Local disclosure
  uses service/session/incarnation, exact observation target and tracked row
  generation. New callbacks work after replacement; old scope/epoch callbacks
  remain fenced. Same-scope revisions retain collapse and vanished keys prune.

Both panes retain the existing Modern widths, titles, visibility and surface
recipes. There is no new layout tree, backend, VT parser, policy owner or editor.
References are historical input only; their old module paths are not production
imports and no further restoration or relocation is required. The current UI
facades are `shell`, `sessions`, `files`, `subagents`, `settings`, `app`, `state`.

## Accepted behavior and evidence stages

1. Files r1 review `cd8ee36b-357d-4dc9-b686-478123413058` accepted the original
   readonly browser candidate after repairing collapsed-root Refresh leaving
   Loading and queue refusal disappearing under later ordinary projections.
   Candidate checks recorded 186 passes, including the earlier 173 controls.
2. Subagents r1 review `ac81f309-ac1e-4594-8d53-9daa878be6b3` accepted the original
   readonly inventory after repairing stale-generation new callbacks and false
   empty claims for omitted/incomplete snapshots. Candidate checks recorded 182
   passes, also including the earlier 173. These counts overlap; do not sum them.
3. Limited integration review `60a90e64-c023-4a4b-843a-f6f5fd352c36` accepted the
   controller/model, migrated tests and exact client UI reference copies. It did
   not approve the independently recovering live UI. Main checks at that stage
   recorded 91 passes; an earlier UI-excluded NONPRODUCTION harness had 88 and
   cannot establish later mirror or current mounted behavior.
4. Current-structure review `9af7f516-b60b-4742-b3f9-ef151a1fb620` accepted seven
   hash-bound production panel/test files. It confirmed real current App mounts,
   unchanged Modern shells, shared behavior reuse, exact callback fences and factual
   absent/complete-empty/omitted-unknown/disconnected/error presentation. No old
   reference tree was restored by this stage.

Current UI regression coverage comprises **one Files and eight Subagents Core
controls**. They mount the actual production inner panel builders: Files checks
reactive labels, errors/loading, exact Refresh, replacement callbacks and refused
old dispatch; Subagents checks selected B versus A, matching/folding/filtering,
same-label exact targets, initial selection, A→B→A, service/incarnation/epoch
replacement, real NodeId/Press, retained collapse, pruning and bounded empty facts.
These complement the ten actor/connection controls and new mirror regression.

## Current validation boundary

Actual current-main scoped checks pass:

```sh
cargo ck -p octarium-client --bin octarium-ui --locked --offline
cargo ckt -p octarium-client --locked --offline
cargo nextest run -p octarium-client --lib --locked --offline \
  -E 'test(nsh::) | test(ipc::preferences::)'
cargo ck -p octarium-client --no-default-features --lib --locked --offline
cargo clippy -p octarium-client --lib --locked --offline -- -D warnings
```

The source-review checkpoint recorded **100 passed / 30 filtered**. Final
closure records **102 passed / 30 filtered**, retaining all 100 names; the two
additional controls were concurrently added by the draft-persistence owner and
are not part of this panel source acceptance. The previous 91 test leaf names
also remain present; two full paths moved from `connection::completion_tests`
to `connection::tests`. This is name continuity, not proof all prior test bodies
are byte-identical, and not a claim the older 173 UI controls survived external
recovery. Shared neutral packages separately recorded 15 Files and 22 Subagents
passes. Owned formatting passes; the normal/build dependency graph has no GPUI.
No full-workspace/performance run was added while broad validation is paused.

Earlier compile failures during recovery, unused-helper harness lint failure,
neighboring `view.clone()` lint failure, intermediate test failures and fixes are
retained as historical evidence, not hidden or reported as current blockers.

Repeated active LSP probes reported four missing modules whose files existed and
six `Scope` field errors while Cargo ck/ckt passed. LSP definition resolution
incorrectly pointed at installed `nsh_core::element::once::Scope`, rather than the
explicit current completion-menu type. All ten exact identities were recorded
as false positives after file hashes, type/source inspection and fresh compiler
checks. No source ignore comments, dummy modules or extra fields were added.
Filtered diagnostic output is not proof the analyzer refreshed its module graph.

Compiler/Core evidence does not establish AppKit keyboard/focus/IME,
accessibility, geometry, real provider/daemon/user-store workflows or full Files/
subagents parity. Editor/save/watch/Git, child inspection/steer/conversation and
terminal remain outside this read-only slice. Current other surfaces (including
composer/AppKit host recovery) retain their own open gates.

## Durable record and cleanup

The completed batch's candidate source, exact baselines/manifests, both initial
REWORK reports, same-owner fixes, independent reviews, current-structure before/
after inputs and command logs are archived in the Git common directory at:

`octarium-cleanup-archives/nsh-surfaces-20261110-034408/`

Its payload manifests and `cleanup-receipt.json` bind SHA-256 verification and
removal of the two completed candidate worktrees, controller verification
worktree and wave temp directory. The incomplete terminal worktree remains
retained outside this batch. Cleanup never resets/stashes/stages the main tree;
external staged work is not claimed absent. This integration performs no commit
or push.
