# Adjust session opening and draft parameters

## Goal

Make session tabs usable immediately: an empty tab can select model and thinking without creating an agent session, and a saved conversation opens at its latest content with its previous parameters.

## Background

At task creation, opening a new tab started Pi through `AppView::create_session` in `src/ui/sessions/commands.rs:63`. `settings_intent` in `src/ui/sessions/controller/settings.rs:50` also started Pi for model browsing or selection. Saved history arrived only after runtime startup through `get_entries` in `src/ui/sessions/controller/runtime.rs:436`. The composer displayed a Last Known footer in `src/ui/sessions/panel/settings.rs:629` while runtime confirmation was unavailable. These paths and line numbers describe the original problem.

The user requested implementation and verification of all three changes. Planning artifacts document the change before execution. Goal mode was later disabled; this task continues as ordinary development work.

## Requirements

- R1: Opening an empty session tab, browsing models, and selecting model or thinking must not create a Pi agent session or start its RPC runtime. Choices belong to the originating tab and remain visible and usable before the first prompt. The first prompt must use the chosen parameters.
- R2: Opening a saved conversation must load its history without waiting for Pi runtime startup. Its first rendered history must show the latest content, and its model/thinking controls must show the previous conversation's parameters. Continuing the conversation must use those parameters unless the user changes them. Subsequent switches between retained panes must preserve the reader's existing scroll position.
- R3: Remove the input area's Last Known line. Keep actionable loading, synchronization, and error feedback.
- R4: Preserve session identity, per-session request isolation, settings acknowledgement ordering, drafts, close behavior, and read-only ownership of Pi JSONL. A late load from a closed/replaced tab must not mutate its replacement. A late catalog/default response must not overwrite the user's choices.

## Scope

This task covers session opening/restoration, dormant parameter selection, history loading, actual runtime startup parameters, and the composer status line. It does not change application-wide defaults, add GUI persistence for setup-only parameters, or redesign the transcript and composer.

## Acceptance Criteria

- [x] A new tab provides model and thinking choices while remaining dormant, with zero agent-runtime starts and no session history file created by opening or parameter selection.
- [x] Choosing parameters in tab A does not change tab B. Choices survive popup closure and pane switching without losing any draft slot.
- [x] The first accepted prompt starts one runtime and uses the selected provider/model/thinking; it is delivered once.
- [x] A saved conversation loads while runtime startup is absent or delayed, paints its latest content, and displays its previous model/thinking.
- [ ] Continuing a saved conversation uses its previous parameters, even when current defaults differ. Unsupported or unavailable settings remain honest and actionable.
- [x] Initial tail positioning does not reset a paused reader on a retained-pane switch or later history synchronization.
- [x] Stale loads after close/reopen, runtime attachment, or user selection cannot overwrite current state or duplicate history.
- [x] No Last Known text appears in the composer in either locale; loading/error feedback and Retry remain functional.
- [ ] Focused lifecycle/settings/history/rendered regressions and the project's formatter, locked all-target check, full tests, strict Clippy, i18n, and UI architecture checks pass.
- [ ] Rust production virtual-window UI and actual Pi contract checks use isolated metadata/session roots and verify behavior without sending requests to a real model provider.

The [current acceptance mapping](research/acceptance-status-2026-10-07.md) records the completed production interaction and actual SDK1.0.4 checks. Seven criteria are established within their recorded fixture scopes. AC5 and AC10 remain partial because the dormant helper has no genuine virtual-route registration path; AC9 remains partial because the raw full library run is 713 passed / 3 failed / 0 ignored, exit 101. All three original Markdown failures and their assertions remain unchanged. Whole-task acceptance is REWORK / BLOCKED_DECISION, and the task remains in progress.

The earlier 2026-10-06 [acceptance review](research/acceptance-review-2026-10-06.md) describes the gaps before this follow-up. Its 224-input checkpoint and raw library706/3/0 result retain their historical provenance. Current executed evidence is in the [independent check](research/independent-check-2026-10-06.md) and [delivery package](research/delivery-2026-10-06/README.md).

`research/final-verification.md` retains the older SDK1.0.1 and 599/10 evidence plus unavailable native observation. Current UI checks use Rust TestPlatform/TestAppContext, normal Root/AppView/SessionPanel initialization and simulated production input. They establish virtual-window behavior; actual OS accessibility, compositor pixels and native events are outside this evidence. Goal remains inactive.
