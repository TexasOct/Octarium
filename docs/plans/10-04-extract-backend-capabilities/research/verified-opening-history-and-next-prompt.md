# Opening/history acceptance and next first-prompt brief

Saved opening/history now has independent PASS after the actual workspace
preparation repair, on `refactor/backend-capabilities`, HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd`. The source contract is
[backend saved opening/history](../../../spec/backend/saved-opening-history-contract.md).
This record closes only that bounded increment. Full B2-L/L3/B3/B4/B5 remains open.
The assigned next implementation now follows
[first-prompt admission](./first-prompt-admission-contract.md): retain original
Prompt handles until actual acceptance/failure with the existing API seam.
The public Deferred proposal below is historical and superseded; no API source
lease is assigned. This documentation recovery implements no Rust changes.

## Independent evidence and preserved verdicts

Reports for the repair and PASS are `fix-opening-workspace-preparation.md` and
`recheck-opening-workspace-preparation.json` under
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/89136f0a-407f-4fc3-b65c-92f250b4b740/backend-capabilities/`.
The repair report's pending-independent-review statement is superseded within
this scope by the later PASS. Original reports stay byte-identical.

Fresh independent evidence: `/tmp/mpi-check/opening-recheck-89136/`.

| Check | Complete log / actual exit | Independent result |
| --- | --- | --- |
| cargo test -p minipi-backend --lib backend::tests --locked --offline -j1 -- --test-threads=1 | backend.log / backend.exit | exit 0; 49 passed, 0 failed, 0 ignored, 223 filtered |
| cargo test -p minipi-backend --lib sessions:: --locked --offline -j1 -- --test-threads=1 | sessions.log / sessions.exit | exit 0; 64 passed, 0 failed, 0 ignored, 208 filtered |
| cargo test -p minipi-pi --lib history:: --locked --offline -j1 -- --test-threads=1 | pi-history.log / pi-history.exit | exit 0; 10 passed, 0 failed, 0 ignored, 88 filtered |
| cargo clippy -p minipi-backend --lib --tests --locked --offline -j1 -- -D warnings | clippy.log / clippy.exit | exit 0 |
| Scoped edition-2024 rustfmt, skip_children=true | fmt.log / fmt.exit | exit 0 |
| Five delivered paths diff whitespace | diff-check.log / diff-check.exit | exit 0 |

These direct serial checks used `/tmp/mpi-check/target` with stable TMPDIR/TMP/TEMP
under the evidence directory. This documentation update ran no Cargo or Rust
verification. Before documentation edits, all 308 independent input hashes matched
the live checkout. Independent before.json/after.json each hash to
`91b6af9f1d5b26d517d4e51b691e3a2e1d700033642ecfaca15900f91840cb18`.
The repair writer's separate frozen inventories each hash to
`ece4796281aff7356ff826b580ac396264152553e6d77acbde0078d627379ea8`.
Keep these evidence inventories distinct from the later documentation inputs.
The documentation-end comparison subsequently detected concurrent protected
source/resource and UI-spec changes, including Cargo/domain/Pi/UI and backend
resource paths. They were preserved. The five opening source hashes below still
match; the independent PASS applies to its frozen inputs and does not validate
the later composed checkout. Exact drift is retained in
`/tmp/opening-doc-inputs-before.json` and `/tmp/opening-doc-inputs-after.json`.

Delivered five-path source hashes under `crates/minipi-backend/src/`:

| Path | SHA-256 |
| --- | --- |
| backend.rs | `fd4266d610d69df1d547aac2ef1bb7c103e1a18de43b55aae29b924c959053d3` |
| backend/opening.rs | `95f2309a82d8f5e2340572150132be77cee30e3681d6015afaad09220135aa56` |
| backend/session.rs | `e3d88cb3dadf402e4a2f94b36e0ddafa34d99a333994fc95e10ca52f3c0cdc5e` |
| backend/tests.rs | `2525be7d173f727103b3b8cc99821e8f07725ca0911a8a3c2f92e5f86bc86b5e` |
| sessions/service.rs | `b0eaaec906e719cb357fd66e6b9ccef7668cd98ac07ece0435de8422b0f820ff` |

The three-path repair delta from `opening-workspace-rework-3u0q2m03` is opening.rs
87 additions, session.rs 2 additions and tests.rs 390 additions. Other source,
including service.rs's accepted configured-root/spawner accessors, is preserved.
Independent preservation.json finds all 47 pre-repair bodies byte-identical and
all 329 assertion expressions. original37.json finds all 37 original identities
and 195 assertions: 36 bodies unchanged, one documented startup_selection local
borrow extraction in dormant_choices_preserve_accepted_setter_failure_until_explicit_recovery.
The complete old/current body comparison remains in that receipt. No tests were
weakened or skipped. The original direct-resource preparation control is unchanged.
Independent preservation.json has SHA-256
`ea2112f71d537a41f322b689da0109f07003654616a4fdc0895cc71fa2f8984a`;
original37.json has SHA-256
`e1b193aca17fb140d8271ca20ca3f469db5f2bce0683dd7afd3062f787e98585`.

