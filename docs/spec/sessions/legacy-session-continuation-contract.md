# Legacy session continuation and runtime recovery

[Session contracts](README.md) · [Spec index](../README.md)

> Historical protocol: use the typed successor contracts in the session index
> for current continuation, restoration, expiry and close behavior.

## 1. Scope / Trigger

Status: historical controller protocol, superseded for the current typed Backend
and SharedApplication client. Read the remaining sections for the former
controller's requirements, signatures and source-bound receipts. Their present-
tense wording does not define current typed behavior or current acceptance.

Current authority belongs to [first-prompt delivery](first-prompt-delivery-contract.md),
[composer transitions](session-composer-transitions-contract.md),
[extension replies](extension-reply-contract.md),
[workspace switching](../workspace/workspace-switch-contract.md) and
[retained runtime ownership](retained-runtime-owner-contract.md).
Healthy started runtimes remain retained; quiet time, parent settlement,
provider errors and subagent snapshots do not grant automatic disposal authority.
Injected idle retirement remains a test seam.

For that seam, typed prompts may wait on the original exact retirement and
continue once after its successful terminal result. Generic `NotRunning` or
`Busy` does not authorize synthesizing success, clearing ownership or automatic
restart. The former absence-reconciliation/off-frame recheck protocol and
empty-original-slot-only restoration below are historical requirements, not
unimplemented obligations of the current typed seam. Typed refusal restoration
uses the composer's current merge and request-ownership rules. Typed dialog
expiry occurs during authoritative reply admission, without requiring the
former AppView periodic sweeper.

This scope alignment does not accept a test run, close a missing cleanup control
or erase prior failures. Preserve the original evidence and distinguish current
semantics from demonstrated coverage.

## 2. Signatures

Historical signatures; the former controller methods lived under the retired
package's `crates/ui/src/ui/sessions/controller/` (the surviving controller is
`crates/ui-sessions/src/controller/`):

```rust
SessionController::submit_prompt<C: AppContext>(
    &mut self, id: &SessionId, text: &str, cx: &mut C,
) -> Result<String, CommandFeedback>
SessionController::flush_deferred<C: AppContext>(&mut self, id: &SessionId, cx: &mut C)
SessionController::restore_unsent_prompt<C: AppContext>(&mut self, id: &SessionId, cx: &mut C)
SessionController::refuse_uncertain_deferred<C: AppContext>(
    &mut self, id: &SessionId, cx: &mut C,
) -> bool
SessionController::reconcile_missing_runtime<C: AppContext>(
    &mut self, id: &SessionId, generation: u64, cx: &mut C,
) -> Result<bool, CommandFeedback>
SessionController::apply_stop_outcome<C: AppContext>(
    &mut self, outcome: RuntimeStopOutcome, cx: &mut C,
)
SessionController::tick_extension_deadlines<C: AppContext>(
    &mut self, now: Instant, cx: &mut C,
)
```

`DeferredIntent::Prompt` retains `text`, `queue` and `mode` in a versioned
`host.pending_prompt`. `PromptReceipt` records the accepted request identity.
No Pi wire format, persistence format or environment key changes are required.

## 3. Contracts

The following clauses describe the retired controller protocol. Use the linked
successors above for current typed admission, recovery and publication rules.

- The composer binding treats `Ok(_)` and `Err(CommandFeedback::Deferred)` as
  admitted. A deferred result retains the unsent intent while the panel clears
  its draft. A concrete terminal refusal records feedback and a diagnostic.
- Production `AppView::poll_updates` drains events, startup retries and deferred
  delivery, and expires extension-dialog deadlines through
  `tick_extension_deadlines`. It has no automatic idle-stop caller or grace
  timer. Snapshot state cannot grant disposal authority.
- The test-only injected idle retirement retains its exact generation until stop
  acknowledgement. Prompt admission can defer during this reservation;
  startup and delivery wait without spending retries on that wait.
- Projected exit can detach the resource before the stop result arrives. It
  must preserve the automatic retirement marker. `NotRunning` has no generation,
  so it cannot clear an attachment by itself: reconcile authoritative absence
  against the retained owner and synthesize only its exact acknowledgement.
