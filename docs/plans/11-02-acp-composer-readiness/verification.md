# Local verification checkpoint

Status: **implementation checkpoint, not all-input acceptance**.

This record keeps separate historical and current receipts; counts from different
runs must not be combined. It distinguishes local deterministic protocol/GPUI
evidence from installed-provider and native acceptance. No authenticated provider
request or token-spending control was run for these checkpoints. No native
IME/window acceptance is claimed.

## Commands and results

All Cargo commands used the existing lockfile and dependencies. No SDK upgrade,
`cargo clean`, release build, blanket format write, commit or reset was performed.

| Check | Result | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | PASS, exit 0 | `/tmp/octarium-acp-handoff-fmt.log` |
| `cargo check --workspace --all-targets --locked --offline` | PASS, exit 0 | `/tmp/octarium-acp-handoff-check.log` |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | PASS, exit 0 | `/tmp/octarium-acp-handoff-clippy.log` |
| `git diff --check` | PASS, exit 0 | Final working-tree check |
| Affected seven-package doctests | PASS, exit 0; no runnable examples | `/tmp/octarium-acp-final-doctests.log` |
| `cargo test --workspace --all-targets --locked --offline --no-fail-fast -- --test-threads=1` | FAIL, exit 101 | `/tmp/octarium-acp-final-workspace-all-tests.log` |
| Earlier Agent-switch rerun accepting the supplemental row | Historical PASS only; visual change subsequently rejected | `/tmp/octarium-acp-agent-switch-nextest.log` |
| Restored Agent/context presentation regressions | PASS, 17 tests; 692 skipped | `/tmp/octarium-acp-style-regression-green.log` |

The check/clippy output retains Cargo's future-incompatibility advisory for
`block 0.1.6` and `nix 0.28.0`; it is not a failed `-D warnings` check.
Formatting was applied only after reviewing ownership/unstaged changes, preserving
pre-existing Desktop, terminal and message-presentation work.

The complete no-fail-fast run produced **3,115 passed, 11 failed and 11 ignored**
across 69 libtest result summaries. These are historical counts from that one run,
not a sum of earlier subsets or latest-source acceptance. A subsequent Agent-switch
test accepted the supplemental row by changing its geometry assertion; the user
rejected that presentation. That assertion-only workaround was not an accepted
repair. The original geometry and switching semantics have since been restored
and tested. See the current correction checkpoint below; the workspace is not green.

Temporary logs are local convenience artifacts. The durable result and failure
classification are recorded below; no credentials or provider output are stored.

## Directly relevant full-run receipts

| Package / target group | Result in the complete run |
| --- | --- |
| `octarium-acp`, library and integration targets | 65 passed, 0 failed, 2 installed-provider controls ignored |
| `octarium-backend`, library | 969 passed, 0 failed |
| `octarium-backend`, Git integration | 26 passed, 0 failed |
| `octarium-agent-protocol`, library and architecture | 19 passed, 0 failed |
| `octarium-api`, library and integration | 34 passed, 0 failed |
| `octarium-domain` | 68 passed, 0 failed |
| `octarium-i18n` | 21 passed, 0 failed |
| `octarium-pi`, library and integration | 263 passed, 0 failed |
| `octarium-codex`, library and integration | 115 passed, 0 failed, 9 installed-provider controls ignored |
| `octarium-ui-composer` | 1 passed, 0 failed |
| `octarium-ui-sessions`, library | 585 passed, 3 transcript presentation failures |
| `octarium-ui-sessions`, retained-session integration | 3 passed, 0 failed |

The earlier 12-test presentation run accepted an unrequested Agent supplemental
row and click-open context inspector. The user's visual review rejected those
changes; that result does not establish visual acceptance.

The corrected 17-test run first reproduced three expected failures, then passed
after restoring Agent → Model → Thinking to the original toolbar, restoring the
original ring/Info hover presentation, hiding context with no observed data and
removing the click inspector. Coverage includes reported totals, real occupancy,
unknown-counter honesty, the nine layout controls and the full Agent-switch
original receipt/new-session/same-dock-group/source-draft/persistence assertions.
The complete ACP layout fixture still covers English/Chinese, light/dark,
560/1120 px panes and 16/20 px text. At that historical checkpoint extra options
and Retry still used a supplemental row. The later one-row requirement supersedes
that layout; the current checkpoint covers all settings in one capability-driven
viewport. These are virtual GPUI controls, not native screenshots or OS input
evidence. Protocol, queue, settings and permission behavior was not reverted.