The original independent `check-opening-after-http2.json` remains exactly REWORK:
"Saved opening/history has substantial production implementation and passes fresh scoped checks, but its workspace-transition guard is disconnected from the actual API preparation path. Read-only review made no Rust or staging edits."
Its backend47/sessions64/Pi-history10 and strict green receipts retain that failed
scope under `/tmp/mpi-check/opening-independent-15374/`. Original report hashes:

- finished-opening-after-http2.md: `bcb71a84a29294a6d14d0d656753d0b8190c8c2946929cb317a522cf19d168b7`.
- check-opening-after-http2.json: `2cc2cfeaefaf7bd150b1d1fb26f20e0cafbd5135539701d6501cb8260ea36325`.

Both originals are under run `15374f03-ea62-4508-a817-a93cc8a40a44`'s
backend-capabilities output and copied in the repair-start recovery snapshot.
The original implementation's noStagedFiles=true field is retained as historical
content; current staging is nonempty and current reporting uses false.

The executed pre-fix actual-admission negative control stays red:
`/tmp/mpi-check/opening-workspace-rework/red.log` and red.exit record exit 101,
0 passed, 1 failed, 0 ignored, 270 filtered at stale-history adoption. The repaired
focused attempts and final checks are separate receipts in that directory.

Preserve earlier provenance without changing verdicts:

- No-op delivery and independent REWORK `check-saved-opening-history.json` in
  run `8c1506c8-ce33-4fbf-816f-f9b730dc7c6e`'s backend-capabilities output.
  Existing backend37/sessions64/history10 checks proved prerequisites only.
- BLOCKED_CAPACITY handoff in run `c8b25136-4030-46d9-bd21-e3a38dbd1692`, also
  saved as saved-opening-fresh-start-tys5kp4y/capacity-handoff.md under recovery.
- HTTP/2 interruption and absent predecessor report in
  opening-http2-partial-cep22b1f under the same recovery parent.
- `/tmp/mpi-check/saved-opening-successor`: attempts 1/2/3/5/7/9 retain exit 101;
  test failures include 35/2, 39/1 and 44/1, alongside compile failures.
  Attempts 4/6/8 retain 40/43/46 passes; final47 retains its original scope.

Recovery parent is `/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/`.
The repair-start opening-workspace-rework-3u0q2m03 snapshot retains 308 inputs,
source/index patches, exact staged entries/tree and original reports/evidence.
At the independent opening review, the 56 staged paths preserved entry SHA-256
`ad8f461ea2e6fd4d1012f9bce0ba8136ab4788c505b0adf73fd32fb057e178a0`
and tree `9e883ba0bd85b4780c0497ec0d5f2f3fc402747e`. That is a historical state.
The subsequent documentation child e46657ce-51aa-4e56-870a-ca68ed306bc0 ended
with exit 1 and automatic acceptance rejected: `Staged index changed after launch.`
The original report recorded intermediate 56-path equality; that evidence does
not establish equality through host finalization. Preserve its report and
`e46657ce-51aa-4e56-870a-ca68ed306bc0_trellis-implement_meta.json` unchanged in
the session's subagent-artifacts directory. No actor attribution follows from
this timing or the rejection.

Current recovery snapshot first-prompt-start-xfidz52m covers 482 files without
capture drift. Its capture.json stagedPaths=473 counts all index entries;
index-update.json corrects stagedChangedPaths=89. Current protected text-entry
SHA-256 is `35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`,
tree `78baaab5cd580eafb6e87735ae9596d34a3042fd`. Later source/staged differences
are preserved. Historical opening PASS remains bound to 308 frozen inputs;
five opening hashes still match, but the new composition is unverified.
No stage/unstage/restore is allowed.

## Next bounded implementation: first-prompt argv and deferred delivery

The paragraphs below preserve the earlier source-backed proposal. The integration
owner's assigned pending-handle contract supersedes its API expansion and future
lease language. Follow first-prompt-admission-contract.md for implementation;
this recovery stage is documentation-only. Exact release remains subsequent.

Current source gaps:

- backend/session.rs::prompt captures startup_selection then immediately calls
  ensure_runtime, without waiting for opening history/catalog or checking actual
  service workspace preparation. Starting and contended attached sends return
  Delivered through deferred_receipt. lease_for fabricates generation 0 when
  no runtime is attached. A runtime-lock Busy before startup currently returns
  an error before the prompt is deferred.
- sessions/service.rs::ensure_runtime retains a start reservation and sends the
  captured RecordedSelection to RuntimeAdapter::start_selected. However,
  tick_startups retries using RecordedSelection::default(), has no opening-read
  guard, and does not flush deferred Busy delivery on every startup tick.