- A timeout retains exact cleanup ownership, including after projected exit.
  Contended absence verification goes to a cleanup worker instead of blocking
  the UI thread. A replacement generation, close, workspace preparation,
  quarantine or retiring startup prevents automatic reconciliation.
- An attached resource whose transport is authoritatively absent can detach
  that stale generation and resume normal startup. Delivery checks readiness
  and generation while holding the supervisor mutex; a different generation
  cannot receive the command.
- Provider errors alone do not establish transport absence. Keep a healthy
  runtime reusable after an assistant error.
- Remove `pending_prompt` only after transport acceptance or terminal
  cancellation/failure. On failure, restore its text into the empty original
  draft slot. Preserve later nonempty edits and other draft slots.
- Recheck settings uncertainty before startup retries and deferred flush.
  `Sync` or `UnknownOutcome` restores the unsent draft, cancels the pending
  retry, records `Busy`, and retains the original settings failure. Admission
  before uncertainty appeared does not authorize later delivery through it.
- A genuine close cancels retained work. Workspace preparation pauses it.
  Neither stale worker completion nor an old stop result may revive ownership.

## 4. Validation and error matrix

Historical matrix for that controller; these rows are not the typed Backend's
current error or automatic-recovery policy.

| State | Required behavior |
| --- | --- |
| Open, healthy runtime after settled/error turn | Deliver the new message once; reuse runtime |
| Healthy started runtime, quiet for any duration | Keep attached; continue draining; do not schedule stop |
| Matching historical injected idle stop in flight | Retain versioned unsent message as `Deferred` |
| Matching stop acknowledgement, no attachment | Clear only matching marker; resume normal startup |
| `NotRunning` with authoritative absence and eligible idle owner | Reconcile the exact generation |
| `NotRunning` with replacement/stopping runtime | Preserve ownership; do not detach replacement |
| Missing transport at readiness or delivery | Recover only eligible unsent work |
| Startup/deferred delivery reaches terminal failure | Restore an empty original draft slot; record feedback |
| Later draft edits exist | Preserve them; do not overwrite unrelated slots |
| Deferred prompt followed by settings uncertainty | Restore/cancel before startup or send; retain uncertainty |
| Explicit close, quarantine or workspace preparation | Preserve the corresponding refusal/lifecycle guards |
| Prompt already accepted by transport | Never replay it after exit/restart |

## 5. Good, base and bad cases

Historical recovery control: the panel admits `继续` while injected retirement owns generation 1.
Projected exit and the matching acknowledgement settle generation 1. Normal
startup attaches the next generation for the same session identity and sends
the retained message once.

Base: an assistant ends with a provider error while Pi RPC remains alive. A
later prompt uses the existing generation without a restart.

Bad: treat every `Stopping` or `NotRunning` result as an automatic recovery
permission. Explicit lifecycle transitions and replacement generations retain
their own protections.

Bad: check settings only at submission. A deferred message must also refuse
uncertainty that appears before delivery.

## 6. Required tests and evidence

Historical requirements and receipts follow. Their original source versions and
limits remain unchanged; they do not certify the current Main worktree.

Keep the original controller assertions and add controls for retirement with
an attached resource, projected exit before acknowledgement, authoritative
absence, cleanup contention, foreign generations, readiness/send races,
assistant-error reuse, terminal restoration and later edits. Test both `Sync`
and `UnknownOutcome` through direct flush and normal startup ticks.