## Full-run failures and disposition

No unrelated production module was changed to obtain a green test run.

| Failure | Exact assertion / observed difference | Disposition |
| --- | --- | --- |
| Desktop `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush` | `apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`: session membership unexpectedly present | Open. Navigation/persistence paths overlap pre-existing work; no direct ACP input path found. No clean-baseline test was run. |
| Desktop `retained_activated_writer_cannot_gain_different_repaired_store_layout_authority` | `apps/octarium-desktop/tests/recovery.rs:176`: `client-state encoding failed: addressed generation is no longer active` | Open. Retained writer versus replaced activation authority; no direct ACP transport path found. Baseline unverified. |
| App `agent_picker_waits_for_original_success_then_opens_same_group_without_rebinding_source` | Agent-right ≤ model-left failed because Agent had been moved to a supplemental row | **Presentation restored and regression PASS**. The earlier assertion-only workaround was rejected; Agent is back on the original row and all switching semantics remain tested. |
| App `production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner` | `crates/ui-app/src/app/tests/selected_controls.rs:3090`: expected `open_agent(...foreign...).is_err()` | Open. Current observed-native versus logical-owner admission boundary differs from this expectation. Ownership must be tested at the authoritative boundary; neither a weakened assertion nor an identity-policy change was made. |
| Session `informational_rows_have_inline_content_without_standalone_title_lines` | `crates/ui-sessions/src/panel/tests/transcript.rs:2702`: unexpected disclosure affordance | Open; see transcript qualification below. |
| Session `raw_unknown_and_long_diagnostics_are_complete_without_disclosure` | `crates/ui-sessions/src/panel/tests/transcript.rs:2992`: unexpected header | Open; see transcript qualification below. |
| Session `tools_and_direct_information_share_icon_and_text_columns` | `crates/ui-sessions/src/panel/tests/transcript.rs:3429`: unexpected slot | Open; see transcript qualification below. |
| Subagents `child_original_tool_envelopes_match_main_session_sections_and_metadata` | `crates/ui-subagents/src/stream/canonical/tests.rs:996`: child lacks main-session `observation_sequence` / `block_sequences` | Open. Child projection and domain ordering overlap pre-existing changes; baseline unverified. |
| Subagents `child_running_partial_matches_normal_session_events_in_both_paths` | `crates/ui-subagents/src/stream/canonical/tests.rs:741`: `start_sequence` 1 versus 3 | Open; no direct ACP input path found, but shared domain ordering is involved. |
| Subagents `observed_tool_progress_uses_main_event_path_without_an_extra_source_section` | `crates/ui-subagents/src/stream/canonical/tests.rs:1030`: `start_sequence` 1 versus 3 | Open; same qualification as the preceding row. |
| Text `table_range_copy_is_only_selected_text_but_select_all_keeps_source` | `crates/ui-text/src/markdown/tests/table_copy.rs:94`: actual `"ther"`, expected `"ther\nalp"` | Open. No text-selection implementation change was made for this ACP work; baseline unverified. |

Transcript qualification: `git diff HEAD` was empty for the failing session
transcript test file and `crates/ui-message/src/{presentation.rs,information.rs}`.
HEAD already maps unknown timeline information to expandable Raw presentation.
This is evidence that those specific source/test paths were not changed here,
**not** a clean-baseline execution or proof of complete change independence.
The initial dirty-path inventory likewise establishes overlap, not historical
failure status, for Desktop/domain/Subagents work.

## Post-review presentation restoration checks

After the user's visual review, Agent was restored to the original row before
Model, and context returned to the original ring/Info hover presentation. The
17-test restored-style regression run passed. Workspace format, check,
all-feature Clippy with `-D warnings` and `git diff --check` also passed again
(`/tmp/octarium-acp-style-workspace-{fmt,check,clippy}.log`).

