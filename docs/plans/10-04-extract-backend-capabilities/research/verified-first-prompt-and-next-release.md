# First-prompt acceptance and next exact-release brief

Independent `check-recovered-prompt-eligibility.json` records PASS for the bounded
first-prompt seam and recovered eligibility repair on refactor/backend-capabilities,
HEAD 472d33565dea78274d2b98a61bf62c74c76a27cd. The live executable contract is
[first-prompt delivery](../../../spec/backend/first-prompt-delivery-contract.md).
Exact release, desktop/L3/B3/B4/B5 and full task acceptance remain open.

## Evidence and preserved provenance

The successor writer report `finished-prompt-repair-after-http2.md` and independent
check are under
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/7027102f-efd7-43e7-97e5-b8ea34ad2846/backend-capabilities/`.
The writer's pending-recheck statement is superseded only within this bounded
scope. Both reports remain unchanged. This documentation stage runs no Rust/Cargo
checks and makes no source edits.

Independent complete logs/actual exits: `/tmp/mpi-check/recovered-independent-702`.

| Check | Actual result |
| --- | --- |
| Backend backend::tests | exit0; 68 passed/0 failed/0 ignored/226 filtered |
| Backend sessions:: | exit0; 67/0/0/227 |
| Pi history:: | exit0; 10/0/0/88 |
| API service_semantics | exit0; 14/0/0 |
| Pi selected startup argv and session-file header controls | exit0 each; 1/0/0/97 each; isolated fake subprocesses |
| Backend lib/tests strict Clippy, eight-path scoped rustfmt and whitespace | exit0 |

Direct checks were serial, locked/offline/j1, test threads1, target
`/tmp/mpi-check/target`, with stable TMPDIR/TMP/TEMP. No owners were killed.
Before/after inventories cover 7116 stable byte/mode paths; each inventory SHA256
is dac5daee7aa55deaf057047a6a7d4a09ee7f7b926a05d7cf4f0cf06329eb756b.
The 300 current crate/Cargo paths and broader 6816 cached depfile inputs have
different scopes; the latter includes unrelated targets and is not an exact
compile graph. Documentation-start comparison found zero drift across all 7116.

Repair delta against `/tmp/mpi-check/prompt-eligibility-f9b5/baseline` is five
source paths, 481 additions/3 removals, plus three task artifacts. Patch SHA256:
92908f9d180606042fa75071e4bcb7bbf3dcf5d583f20710ba66c48b6c85ca94.
The earlier seven-path 1420/167 seam delta remains separate historical evidence.

| Path under crates/minipi-backend/src | Accepted SHA256 |
| --- | --- |
| backend.rs | 1b2d389f728d1b02ed29fe640cbdd72f986cb27644757c03b0fb7ec3bf5ff62e |
| backend/prompt.rs | 66b6a39de13258548a1a9b77cb49a26281ece0249f55f40d78697a0b3ecbf6bc |
| backend/tests.rs | 9984173260606d2e3839296e99ff3ff6f81316879730cc6b36e453e1e1c64df7 |
| sessions/service.rs | edad4e39728e26025b87d51ca360bfab9d90c2014f06e121f99f4e5e41f131d4 |
| sessions/service/tests.rs | 920fb4d586c3dcc58658ec49683784a092074c168cef0008a9f0b2ae615b80a0 |

All prior63 backend/prior66 session bodies and assertions remain unchanged.
Independent assertions.log verifies 589 original comparisons and added bodies.
Original49/37/47 and sessions64 retain the documented approved asynchronous
fixture chronology and earlier borrow extraction. Writer full-body/assertion
inventory SHA256 is 2434890257a56326eedddfeec9ca85878cfe79d601557f34d657401958d8adb8;
summary SHA256 is 91e69db92efac33cc199722e02f261179631030bcf520c39396829fc4c09cf97.
Five backend and one service controls were added by this repair.

Original `first-prompt-delivery.md` and `check-first-prompt-delivery.json` under
run91466 remain unchanged, SHA256 respectively
9da5f55ac3932c93b2aef361f54f6f328bf88706ac6b17162c7d1c40ab5c5af7 and
c1459299da29a56929bf68e969519e35d2b97f903860e381c52ddc2748c36282.
The original review remains REWORK despite backend63/sessions66 green receipts.
The two actual pre-fix controls in `/tmp/mpi-check/prompt-eligibility-f9b5`
remain exit101, 0/1/0/289 filtered, with premature send and Delivered. Interrupted
backend-1 remains exit101, 66/1/0/225 filtered. Only the new incidental fixture's
two expectations were corrected from ReadFailed to actual opening-ownership
Rejected; no prior assertion changed. Successor formatting exit1 and all earlier
compile/test/retention-order failures retain their original scope.

Workflow f9b5e16a-22b9-4310-a1c7-991a1922b43e and writer
d5a90d93-3172-441f-9195-b503614df721 terminated with
`Upstream HTTP/2 stream failed`; repaired-first-prompt-eligibility.md was absent.
No independent/docs stage launched in that failed workflow. Preserve metadata,
events, output and partial source in
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/prompt-http2-partial-pzFn0r`.
The successor resumed current bytes without restoring a historical baseline.
Original opening REWORK/red/no-op/capacity/HTTP2 and documentation rejection
`Staged index changed after launch.` remain unchanged, without actor attribution.

Protected staging remains 89 changed paths among 473 entries, tree
78baaab5cd580eafb6e87735ae9596d34a3042fd, text-entry SHA256
35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a.
noStagedFiles=false. Historical 56-path staging is not a restoration target.
Successor broad handoff exit1 detected protected UI-module spec and UI Markdown
drift; scoped headless/dependency/index comparisons remained equal. The independent
PASS accepts its frozen headless inputs, not changed UI or the whole checkout.
No unfiltered backend294 result is claimed.