- attach_started_runtime flushes deferred work. flush_deferred_prompt records
  real host acceptance/last_prompt_delivery or terminal feedback, but backend
  lacks a public typed deferred-to-delivered outcome seam for the original API
  request. execute_command currently completes the prompt result immediately.
- SessionRuntimeHost::defer reuses an identical pending version but replaces a
  changed intent in one slot. The future seam must settle every admitted request
  honestly when a pending version is replaced; it cannot orphan an earlier handle.

Proposed exclusive backend lease:
`crates/minipi-backend/src/backend.rs`, `backend/session.rs`, `backend/opening.rs`,
`backend/tests.rs`, `sessions/service.rs` and `sessions/runtime/host.rs`.
Proposed test lease also includes
`crates/minipi-backend/src/sessions/service/tests.rs`; retain the current service
controls and add actual selected-start/delivery outcomes through the existing adapter.
Keep settings resource, Pi/domain/UI/persistence/Cargo/lock/dependencies protected.
Read-only behavioral references are UI controller/runtime.rs, commands.rs,
tests/opening.rs and tests/deferred.rs, plus
`crates/minipi-pi/src/process/supervisor.rs::start_selected` for the separate argv
values. These reference paths are protected from edits.

Proposed typed public seam, requiring integration-owner review before source
edits: `crates/minipi-api/src/commands.rs` adds a distinct deferred receipt/result
carrying actual RequestId, SessionKey and nonzero intent version, without a
RuntimeLease. `DeliveryReceipt` remains reserved for real downstream acceptance
with an actual attached RuntimeLease. `crates/minipi-api/src/queries.rs` and
`requests.rs` should expose a retained prompt-delivery outcome by original request
identity, distinguishing pending admission, delivery and terminal typed failure;
`events.rs` may add its corresponding publication if consumer review requires it.
Choose either a pending command handle until actual delivery or an explicit
Deferred result with separately retained delivery status, then freeze that choice
and all consumers before coding. Never overwrite Completed in the existing
Completion state machine. No raw Pi request ID crosses this public boundary.
API tests live in `crates/minipi-api/tests/service_semantics.rs`; those tests and
any facade export edit in `crates/minipi-api/src/lib.rs` need an explicit expanded lease. This
proposal defines semantic obligations; those new public types are not delivered.

Required behavior and controls:

1. Retain the actual first admitted intent while history/catalog reads run.
   Those reads spend zero supervisor-contention retries and schedule no start.
   Capture separate provider/model/thinking argv once at actual eligible start,
   after settled inputs and explicit choices. Preserve it across lock retries.
2. Reject prepared/closing/reopened/replaced ownership through actual admission.
   Service preparation/cancellation cannot revive retired deferred tokens. Keep
   independent opening tokens and the accepted settings failure/recovery policy.
3. Track original API request, intent version, start token and actual generation.
   On real runtime send acceptance, record one delivery and clear only that
   matching intent. Busy/Starting keeps unsent work; backpressure/disconnect/start
   failure/timeout report typed terminal outcomes. Never replay an accepted prompt.
4. Exercise saved/new sessions, both read orders, default failure and repaired
   recovery, explicit late choice, held lock/retry exhaustion, duplicate/changed
   pending submissions, stale start completion, close/reopen, actual prepare/cancel,
   observer/handle removal, query/event agreement and retained terminal outcomes.
   Assert exact argv values/path/header identity, one actual start and send, zero
   automatic rename/setters, complete unchanged JSONL bytes, no fabricated lease,
   and version guards preventing delivery from clearing later client edits.

Preserve all current backend49 tests and the original37/47 inventories. Preserve
sessions64 and UI reference identities dormant_tabs_select_independently_and_first_prompt_captures_parameters_once,
first_prompt_is_delivered_once_without_automatic_rename and
deferred_delivery_does_not_clear_later_unsubmitted_edits. Do not count source
references as newly executed UI acceptance. Future checks use direct serial
--locked --offline -j1 Cargo, tests --test-threads=1, `/tmp/mpi-check/target`, stable
TMPDIR/TMP/TEMP and fresh complete logs/exits/counts/input and assertion inventories.
Recheck only checkout/target ownership; preserve unrelated worktree owners.

## Residual limits

Exact clear acknowledgement before abort/returned text, generation terminal
stop/drain release and committed workspace progress remain unaccepted. The
opening repair did not change their scheduling/commit policy. Production typed
desktop/L3, feature moves/B3, full metadata/workspace composition/B4 and final
B5 remain open. Full UI521/18 and workspace fmt exit1 remain unresolved. Native,
installed-SDK and actual Pi/provider execution are unverified by these headless
receipts. Accepted preferences, attached settings and dormant selection remain
protected. No remote child, networking/Tokio/SSH, dependency edit, native window,
commit/push/merge/archive or Rust/Cargo rerun belongs to this documentation stage.