A subsequent root-README workspace test command stopped early in ACP integration:
`cargo test --workspace --all-targets --locked --offline -- --test-threads=1`
returned exit 101 (`/tmp/octarium-acp-style-workspace-tests.log`). ACP library tests
passed 22/22; backend-registration integration passed five tests, failed two and
ignored one. The failures were `permissions_use_the_exact_live_lease_and_original_reply_completion_without_changing_settings`
with `Busy: inspection runtime lock unavailable`, and
`registered_fifo_keeps_queued_occurrences_out_of_history_and_resumes_only_the_paused_head`
with a setter `Busy` result. No protocol/runtime code was changed for the visual
restoration, and no retries or weakened assertions were added to conceal these
failures. This historical early-stop run does not replace the earlier complete
no-fail-fast result or establish a green workspace. The later permission contention
repair and fresh integration results are recorded below; it does not retroactively
prove the cause of every earlier Busy result.

## Current correction checkpoint — 2026-11-03

The user's corrective requirements are implemented without changing the original
Agent picker or context glyph/hover presentation:

- Agent, Connect/Model, Thinking, additional options and Retry share one toolbar
  viewport. Current session availability supersedes static capability evidence;
  unsupported controls are absent, while temporary busy states retain supported
  controls and their mutation guards. Narrow-width overflow reveals the exact
  focused trigger without resetting ordinary wheel scrolling. The painted layout
  and visibility controls preserve editor identity, drafts and original Agent-switch
  receipt/new-session/same-group behavior.
- One registration-level `AcpHost` owns independent process leaves for fresh local
  sessions. Tests cover different native identities/settings/history, equal wire
  permission tokens and generation numbers, independent queue gates/holds, actual
  Directory registration and Stop of A leaving B usable. Old-session/native resume
  remains refused; stopped leaves release heavy state only after physical join,
  semantic drain and release of custody/holds, retaining a lightweight identity fence.
- Terminal metadata without a Terminal content reference is accepted only within
  an already-known tool and remains tool-local output. Truly unknown tool IDs are
  still refused. This reproduces the installed encoder's compatible event pattern;
  no original failing provider wire trace was captured, so it is not retrospective
  proof of that screenshot's exact event sequence.
- An admitted permission decision now retains its original completion, owner,
  lease and absolute deadline while only the internal poll mutex is contended.
  It is sent at most once after revalidation. A downstream receipt is never retried;
  Ack/unknown outcomes retain no-replay custody until authoritative settlement.
  A settled completed tombstone does not suppress the final idle-settlement origin.
  Deterministic tests cover contention, expiry, close/generation/request invalidation
  and one captured final-settlement batch without requiring another runtime event.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Workspace format check | PASS, exit 0 | `/tmp/octarium-acp-corrections-final-fmt.log` |
| Workspace all-target check, locked/offline | PASS, exit 0 | `/tmp/octarium-acp-corrections-final-check.log` |
| Workspace all-target/all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-acp-corrections-final-clippy.log` |
| Backend nextest, all package tests | PASS, 1,001/1,001 | `/tmp/octarium-acp-corrections-final-backend.log` |
| ACP nextest, all package tests | PASS, 71/71; 2 installed-provider controls ignored | `/tmp/octarium-acp-correction-final-acp.log` |
| UI sessions/composer/app nextest | FAIL, 712 passed / 4 failed / 0 skipped | `/tmp/octarium-acp-corrections-final-ui.log` |
| Five affected-package doctests | PASS, exit 0; no runnable examples | `/tmp/octarium-acp-corrections-final-doctests.log` |
| Root-README serial workspace test command | FAIL, exit 101; early stop described below | `/tmp/octarium-acp-corrections-final-tests.log` |
| Whitespace / active LSP probe | `git diff --check` PASS; 9 changed source paths confirmed clean | Final working-tree check and active probe |

The fresh root-README command passed all ACP targets (71 tests, 2 ignored) and
Backend targets (975 library + 26 integration tests), then stopped in Desktop at
`navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`,
`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`. It did not reach all
later workspace targets and is not a fresh complete no-fail-fast receipt.

The separately completed UI run has only the already recorded App
`production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`
and three Session transcript failures. The Agent-switch regression and the one-row
layout/visibility controls pass. These four failures remain open; neither unrelated
production changes nor weakened assertions were used to obtain a green result.
The remaining historical failure rows above have not been waived or newly certified
as baseline failures. No authenticated provider or native UI acceptance was added.

## GuardianReview verification checkpoint (2026-11-04)

The ACP adapter now recognizes the unnamed `Think` tool whose source identity is
`guardian_assessment:<reviewId>` as `GuardianReview`, with the neutral
`ToolCategory::Review`. Any supplied `reviewId` must match that exact identity;
AIR action-only payloads remain supported. Classification and join identity stay
stable across partial updates. Original ToolStart arguments and the latest
canonical input remain separate source evidence, as for other ACP tools.

Only the explicit source status completes or fails this tool: an `approved`
review verdict is neither successful completion nor permission authority. The
normal tool disclosure retains input/output details. English and Chinese action
summaries now distinguish reviews from reasoning. No message-group boundary
algorithm, Agent selector styling or context-info styling changed in this step.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Domain / ACP / i18n / UI-message nextest | PASS, 271/271; 2 installed-provider controls ignored | `/tmp/octarium-guardian-review-owners-regression.log` |
| Session transcript groups / composer layout / context observation nextest | PASS, 30/30; 561 unrelated tests filtered out | `/tmp/octarium-guardian-review-ui-regression.log` |
| Five affected-package all-target/all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-guardian-review-final-scoped-clippy.log` |
| Five affected-package doctests | PASS, exit 0; no runnable examples | `/tmp/octarium-guardian-review-final-doctests.log` |
| GuardianReview changed-source format / working-tree whitespace | PASS, exit 0 | Targeted `rustfmt --check` and `git diff --check` |
| Workspace format check | FAIL; current terminal-agent / UI-terminal paths outside this change need formatting | `/tmp/octarium-guardian-review-final-fmt.log` |
| Workspace check / Clippy / serial tests | BLOCKED by compilation errors outside this change; no complete fresh workspace test receipt | `/tmp/octarium-guardian-review-final-check.log`, `/tmp/octarium-guardian-review-final-clippy.log`, `/tmp/octarium-guardian-review-final-tests.log` |

