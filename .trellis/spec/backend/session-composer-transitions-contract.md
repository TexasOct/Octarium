# Session Composer Transitions

## 1. Scope / trigger

Use this contract when changing first-prompt runtime attachment, Stop/natural settlement, visible Prompt/Steer/Follow-up binding, asynchronous image imports or returned queue restoration. Runtime capabilities and visible editor continuity have separate owners: retained bytes alone do not prove that the user can still see and send their input.

The accepted implementation uses existing settings and draft primitives. Public commands, wire formats, dependencies, persisted Pi JSONL and model defaults are unchanged. See [settings](./session-settings-contract.md), [first-prompt delivery](./first-prompt-delivery-contract.md), [queue control](./queue-control-contract.md) and [UI ownership](./ui-module-guidelines.md).

## 2. Signatures

Private owners:

```rust
LocalBackendWorker::sync_session_runtimes(&mut self) -> Vec<SessionId>
DraftBinding::rebind(&mut self, slot: DraftSlot, editor: &str,
    drafts: &mut ConversationDrafts) -> Option<String>
DraftBinding::reconcile(&mut self, slot: DraftSlot, editor: &str,
    drafts: &mut ConversationDrafts) -> Option<String>
SessionPanel::transfer_pending_images(&mut self, source: DraftSlot)
```

`rebind` owns explicit independent-slot changes. `reconcile` owns resource-driven adoption into idle Prompt. Callers retain focus, notification, submission and image-import admission policy. `ConversationDrafts::restore_payload` merges returned payloads; `replace_if_matches` consumes only exact text/image identities. `SessionResource::uses_queue_drafts()` determines the runtime slot; Starting uses Prompt.

## 3. Contracts

### Attached settings

After a successful new generation attachment, invoke the existing `refresh_attached_settings` flow. Begin Synchronizing and stamp its selection context before issuing `get_state`. Confirm state, model-bound thinking levels and serialized/coalesced history through current-generation correlated receipts. A repeated synchronization of the same generation issues no new initialization. Do not retain offline/old-generation levels to enable the thinking control.

Initialization preserves original Prompt identity, captured provider/model/thinking startup argv, delivery order and history eligibility. A timed-out settings operation does not discard an outstanding history receipt: Retry reads behind it and does not replay an accepted setter. Opening a model popup is not a prerequisite. Keep the existing thinking-specific running eligibility; this repair does not establish full direct typed Backend setter admission parity with the legacy UI.

### Visible input and restoration

On resource-driven Steer/Follow-up to Prompt transition:

1. Capture source text/images before writing a dirty editor back to storage.
2. Seed Prompt with the current visible text and source images. If returned queue text changed the source before the idle notification, rebase its verified appended suffix after current visible input, retaining a full unmatched source conservatively.
3. Merge the previous Prompt through the shared restoration primitive. Preserve editor-authored whitespace when blank-caption handling would otherwise remove it.
4. Consume only the captured exact source payload and rebind the textarea to the resulting Prompt without writing the dirty editor over the consumed source.

An explicit mode change continues to save and show its independent target slot. The inactive sibling is not consumed. Accepted submission clears only matching submitted text/images; refusal restores submitted/newer work. Idle Send uses ordinary Prompt once, and a subsequent running transition must not resurrect the transferred source.

Legacy `clear_queue` and typed completions restore each originating slot through `restore_payload`, even for an empty text-only result. Preserve correlation, outcome consumption and accepted queue-image retention. Empty queue arrays describe queued work and cannot erase unsent input.

### Pending images

Transfer only current-session jobs for the automatically adopted source slot with `retained.is_none()`. Preserve job IDs/order, errors, cancellation and individual removal. Completion resolves the retained job ID's current slot, so a late completion follows its adopted Prompt; a removed job cannot reappear. Retained preview jobs, explicit mode changes and sibling jobs keep their owner. Current-slot unfinished imports continue to disable Send.