The continued-message repair has independent composed evidence for 164
distinct tests: controller 142, composer 9, selected shell composer 1 and UI
architecture 12. All-target check, strict production library Clippy, scoped
formatting and whitespace passed on 346 unchanged captured source/build
inputs. Receipts are recorded in
[the task evidence](../../../.archive/10-04-extract-backend-capabilities/research/continue-message-recovery.md#verified-recovery-delivery).

The maintenance lifetime repair has a separate independent cutoff with 188
distinct passing identities: controller 152, composer 9, shell 2, background 12,
selected production composer 1 and architecture 12. Its three maintenance
controls execute the actual production poll loop using a scripted child with a
real stdin pipe. They age only the settlement timestamp to 60, 3600 and 86400
seconds, verify one process start and one later prompt on the same generation,
then observe explicit user-close cleanup. The original 29,546-byte idle test
prefix remains unchanged. Current all-target compilation passed on 356 stable
captured source/build inputs. That review's strict production library Clippy
failure remains historical; the subsequent parent lint closure and Backend/UI
all-target compile both passed after test-only wrapper/import cleanup, with
347 recorded Rust/Cargo inputs stable and exact index/HEAD preservation.

Evidence lives under `/tmp/parent-liveness-evidence/independent-review` and
`/tmp/parent-liveness-evidence/parent-lint-closure`; the requirement and remaining
workspace boundary are recorded in
[the lifetime task research](../../../.archive/10-04-extract-backend-capabilities/research/subagent-parent-idle-liveness.md).
These are affected-suite and controlled-child receipts. They do not prove native
installed-extension delivery or cross-workspace resident ownership.

Retain prior behavioral reds, compiler failures, inspection composition
failures and source drift separately. Historical strict Clippy including tests
was not refreshed. LSP receipts and native incident reproduction have their own
coverage limits. Timeout after projected exit is defensive protocol coverage;
reachability through the production supervisor is not established.

## 7. Wrong versus correct

Historical examples, including the former synthesized-acknowledgement protocol.
Do not apply that protocol to current typed `NotRunning` or `Busy` results.

Wrong: clear `idle_release_generation` on any generation-less `NotRunning`,
or replay a prompt because its accepted generation later disappeared.

Correct: validate the retained automatic owner, check authoritative absence,
apply an exact acknowledgement, and resume only an unsent versioned intent.
Transport acceptance retires that intent permanently.

Wrong: discard a deferred message when startup fails, or replace a user's
later draft with its older text.

Correct: consume the unsent owner and restore only its empty original slot,
with concrete feedback and the relevant settings/lifecycle state preserved.

## Runtime lifetime and remaining workspace ownership

Historical implementation and inspected-extension scope follow. The old paths,
version-specific observations and workspace migration status are retained as
evidence, not assertions about current typed workspace ownership or installed SDK.

Production maintenance keeps a healthy started Pi runtime alive regardless of
subagent snapshot state, including missing or truncated widgets and private
notifier work. `tick_idle` is `#[cfg(test)]`; `ConversationState::is_idle()`
retains its existing public behavior. Runtime retention does not depend on that
predicate or require a pi-web liveness bridge.

The installed `pi-subagents` 0.77.0 uses a detached runner for async work and
in-process sessions for foreground work. Its parent shutdown disposes watchers,
notifications, supervisor/control subscriptions and foreground child sessions.
Detached async runners can continue after parent shutdown, but their original
notification and supervisor path can be lost. Octarium stops the Pi child it owns;
the inspected supervisor does not establish process-group termination of the
detached runner. Merely selecting another tab is not the idle-stop trigger.

Relevant sources: `ui/shell/background.rs::poll_updates`,
`controller/runtime.rs::tick_extension_deadlines`, `controller/projection.rs`,
`domain/src/session/projection.rs::ConversationState::is_idle`,
`pi/src/process/supervisor.rs::RuntimeSupervisor::stop`, and the installed
`pi-subagents/docs/extension-api.md` lifecycle guidance. Controlled maintenance
receipts establish no automatic idle disposal, same-generation later delivery
and explicit user-close cleanup. Native cascade and notifier delivery have not
been reproduced.

Ordinary workspace navigation still prepares/releases the outgoing controller
through `commit_workspace_switch` and exact `stop_async`; quiet sessions can
approve that teardown without a Session close. It remains an open violation of
the full until-user-close policy. Complete the separately approved application
owner, typed session client and workspace retention integration before claiming
cross-workspace lifetime. Keep exact closure, identity/quarantine and unexpected
exit protections throughout that migration.