The current workspace compilation errors are in
`crates/ui-terminal/src/panel.rs:324` (`WorkspaceTerminalId` has no `Display`)
and `crates/ui-terminal/src/panel.rs:327` (`aria_label` is not in scope).
Those parallel terminal changes were not rewritten as part of GuardianReview.
Earlier workspace failures and the real-provider/native acceptance gates below
remain open; the focused green checks do not replace those receipts.

## Historical-session verification checkpoint (2026-11-04)

Historical ACP discovery now uses a bounded initialize/list-only process. Opening
an entry stays dormant: explicit Connect takes the normal execution reservation
before loading its exact native session and adopting correlated history. Loading
never falls back to session/new or replays an accepted prompt. The native locator
captures workspace and process/storage authority; the executable and physical
CODEX_HOME are pinned. Re-attachment preserves the native identity and stable
history IDs while advancing the runtime generation.

Replay is bounded separately from the ordinary live event queue. It retains
chronology, source evidence, explicit tool states and absolute usage. Imported
continuation and exact retained-entry replacements survive bootstrap races, stale
reads and final updates delivered before physical exit. Internal poll-mutex
contention defers only known-unsent settings reads under their original
lease/context/deadline; accepted reads and adapter refusals are not retried.
No Agent selector, context-info or other UI styling changed in this checkpoint.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Full ACP nextest | PASS, 86/86; 2 installed-provider controls ignored | `/tmp/octarium-history-ready-octarium-acp.log` |
| Full Domain nextest | PASS, 71/71 | `/tmp/octarium-history-ready-octarium-domain.log` |
| Full Backend nextest | PASS, 1,006/1,006 | `/tmp/octarium-history-ready-octarium-backend.log` |
| Focused boundary controls | PASS, 16 tests; included in the owner totals above | `/tmp/octarium-history-final-boundary-domain.log`, `/tmp/octarium-history-final-boundary-backend.log`, `/tmp/octarium-history-final-boundary-acp.log` |
| Workspace format / check / all-target all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-history-final-fmt.log`, `/tmp/octarium-history-final-check.log`, `/tmp/octarium-history-final-clippy.log` |
| Four affected-package doctests / working-tree whitespace | PASS, exit 0; no runnable doctests | `/tmp/octarium-history-final-doctests.log`, `/tmp/octarium-history-final-whitespace.log` |
| Active LSP probe | No diagnostics across 16 paths; 10 confirmed clean, 6 unconfirmed | Final active changed-source probe; not a claim that all paths were confirmed clean |
| Root-README serial workspace test command | FAIL, exit 101; early stop in the file watcher control below | `/tmp/octarium-history-final-tests.log` |

The fresh serial workspace command passed all ACP targets (86 tests, 2 ignored),
Agent Protocol and API targets, then stopped in the Backend library with 979
passed and one failure:
`files::watch::tests::scoped::ordinary_file_replacement_does_not_invalidate_unrelated_expanded_branches`,
`crates/backend/src/files/watch/tests.rs:17`, `native structure event not delivered`.
This was not reproduced or diagnosed as part of the historical-session work; it
is not waived as a baseline failure. The completed nextest Backend receipt above
is a separate run, not a substitute for a green serial workspace receipt. Later
workspace targets were not reached, and previous unrelated failures remain open.

The historical integration controls use the deterministic SDK peer through the
real registered Directory/ReservedRuntime/Backend path. They prove paginated
read-only discovery, opening without activation, replay larger than the ordinary
channel, exact native re-attachment, stable IDs and final replacement retention.
They do not establish compatibility with an authenticated installed provider or
native Desktop/IME acceptance. No token-spending provider controls were run.

## First-input automatic connection checkpoint (2026-11-04)

Disconnected ACP input now owns connection, settings/history bootstrap and the
single original delivery. Connect remains an optional explicit action; opening a
saved tab still does not activate it. Historical first input loads the exact
native conversation without falling back to a new session. Session-discovered
startup does not replay cached model/thinking choices as launch arguments or
setters. Images may be staged while disconnected, but negotiated support and
serialized limits remain mandatory before wire admission. Enter/click controls
retain the exact draft and ordered image payload on refusal and clear them only
on accepted submission. Agent/context presentation was not changed.

The source-fence exception is one-shot and restricted to this original bootstrap:
exact generation/context, the owned accepted history receipt/cursor, unchanged
captured sources and producer-labelled continuation of Load-seeded entries. The
producer permanently closes this authority on its first accepted history read or
input. Unrelated history edits, Full replacements, stale contexts/generations and
unsent replacements cannot acquire or renew it. No accepted prompt is retried.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Full ACP nextest | PASS, 90/90; 2 installed-provider controls ignored | `/tmp/octarium-autoconnect-owner-octarium-acp.log` |
| Backend library nextest | PASS, 985/985; 2 skipped | `/tmp/octarium-autoconnect-owner-octarium-backend.log` |
| Five registered first-input controls | PASS; fresh/historical/cached-selection/image paths | `/tmp/octarium-autoconnect-first-acp.log` |
| Backend source-fence / producer-frontier controls | PASS, 4 and 1 tests respectively; subsets, not additional owner totals | `/tmp/octarium-autoconnect-boundaries-backend.log`, `/tmp/octarium-autoconnect-producer.log` |
| UI input/refusal/policy controls | PASS, 3 tests; exact Enter/click payload and draft ownership | `/tmp/octarium-autoconnect-boundaries-ui.log` |
| Controller cursor recovery under actual mutex contention | PASS; pending without effect, then one full read and unchanged cursor/draft | `/tmp/octarium-autoconnect-cursor-recovery.log` |
| Latest UI sessions library nextest | FAIL, 585 passed / 3 transcript failures / 0 skipped | `/tmp/octarium-autoconnect-final-ui-owner.log` |
| Workspace all-target check / all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-autoconnect-handoff-check.log`, `/tmp/octarium-autoconnect-handoff-clippy.log` |
| Affected-source formatting / working-tree whitespace | PASS | `/tmp/octarium-autoconnect-owned-fmt.log`, final `git diff --check` |
| Workspace formatting | FAIL; parallel Backend terminal/wait tests and UI-terminal glyph paths need formatting | `/tmp/octarium-autoconnect-final-fmt.log` |
| Four affected-package doctests | PASS, exit 0; no runnable examples | `/tmp/octarium-autoconnect-final-doctests.log` |
| Active LSP probe | All 12 requested changed paths confirmed clean, no diagnostics | Final changed-source probe |
| Root-README serial workspace tests | FAIL, exit 101; early stop in Desktop navigation below | `/tmp/octarium-autoconnect-final-tests.log` |