## 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| New successful runtime attachment | Current-context state, model-bound levels and coalesced history initialization |
| Same generation observed again | No duplicate initialization |
| Stale context/generation/model-bound levels | No false confirmation or unsupported thinking choice |
| Settings deadline with outstanding history | Preserve correlation; Retry reads after settlement; no setter replay |
| Starting runtime | Prompt slot; no premature queue adoption |
| Stop or natural settlement with unsent queue input | Exact visible text/images become ordinary Prompt input |
| Existing Prompt or dirty editor plus late returned work | Merge without silent replacement or stale-caption repetition |
| Empty returned queue | Preserve local text, whitespace and images |
| Duplicate/foreign queue completion | No second restoration or abort |
| Exact transferred payload consumed | No source resurrection on the next turn |
| Import completes after automatic settlement | Append to its current adopted Prompt slot |
| Import removed, retained, or owned by sibling | No resurrection or unauthorized transfer |
| Submission refused or editor changed after acceptance | Preserve newer visible input; clear only the exact accepted identity |

## 5. Good / base / bad cases

Good: the queue source held `old`, the editor now shows `new`, and `clear_queue` restored `old\n\nreturned` before the idle notification. Prompt shows `new\n\nreturned`, followed by any distinct existing Prompt, with complete image multiplicity and an empty consumed source.

Base: a queue payload with a whitespace-only caption and an image becomes a sendable idle Prompt with the same visible caption and image. An explicit Steer-to-Follow-up choice still displays Follow-up's independent draft.

Bad: rebind idle input to an old Prompt without adopting the visible queue payload; clear a local draft because `clear_queue` returned empty; enable thinking from stale offline levels; or move every import job whenever the displayed mode changes.

## 6. Tests required / assertion points

- Backend attached initialization: usable dormant reasoning catalog, actual first-prompt start/send, current state/levels/history chain without popup Refresh, wrong generation/duplicate receipts and current-model thinking setter. Timeout/Retry retains original history ownership and does not replay accepted mutations.
- First-prompt regression: once-only delivery, captured startup argv, original identity/version/lease, both saved-read orders and history projection before retry.
- Binding and painted composer: both queue modes, Stop and natural settlement, ordinary/whitespace/image-only input, existing Prompt, exact source consumption, next-turn non-resurrection and ordinary idle Send exactly once. Assert visible textarea, binding identity, stored payload and delivery separately.
- Restored-queue interleaving: restoration before dirty-editor flush preserves current input, returned text/images, distinct Prompt and inactive sibling. Preserve the original same-slot user-input-wins assertion for unrelated updates.
- Imports: held late completion, loading/disabled Send, cancellation/removal, order, current slot, sibling and explicit-switch independence.
- Legacy correlated queue controls and typed completion ownership: empty/nonempty returned work, local edits around completion, image multiplicity, foreign/duplicate rejection and once-only outcomes.

Accepted bounded evidence: Backend22 + UI sessions553 + architecture12 + Pi fake-subprocess argv1 = 588 distinct passing cases, with one overlapping Backend control counted once. Frozen integration all-target check, strict Clippy and the exact18 task-source formatting checks pass. The earlier Backend555 suite is separate component-cutoff coverage.

Label source/shared-primitive evidence accurately: same-caption settlement, the full typed empty/nonempty plus dirty-editor combinations, and retained-job settlement exclusion were not separately executed as new painted end-to-end cases. Controlled runtime, fake subprocess and GPUI TestPlatform receipts do not establish installed SDK/provider or native desktop acceptance. Task receipts and source cutoffs are in [final acceptance](../../tasks/10-13-session-composer-transitions/research/acceptance.md).

## 7. Wrong versus correct

Wrong:

```text
attach_runtime(); use_old_offline_levels_to_enable_thinking()
on_idle: rebind(Prompt)                       // Visible queue input disappears.
on_clear_queue: drafts.steer = returned.join("\n\n")
```

Correct:

```text
on_new_attachment: begin_and_stamp_context(); request_correlated_state_levels_history()
on_resource_idle: capture_source_before_dirty_save(); reconcile_visible_payload_to_prompt()
on_explicit_mode_choice: rebind_independent_slot()
on_clear_queue_or_typed_completion: restore_payload(originating_slot, returned_text, images)
on_automatic_transfer: retarget_only_source_nonretained_jobs(); consume_exact_source()
```
