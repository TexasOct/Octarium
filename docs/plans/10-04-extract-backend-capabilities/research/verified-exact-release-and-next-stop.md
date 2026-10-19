# Verified exact release and next StopWork increment

The bounded exact-release implementation has a genuine independent read-only
PASS. This record updates the earlier pending-review status; it preserves every
historical failure and does not close the full task. The executable contract is
in [workspace switching](../../../spec/backend/workspace-switch-contract.md).

## Independent receipts and stable inputs

Writer: `/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/5f08dd1d-35cb-432c-a102-b8182d21f500/backend-capabilities/schema-corrected-exact-release-delivery.md`.
Checker: `/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/5f08dd1d-35cb-432c-a102-b8182d21f500/backend-capabilities/check-schema-recovered-exact-release.json`.
The checker reports `value.verdict = PASS`; it made no repository changes.
Fresh checker logs/exits, assertion comparisons and `scoped-summary.json` are
under `/tmp/mpi-check/exact-release-independent-5f08dd1d`.

| Fresh independent command scope | Exit | Passed / failed / ignored / filtered |
| --- | --- | --- |
| Backend `backend::tests` | 0 | 80 / 0 / 0 / 228 |
| Backend `sessions::` | 0 | 69 / 0 / 0 / 239 |
| API `service_semantics` | 0 | 14 / 0 / 0 / 0 |
| Pi `history::` | 0 | 10 / 0 / 0 / 88 |
| `selected_startup_passes_separate_arguments_before_the_first_prompt` | 0 | 1 / 0 / 0 / 97 |
| `session_file_identity_is_checked_before_spawning_pi` | 0 | 1 / 0 / 0 / 97 |
| Backend lib/tests strict Clippy | 0 | N/A |
| Seven leased Rust files, read-only rustfmt | 0 | N/A |
| Scoped tracked whitespace | 0 | N/A |

These are 175 distinct tests. Cargo ran directly and serially with
`--locked --offline -j1`, sensitive `--test-threads=1`, target
`/tmp/mpi-check/target` and stable TMPDIR/TMP/TEMP in the checker's `tmp` directory.
Concurrent UI Cargo used the checkout default target; assigned-target ownership
was checked and no process was killed. Added-file whitespace used
`git diff --no-index --check /dev/null crates/minipi-backend/src/backend/release.rs`:
exit1 means added-file differences; empty output means zero whitespace diagnostics.

The checker's original five-path whitelist produced actual exit1 for both
`check.mjs fingerprints-before` and `fingerprints-after`, because protected
`panel/transcript.rs` also differed. Those failures remain failed. Its separate
`scoped-proof.mjs` passed with zero leased/headless/dependency differences and
unchanged exact staging. The7303 paths had zero drift between gate snapshots;
the later final recapture changed only protected `panel/rows.rs` and
`panel/transcript.rs`. Six protected historical differences were recorded at
the first checker capture. The writer schema-only recovery's earlier five-path
observation remains scoped to its own capture; it is not a current UI freeze.

All 1171 supplied recovery evidence files remained byte/mode identical. Exact
index entries and cached binary patch were unchanged: 89 staged changed paths,
text-index SHA256 `35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`.
`noStagedFiles=false`. Branch `refactor/backend-capabilities` and HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd` remain the review baseline. Index
preservation is launch policy, never an extra acceptance-report field.

## Documentation validation

Current docs-only checks are separate from inherited Cargo receipts. Actual
commands/logs/exits are under `/tmp/mpi-check/exact-release-docs-5f08dd1d`.
`task.py validate` passed both21-entry manifests, retaining existing injection
size warnings for UI and session-settings specs. The local validator checked42
manifest entries,56 local links, task `in_progress`, branch/HEAD,7303 byte/mode
inputs and exact index/cached patch. It found no out-of-lease headless drift;
only leased documentation and a concurrent protected `ui-module-guidelines.md`
change differed during this docs interval. That spec was preserved. Scoped
tracked whitespace passed. Added-record `git diff --no-index --check` returned1
with no diagnostics, reflecting new-file differences rather than whitespace.
No source/Cargo/test/staging/commit/archive operation occurred.

## Assertions and historical failures

Independent comparisons retain original backend 68 test identities/569 assertions,
65 byte-identical bodies and exactly these approved chronology migrations:

- `clear_queue_stop_work_and_release_use_the_exact_lease`
- `session_close_prepare_cancel_and_commit_are_staged`
- `workspace_release_is_a_two_phase_capture`

Each observes `Pending`, runs the real queued stop worker and pumps before the
preserved terminal assertions. All original sessions 67 bodies/519 assertions
remain unchanged. Twelve backend and two service controls retain recorded hashes.
Historical 49/37/47/64 inventories remain prerequisite evidence. No new skips or
weakened assertions are accepted.

Both report failures remain failed. The original final queued follow-up erased
command evidence (`commandsRun: []`) and was rejected. Recovery
`2088550d-f611-441c-8dd8-420f2c91c948` executed read-only checks but supplied the
unsupported `preserveStagedIndex` report key and was rejected. Its local validator
incorrectly accepted that field; local PASS did not establish runtime compatibility.
The schema-corrected writer's commands establish input/index/report-key checks,
not new Cargo runs. The independent receipts above are separate fresh executions.
Both rejected reports/workflows/run receipts survive in
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/exact-release-rejected-fCn3QV`.