The completed serial workspace run passed ACP (90 tests, 2 ignored), Agent
Protocol/API and Backend (989 library tests, 1 ignored; 31 integration tests),
then stopped in Desktop with 26 passed and two navigation failures:

- `navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store`,
  `apps/octarium-desktop/src/app/startup/navigation/tests/native_menu_controls.rs:373`:
  `native menu persistence did not settle`.
- `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`,
  `apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`: the workspace
  unexpectedly still contains the renamed session ID.

The separate latest UI library run retains the three transcript presentation
failures already listed above. The contended full-history recovery test now
checks the retained unsent-read contract, including zero effects while locked,
exactly one full read after release and settled cursor/draft preservation; it no
longer expects mutex contention to become an immediate terminal Busy failure.
Parallel source changes mean counts from different runs are not combined. No
unrelated navigation, terminal or transcript implementation was rewritten to
obtain green results. The workspace is not green, and authenticated-provider and
native Desktop/IME acceptance remain open.

## Thinking-menu hover descriptions checkpoint (2026-11-04)

Thinking choices now keep one label line. Advertised descriptions appear only in
hover tooltips, without reserving inline supporting-text space; absent, empty and
whitespace-only descriptions produce no tooltip. Model and additional-option
inline details remain unchanged. Hover does not apply a setting, consume a draft
or alter the original fenced selection and focus-return behavior. Agent and
context-info presentation are unchanged.

