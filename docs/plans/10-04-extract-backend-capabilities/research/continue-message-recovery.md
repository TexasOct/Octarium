# Continue sending messages after a completed or failed turn

The user requested this repair after the screenshot diagnosis: an open session
must accept a subsequent message after its first turn completes or fails.
Temporary runtime retirement or recovery should retain the unsent message and
deliver it when the session is ready. An accepted message must never be replayed.

## Observed evidence

The matching session is `minipi-1042ab518-18dd86c2ddca8948-3`. Its JSONL records
one user prompt at `2026-10-11T16:34:29.167Z`, subsequent prototype work, and an
assistant error at `2026-10-11T17:01:38.840Z` with
`Upstream HTTP/2 stream failed`. The draft `继续` does not appear as a user entry.
That provider error ends the agent run; it does not establish process exit.
The screenshot's jump-to-bottom control also prevents treating the early visible
rows as proof that event intake stopped.

The composer refusal is synchronous: `SubmitSink=false` shows
`SessionCommandRefused`. The binding currently reduces `submit_prompt` to a bool,
accepting only `Ok` and `Deferred`. The concrete incident feedback was not saved,
so this repair must establish its own deterministic regression evidence.

## Repair boundary

Use the existing legacy `SessionController` prompt and runtime lifecycle seam.
The two source-backed recovery gaps to test are submission during automatic idle
retirement and an attached resource whose transport no longer has its generation.
Expected source changes are confined to controller commands/runtime/lifecycle
helpers and additive controller or composer integration tests. Follow existing
generation, deferred-intent, draft-slot and bounded retry ownership.

Do not remove explicit close, workspace preparation, quarantine or settings
recovery guards. Do not migrate the composer to the typed backend or redesign the
UI. Preserve unrelated dirty files and the Git index. No commit, restart of the
user's app, live prompt submission or task archival is part of this repair.

## Acceptance

- After a settled or failed first turn, a later message can be submitted and is
  delivered exactly once to the same session identity.
- A message submitted during automatic idle retirement survives the matching
  stop acknowledgement and resumes through normal startup, without a permanent
  refusal or a duplicate process.
- A stale attached resource can recover after authoritative transport
  disappearance, including a disappearance between readiness and delivery.
- A healthy runtime remains reusable after an assistant error. Provider errors
  alone must not detach or restart it.
- Unsent messages survive deferred failure and later edits; closing the session
  cancels them. Stale generations cannot revive a closed or superseded session.
- Genuine terminal refusal remains visible with the draft retained. Capture the
  concrete feedback if the existing sink otherwise hides it.
- Run a regression that fails before the repair, then relevant controller,
  composer integration, formatting and compiler checks after the repair.

## Validation anchors

Start with controller tests in `tests/idle.rs`, `tests/commands.rs` and their
existing fake runtime. Use serial Cargo commands for `minipi-ui`, with focused
filters before the full controller suite. A fresh independent check must inspect
the repair diff and its receipts. Native reproduction of the original incident
remains separate from automated recovery coverage.

## Verified recovery delivery

The retained controller now admits an unsent prompt during automatic idle
retirement, preserves it through projected exit and exact acknowledgement, and
restarts normally for the same session identity. Authoritative missing transport
can recover at readiness or delivery without sending to a replacement generation.
Healthy RPC remains reusable after an assistant error. Terminal deferred failure
restores an empty original draft slot and preserves later edits and other slots.

The additional stop repair handles generation-less `NotRunning` only after
validating the retained idle owner and authoritative absence. Timeout cleanup
retains that exact owner after projected exit; contention moves verification to
a worker. Independent review also found and repaired settings uncertainty that
appeared after deferred admission: `Sync`/`UnknownOutcome` cancels the unsent
retry and restores the draft before startup or delivery, without clearing the
settings failure.

Final independent composition passed 164 distinct cases: controller 142,
composer 9, shell composer 1 and UI architecture 12. All-target compiler,
strict production library Clippy, scoped formatting and whitespace passed.
The verifier captured all 346 crate/build inputs before and after execution;
bytes and modes matched. Raw index, staged entries and cached patch were stable
during this verification, retaining 35 preexisting staged paths.

Canonical final receipts are in `/tmp/minipi-continue-final-composition/`:
`results.json`, each gate's log and terminal exit, `before.json`, `after.json`,
complete before/after source copies, `drift.json`, `launch-index`, staged entries
and cached patches. The separately saved independent report is
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/2380e62b-177e-4abe-9c80-d0298615c8a6/continue-message/composed-review-final.md`.

Retained history remains separate: initial retirement red 0/2, writer repair
green and 155 distinct refreshed cases, independent uncertainty red 133/1,
checkpoint PASS 157, then a composed inspection failure 140/1, production
inspection Clippy failure and six-path drift. A new captured source delta
justified the final recheck; its pass does not replace those failures or add
their counts to 164. The historical strict Clippy including tests remains
unrefreshed. The raw index differed from the older parent hash before resumed
entry; original staged entries/cached patch were preserved, and this repair
performed no staging, unstaging or index restoration.

The parent LSP probe confirmed six of seven controller paths clean with one
inconclusive result. A subsequent probe confirmed the changed runtime and two
inspection paths clean. This is not a complete workspace diagnostic claim.
Native reproduction and the screenshot's concrete refusal remain unverified.
Timeout after projected exit is defensive seam coverage with unestablished
production reachability. No app restart, live prompt, commit or task archive
was performed; wider backend extraction acceptance remains open.

The executable recovery rules and separately analyzed async-subagent lifetime
gap are in
[Legacy Session Continuation](../../../spec/backend/legacy-session-continuation-contract.md).

## Parent final scope check

The parent independently confirmed that the live raw index matches the final
verifier's launch index, and exact live staged entries/cached patch match the
original preserved baseline. HEAD is unchanged. Local documentation links and
scoped documentation whitespace pass.

A later 346-input comparison found five new changes outside the controller
recovery source: terminal.rs, terminal/tests.rs, workspace/dock.rs,
workspace/dock/skin.rs and workspace/dock/presentation.rs. Read-only comparison
against the captured after-source found terminal-only cleanup/close behavior,
terminal menu tests and formatting. The authorized WorkspacePanelPayload import
remains present. All controller recovery inputs remain identical to their tested
bytes, and these changes do not touch composer submission or startup/delivery
ownership. The 164-case PASS applies to the captured composition and retained
recovery seam; it is not a fresh full-checkout build verdict for these later
terminal changes. No repeated test loop or unrelated source repair followed.

The user's additional lifetime analysis found that a dedicated running async
subagent snapshot can be missed by the current idle predicate. MiniPi can then
retire the main Pi runtime after its 5-second grace. Foreground children share
that process and end with it; detached async runners can survive but lose the
original parent's notifications, wake and supervisor/control channels. This
separate liveness gap was analyzed and recorded, not implemented or reproduced
as the cause of the original screenshot incident.