Documentation-end full-input comparison failed on one additional protected UI
path, `crates/minipi-ui/src/ui/sessions/panel/markdown/tests.rs`: SHA256 changed
from 1b9e4060d862d761b7fd7a6559239c4b73542808cba1bf37a131edb769bbba12
to 7b1fe27cd766988f2a281ada93ed99714ed957da22d2d3bcea521fee42c1950c,
with mode33188 unchanged. The change is preserved and reported to the supervisor.
Scoped follow-up confirms the other 7115 inputs, including leased/headless source
and broader dependency inputs, remain equal. Exact index entries and cached binary
patch remain unchanged. The failed broad comparison is retained as an actual
exit1 diagnostic; these documents grant no UI or whole-checkout acceptance.
An additional final comparison exits1 because the same protected test file changes
again, to 3f03e37ea3a3404c1c870dab0ac0c88787af46ba44ecaa4207e75d2dbd8ed42b.
All other 7115 inputs and staged blobs still match. These are observations of an
active protected path, with no actor attribution or claim of final UI stability.

## Next bounded increment: exact session/workspace release

This is a source-backed proposed continuation brief, with no release implementation
or new source lease granted by this documentation stage. Assign a concrete coupled
Backend/RuntimeService lease before work. Start with backend.rs, backend/session.rs,
backend/tests.rs, sessions/service.rs, sessions/service/tests.rs and
sessions/runtime/host.rs. A private release module may isolate retained completions
and progress; any projection/resource/API expansion needs concrete review first.
Current first-prompt guards and all accepted prerequisite contracts remain protected.

Existing worker signatures in backend/session.rs:

```rust
stop_work(&mut self, lease: RuntimeLease) -> Result<CommandResult, BackendError>
release_session(&mut self, lease: RuntimeLease) -> Result<CommandResult, BackendError>
commit_session_close(&mut self, token: PreparationToken) -> Result<CommandResult, BackendError>
prepare_workspace_release(&mut self, workspace: WorkspaceKey) -> Result<CommandResult, BackendError>
validate_workspace_release(&mut self, token: PreparationToken) -> Result<QueryResult, BackendError>
approve_workspace_release(&mut self, token: PreparationToken, leases: Vec<RuntimeLease>)
    -> Result<CommandResult, BackendError>
commit_workspace_release(&mut self, token: PreparationToken) -> Result<CommandResult, BackendError>
workspace_release_progress(&mut self, token: PreparationToken) -> Result<QueryResult, BackendError>
```

Current source gaps:

- StopWork issues clear_queue then abort immediately. Its comment claims an
  acknowledgement that the implementation never waits for. Clear result text
  has no typed client transfer in this path. Read UI controller/projection.rs
  and tests/stop.rs for correlated clear-before-abort and failed-clear fallback.
- ReleaseSession and attached CommitSessionClose return Released when scheduling
  stop. Actual stop/drain has not completed at that point. RuntimeService
  stop_generation silently returns on foreign generation, poisoned mutex or
  foreign outcome; apply_stop_outcome returns only bool and retries timeout.
  Backend requires retained exact terminal results, honest failures and bounded
  deadline without interpreting disappearance as acknowledgement.
- Workspace preparation captures only attached leases, omitting dormant identity/
  revision approval. Approval compares lease vectors without retained approval
  progress. Commit removes preparation before full preflight, allows earlier
  stop scheduling before a later stale error, and skips a missing generation.
  Progress then returns NotFound; before commit it treats any changed/missing
  lease as released and always reports no failures. None of these establish
  exact terminal release or committed progress.
- Session-close commit consumes its preparation before revalidation, and the
  dormant path validates only generation=None. Capture retained identity and
  revision so close/reopen or source changes cannot satisfy obsolete approval.

Required bounded behavior: retain original request outcomes until actual
acceptance/terminal result; correlate clear acknowledgement before abort and
returned-text transfer, with the existing failed-clear fallback; freeze the
typed returned-text identity/version seam before any client migration. Retain
workspace committed progress after non-cancellable commit, validate every
approval before effects, and report partial teardown honestly after effects.
Only exact-generation terminal stop/drain acknowledgement releases ownership.
Stale, failed, silent-worker and timeout outcomes cannot become Released. Cancel
before commit preserves authority and cannot revive retired prompt/opening tokens.

Use actual Backend commands/queries and queued workers for clear ordering,
unrelated IDs, failure fallback, held stop completion, timeout, poison/no-result,
wrong/replaced generations, natural exit between prepare/commit, dormant
close/reopen and revision invalidation, repeated progress after commit, mixed
partial teardown, observer drop and retained query agreement. Preserve original
backend68/sessions67 bodies and all earlier inventories, plus read-only UI
references `workspace_switch_commit_reports_only_exact_acked_resources` and
`a_stale_stop_result_never_releases_a_replacement_generation`. Capture actual
pre-fix red controls and full source/assertion/index snapshots before repair.
Later checks use direct serial locked/offline/j1 Cargo, test threads1, stable
temporary roots and final-byte fingerprints, followed by independent review.

No UI/API/domain/Pi/persistence/Cargo/resource/settings/session_projection edits,
networking/Tokio/SSH, dependencies, native windows, remote activation,
commit/push/merge/archive or staging are authorized here. Any required seam
outside the assigned lease goes to the integration owner. UI521/18 and workspace
fmt exit1 remain unresolved; native, installed SDK, actual provider and typed
production UI draft-consumer behavior remain unverified.