The painted regression first reproduced the unwanted 50 px description row,
then verified single-line rows at 16/20 rem across absent, blank, nonempty and
mixed descriptions. It checks tooltip appearance after hover and removal on
leave, exact description text, zero setting effects while hovering, and the
original selection receipt, draft and input focus after clicking.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Shared component library nextest | PASS, 24/24 | `/tmp/octarium-thinking-hover-component-regression.log` |
| Session settings and composer layout nextest | PASS, 32/32; 557 unrelated tests filtered | `/tmp/octarium-thinking-hover-settings-regression.log` |
| Workspace format / check / all-target all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-thinking-hover-final-fmt.log`, `/tmp/octarium-thinking-hover-final-check.log`, `/tmp/octarium-thinking-hover-final-clippy.log` |
| Working-tree whitespace / active changed-source LSP | PASS; all three Rust paths confirmed clean | `git diff --check` and final active probe |
| Root-README serial workspace tests | FAIL, exit 101; stopped in ACP integration below | `/tmp/octarium-thinking-hover-final-tests.log` |

The serial command passed 33 ACP library tests, then stopped with 12 passed,
one failed and one ignored in `backend_registration`. The failed control is
`additional_session_options_are_live_fenced_mutations_not_offline_preferences`,
`crates/acp/tests/backend_registration.rs:620`: the original settings mutation
outcome did not match `RequestPoll::Ready(Ok(CommandResult::Applied { .. }))`.
The assertion does not print its actual outcome; its cause was not diagnosed or
waived in this presentation-only change. Later workspace targets were not
reached. The focused green receipts do not make the workspace green or close
previous provider/native acceptance gates.

## Thinking/action-chain and lifetime-capacity correction (2026-11-05)

The two screenshot paths now have separate source-owned fixes. ACP message and
thought chunks leave per-message state unspecified; interleaving or tool results
do not manufacture Running or completion. The exact prompt terminal retires all
producer previews and supplies their outcomes. Action-chain grouping distinguishes
truly hidden records from completion-ordered index gaps already represented by
visible rows, in either source direction. Real hidden records, prose and user
boundaries remain boundaries. Agent and context-info styling is unchanged.

The `acp_history_capacity` screenshot exposed cumulative session-history limits,
not a reason to retry the prompt or discard old messages. Startup replay, retained
history, cold tools and cold message accumulators now use owner-private temporary
SQLite storage with a 1 MiB page cache per store. The old session-lifetime count
and aggregate-history limits are gone; the 1 MiB notification and 8 MiB individual
message/tool limits remain. Explicit full-history and public vector results may
allocate their requested result, so this is not a constant-memory whole-app claim.

Production completion drains one message at a time, keeping at most three pending
projected events and publishing the original source receipt after terminal facts.
A corrupt cold record does not erase other readable records. A retained-history
storage fault reports once, stops the source and drains original terminal custody;
a later readable store cannot return successful incomplete history. No prompt
replay, new-session fallback or timeout-based thought completion was added.

| Fresh check | Result | Evidence |
| --- | --- | --- |
| Focused screenshot/capacity controls | PASS, 15/15; 196 unrelated controls filtered | `/tmp/octarium-capacity-focused-final.log` |
| ACP library | PASS, 39/39 | `/tmp/octarium-capacity-step-unit.log` and `/tmp/octarium-capacity-final-tests.log` |
| Full ACP/message-owner nextest before final reverse-gap control | PASS, 208/208; 2 provider controls skipped | `/tmp/octarium-capacity-final-owners.log` |
| Full ACP/message-owner rerun after the setter-contention fix | PASS, 209/209; 2 provider controls skipped | `/tmp/octarium-setter-retry-owners.log` |
| Deterministic held-runtime-lock setter control | PASS, 1/1 | `/tmp/octarium-setter-retry-test.log` |
| Workspace check / all-target all-feature Clippy, `-D warnings` | PASS, exit 0 | `/tmp/octarium-setter-retry-check.log`, `/tmp/octarium-setter-retry-clippy.log` |
| Affected-package doctests | PASS, exit 0; no runnable doctests | `/tmp/octarium-capacity-final-doctests.log` |
| Active changed-source LSP | No diagnostics; 13/13 confirmed clean, then final five changed paths clean | Active final probes |
| Whitespace / workspace formatting | PASS; `git diff --check` and `cargo fmt --all -- --check` | `/tmp/octarium-setter-retry-whitespace.log`; final format check |
| Root-README serial workspace tests | FAIL, exit 101; advanced through ACP settings, stopped at the native child-history notification below | `/tmp/octarium-setter-retry-final-tests.log` |

Large-session coverage includes 4,402 loaded entries crossing the old notification,
byte and retained-entry limits, full and exact-cursor reads without loss, 600
thought messages, 1,100 tool identities and a late update to the first tool. A
2,100-message completion verifies bounded pending events and terminal/source
ordering. Fault controls preserve readable cold content, retire every exact
preview once and reject later history reads after retention failure.

The earlier owner and serial runs failed
`explicit_connection_discovers_settings_without_prompt_and_fences_each_real_mutation`
at `crates/acp/tests/backend_registration.rs:533`, with
`thinking outcome: Ready(Err(BackendError { code: Busy, ... detail: "Busy", ... }))`,
and the original option mutation in
`additional_session_options_are_live_fenced_mutations_not_offline_preferences`
at `crates/acp/tests/backend_registration.rs:616` with the same Busy result.
The cause was `CommandAttemptError::MutexWouldBlock` from
`RuntimeService::try_send_command` in `crates/sessions/src/service.rs`:
the fenced setter surfaced ordinary `ExecutionFeedback::Busy` while the runtime
pump held its short lock turn. `RuntimeService::send_settings_setter` now retries
only that pre-effect lock contention for at most 250 ms; it never retries an agent
refusal or a command with a receipt. The deterministic control in
`crates/sessions/src/service/tests/controller_polling.rs` holds the runtime
lock for 20 ms and proves the setter cannot bypass it but also cannot fail merely
from the turn. Both former failing real controls then passed 20/20 and 12/12 in
isolation, and the full ACP/message-owner suite passed 209/209 with two provider
controls skipped. No production assertion was weakened and no prompt is replayed.

The serial workspace run now advanced through the ACP library and integration
packages, then reached `crates/backend/src/backend/child_history/watch/tests.rs:120`:
`native notification not delivered: None`. The backend library result was 797
passed, one failed and one ignored. This is the 5-second native FSEvents
delivery deadline, not a settings or history-input assertion; it reproduced four
of four times in isolation and was not retried or waived. The watcher source was
not changed by this correction. Provider/native acceptance and earlier unresolved
gates remain open.

## Remaining acceptance gates

1. Resolve the outstanding workspace failures with their owners and obtain a
   fresh complete validation receipt. Do not silently waive them.
2. With an explicitly authorized authenticated setup, record the executable
   actually resolved by Desktop, initialization/version/capabilities and real
   session options; exercise supported model/reasoning/options, image prompt,
   commands, follow-up queue, permission-required tool and cancellation. Separate
   token-spending actions from no-prompt connection/discovery.
3. Perform native English/Chinese keyboard and IME, paste/drop, focus, minimum
   pane width and larger-text acceptance. Virtual GPUI geometry is not a
   substitute for these checks.

Until these gates close, the implementation is available for inspection and
further acceptance work, but the user's requirement that every input function be
ready remains **open**.