Writer evidence under `/tmp/mpi-check/exact-release-1d880` retains red exit101
0/2 (premature `Released`, unapproved dormant `Applied`) and red exit1010/1
(failed outgoing authority evicted under pressure), subsequent green controls,
compile failures, zero-test argv filter miss, formatting diagnostic and superseded
pass1. Final writer pass2 also had175 scoped passes. The first0/2 red lacks its
own complete compiled-input envelope. An overwritten pass2 after manifest was
explicitly recovered from already observed identical before contents; it is not
a freshly captured historical after file. The7303 cached-depfile inventory is
broader than an exact compile graph. Earlier REWORK/red101/interrupted66/1,
HTTP2/missing reports and docs-index rejection retain their original scope.

## Current ownership and remaining gates

Backend retains actual original completions, request lookup and postcommit
progress/failures. RuntimeService owns exact generation/drain evidence, one stop
and one absolute deadline. Complete attached/dormant capture, retained approval
and capacity preflight precede effects and non-cancellability. Failed/in-flight
outgoing authority survives preparation pressure. Physical stop can finish after
the deadline without changing retained failure. See the contract's signatures,
error matrix, examples and assertion points.

Production typed UI, StopWork/ClearQueue semantic transfer, full backend/task
B2/L3/B3/B4/B5, prior UI521/18 and workspace fmt exit1 remain open. Native windows,
clipboard, installed SDK, actual Pi/provider/network/remote gates remain unverified.
The two Pi controls use isolated fake-process fixtures. Read-only UI tracing of
`workspace_switch_commit_reports_only_exact_acked_resources` and
`a_stale_stop_result_never_releases_a_replacement_generation` is source evidence,
not an executed UI receipt. Legacy lifecycle still synthesizes `Stopped` from
`NotRunning` and retries timed-out stops.

## Proposed next increment: StopWork/ClearQueue

Current source `backend/session.rs::clear_queue(RuntimeLease)` validates the lease,
sends `{"type":"clear_queue"}` and returns `Applied { revision: 0 }` after send.
`stop_work(RuntimeLease)` sends clear then abort immediately and returns the same
result. Its comment claims acknowledgement ordering, but actual code awaits no
clear response. `RuntimeService::send_command` and correlated pending receipts
are the existing private seams to inspect before assigning the next source lease.
No semantic transfer is implemented or accepted by this record.

Propose retaining each original admitted completion and exact lease/generation
through a correlated clear acknowledgement. For StopWork, send abort only after
that valid acknowledgement; distinguish clear rejection/unknown outcome, abort
send failure and abort acknowledgement failure. Clearing or aborting work must
not release the process. Drop/cancel/replacement/deadline behavior must retain
truthful phase and terminal outcomes, without replaying accepted sends.

A following reviewed API/DTO lease must define typed returned queued text with
original order/bytes and request/resource identity. Backend retains that result;
the UI consumes it once into its client-owned composer/draft flow. Do not expose
raw Pi payloads or transfer drafts into backend persistence. Before implementing,
trace actual response fields and prove clear response correlation; this proposal
does not assert a returned-text wire schema absent from reviewed source.

Required production controls: hold clear response and assert no abort; deliver
matching response and assert clear-before-abort; reject foreign IDs/generations;
retain returned text exactly once through observer drop/query; preserve clear and
abort failures separately; test silent/late response, replacement, bounded
capacity and repeated lookup without replay. Changes to API/Pi/dependencies need
a separate concrete lease; none is authorized by this docs increment.

## Proposed subsequent increment: production typed UI

Move runtime scheduling/correlation/stop authority behind Backend, with GPUI
retaining only typed projections, subscriptions, decisions and client drafts.
Use existing release preparation tokens and actual `RequestOutcome`/progress;
remove UI success inference and timeout retry only in a later assigned UI lease.
Snapshot/subscribe handoff and overflow must recover projections without command
replay. Dropping a panel/subscription must preserve Backend-owned effects.

Workspace integration must finish file/session approval and snapshot capture,
revalidate every owner, commit, and observe exact progress before selecting or
mounting the target. Partial teardown retains outgoing selection/controller and
per-resource errors. Native-close persistence keeps its separate finalization
deadline. Prove these through production virtual-window actions and existing
lease/replacement tests, plus subscription drop/overflow, retained returned-text
consumption, dormant start and close/switch cancellation. Native/SDK/provider
acceptance remains separately identified. This record implements none of it.
