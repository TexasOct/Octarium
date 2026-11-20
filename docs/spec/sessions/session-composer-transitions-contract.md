# Session Composer Transitions

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope / trigger

Use this contract when changing first-prompt runtime attachment, Stop/natural settlement, visible Prompt/Steer/Follow-up binding, asynchronous image imports or returned queue restoration. Runtime capabilities and visible editor continuity have separate owners: retained bytes alone do not prove that the user can still see and send their input.

The implementation uses existing settings and draft primitives. Typed queue item
commands and observations extend the public API as described in
[queue control](queue-control-contract.md#typed-queue-item-ownership). Wire schema 6
also binds late recovery claim/ACK to independent consumer custody. Dependencies,
persisted Pi JSONL and model defaults are unchanged. See
[settings](session-settings-contract.md), [first-prompt delivery](first-prompt-delivery-contract.md)
and [UI ownership](../ui/ui-module-guidelines.md).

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

For an original typed Prompt completion, consume its pending client record by
RequestId, require the same session incarnation, and do not restore a superseded
prompt. A matching Delivered clears only the captured exact text/image payload;
a terminal error restores the retained payload into its retained slot. Request
consumption provides once-only handling here; queue recovery's `(operation,
full lease)` deduplication is a separate protocol.

Shared refusal `restore_payload` preserves current text verbatim when trimmed
texts agree. Otherwise it uses returned text when the current text is blank,
keeps current text when the return is blank, or joins current then returned text
with `"\n\n"`, preserving their original whitespace. Images retain current order
and append missing returned occurrences in returned order, taking the maximum
multiplicity of each equal image, not the sum. This replaces the historical
empty-original-slot-only refusal rule. It cannot erase newer input, restore an
already accepted owner or authorize another transport send. Independent queue
payloads retain their separate append/sum rules below.

On resource-driven Steer/Follow-up to Prompt transition:

1. Capture source text/images before writing a dirty editor back to storage.
2. Seed Prompt with the current visible text and source images. If returned queue text changed the source before the idle notification, rebase its verified appended suffix after current visible input, retaining a full unmatched source conservatively.
3. Append the independently retained previous Prompt exactly, including every equal image occurrence. Preserve editor-authored whitespace and equal captions; refusal deduplication does not identify these independent owners.
4. Consume only the captured exact source payload and rebind the textarea to the resulting Prompt without writing the dirty editor over the consumed source.

An explicit mode change continues to save and show its independent target slot. The inactive sibling is not consumed. Accepted submission clears only matching submitted text/images; refusal restores submitted/newer work. Idle Send uses ordinary Prompt once, and a subsequent running transition must not resurrect the transferred source.

Legacy correlated `clear_queue` and ordinary typed completions append independently returned payloads to their originating slots while running, or the visible Prompt after settlement. Flush current editor ownership first, preserve exact captions and sum every image occurrence, and consume recovery once by correlation/operation and full lease. Shared refusal `restore_payload` semantics remain separate. Empty queue arrays cannot erase unsent input.

Typed item recovery has an exact-batch exception to caption/image deduplication:
flush the visible dirty editor with `prepare_queue_restoration` first, then
append each recovered source and every image occurrence once per `(operation,
full lease)`. Successful Edit adopts the current visible slot; failure/Stop
preserves original modes while queue drafts are active and adopts Prompt after
settlement. Remember admitted item operations before Stop so its earlier
`QueueControlled` observer cannot restore or consume the canonical marker.
`QueueItemChanged.recovery` remains authoritative even if Stop clear failed.
Ordinary Stop retains its correlated once-only and visible error flow; late recovery after Prompt has already rebound must update that visible Prompt.
No recovery transfers ownership of panel-held image jobs on its own; automatic
slot adoption follows the pending-image rules below.

### Late queue recovery custody

Snapshots expose a stable `(operation, full lease)` transfer for discovery, not
permission to import its payload. Each controller retains an independent recovery
consumer. Only a correlated `QueueRecoveryClaimed` result authorizes import; its
claim token remains stable when that consumer retries a claim. Another live
consumer cannot claim or ACK the transfer. ACK must match transfer, consumer and
token; successful ACK has bounded idempotency retention.

Before import, flush the dirty editor with `prepare_queue_restoration`, then
append exact captions and every image occurrence using the queue rules above.
Record the imported transfer on the same `SessionResource` as its drafts in the
same update, before requesting ACK. Rebuilding a controller around that retained
resource skips a second import but still ACKs a fresh claim. Ordinary observation
resynchronization preserves custody; observation failure/close, workspace release
or consumer Drop withdraws it. Service maintenance makes an unacknowledged,
withdrawn claim available again without relying on command-queue capacity.

Claim/ACK failures use bounded retry scheduling, retaining exact original handles
while pending and the same token for ACK retries. No unavailable subscription or
missing session requests continuous frames. These operations do not submit a
prompt, resume a queue, clear a draft, approve a permission or replay an unknown
business mutation.

Exclusivity is service-lifetime custody, not durable exactly-once import. The
approved client-local persistence path injects `SessionDraftPersistence` from the
shell, outside execution Backend state. It hydrates all draft slots, ordered image
occurrences and import proofs before enabling editing or importing. New editor
observations accepted during hydration preserve their latest text intent.

Freeze the imported payload and proof in one revision-fenced document before
subsequent editing; only its confirmed commit allows ACK. Retain the original
pending handle and immutable transaction across uncertain write receipts, while
newer edits queue afterward. Sending/clearing payload never deletes proofs.
Merge retained store proofs back into the resource. A same-namespace reconstructed
owner loads those proofs and skips repeat import while ACKing a fresh claim.

Graceful close waits for durable draft settlement both before committing close
and after the original terminal receipt, without replaying close. Buffered
replacement observations defer final removal; closure withdraws pending claim
custody so it cannot strand unimported payloads. Accepted disk commits outlive
observer destruction. Pending IO exposes a completion wake and retry deadline;
no foreground path waits for filesystem IO.

Independent client namespaces do not share these proofs; an owner without one
may still reimport after another owner disappears before ACK. Unimported Backend
ledger entries remain service-lifetime state. Store process kill/restart and UI
resource/worker reconstruction are separate evidence, not whole-desktop crash,
shared cross-client exactly-once or native UI acceptance.

### Pending images

Transfer only current-session jobs for the automatically adopted source slot with `retained.is_none()`. Preserve job IDs/order, errors, cancellation and individual removal. Completion resolves the retained job ID's current slot, so a late completion follows its adopted Prompt; a removed job cannot reappear. Retained preview jobs, explicit mode changes and sibling jobs keep their owner. Current-slot unfinished imports continue to disable Send.

### Public composer input and card container

To keep the writing surface compact without changing draft ownership, the Quiet
composer uses a local 4.5 rem initial textarea minimum (`COMPOSER_MIN_HEIGHT` in
`crates/ui/ui-sessions/src/panel/composer.rs`), replacing this caller's former 92px
minimum. The shared legacy `sizing::TEXTAREA_HEIGHT` remains for other consumers.
Keep the retained textarea content-sized with the existing 240px cap; further
lines scroll internally and shrinking reuses the same entity. Its outer frame
owns an opaque `surface_container` inset, `shape::INPUT` (10px) corners and one
opaque `outline_variant` border, recoloured with `focus` on focus or file drag.
Do not clip descendant focus rings or add a shadow. Preserve the shared reading
column/padding, Medium editor size and resolved reading font.
Use `Textarea::items_start()` to override Kit's default centering within the
minimum frame. Keep the existing Medium editor padding instead of adding a
second vertical inset. Empty placeholder, first text and post-shrink viewport
must start near the top (the geometry control allows at most16px from the
frame), while growth/cap/wrap and actual frame+24px focus checks remain.
Focused Enter submits through `submit_draft` using pinned Kit0.7.0
`TextareaState::submit_on_enter(true)` and `InputEvent::PressEnter`; Shift+Enter
inserts a newline. The semantic subscription is retained by SessionPanel and
checks the public `ElementInputHandler::marked_text_range` before submitting.
The shared submit owner rejects queue-busy, loading and empty payloads, matching
the Send button. Idle Send stays visible and is disabled for blank text without
images. While running, Send is absent without nonblank text or current-slot images;
current-slot imports keep it visible but disabled until loading finishes. The
running Stop action stays available independently. Other inputs keep their own
Enter policy. Both locales provide
Send/queued-Send shortcut tooltips while preserving accessible action labels.
The toolbar omits the queue-mode caption and Steer/Follow-up switch buttons.
Queue cards keep their individual actions, and running Send/Stop stay available.
Existing mode/draft ownership remains in the resource; removing these UI entries
must not reset or discard a draft or queued payload.
Virtual marked/commit protocol and pointer hover dispatch are separate from
native candidate-window acceptance and painted tooltip-text observation: the
stock Tooltip popup has no test-support registration. Long Latin/CJK tokens wrap within the reading column with 21px
effective symmetric text clearance, including the pinned Kit's wrap reserve.
The visible wrapper owns left-pointer focus through
`composer.read(cx).presentation().focus_handle().focus(window, cx)`; dismiss
selectors before forwarding input. The smaller content engine does not cover
every possible frame padding region; its old centered viewport is not an
invariant. Preserve actual frame+24px clicks, popup destination
focus, selection and virtual Copy; direct focus in a fixture cannot prove them.

`render_pending_queue` uses the composed pane height, a maximum of
`min(pane_height * 0.25, 160px)`, nonshrinking cards and vertical overflow
scrolling. Many cards must leave editor, Send and runtime Stop reachable. Send
appears alongside Stop when a running runtime has a draft; background streaming presentation
alone grants no Stop authority.

A `/compact` intent requested while work is active is a panel-local pending
command, not a prompt and not a Pi queue entry. It appears as a neutral queued
row using the ordinary information typography/surface, without a dedicated
compact badge or semantic color. Keep at most one; removal cancels it, and
abort/new/clear cancel it as session ownership changes. Send it through the
typed Pi RPC `compact` command only after the retained resource becomes idle;
a refused admission leaves the intent visible for a later resource change or
removal. Do not infer queued compact from a Pi queue snapshot or send it as
`prompt`. The intent is in-memory presentation state, not persisted across an
application restart.

Queue cards use theme surfaces/outline roles, a one-based display ordinal,
readable single-line captions, an asset Paperclip/count chip for images and a
separated group of existing priority/edit/delete controls. Ordinals are display
only; actions continue to capture exact QueueTargets and obey existing busy and
mutable guards. Preserve bounded queue scrolling, truncation, localized button
names/tooltips and keyboard reachability across theme/width changes.

### Capability-aware input and session decisions

One neutral input-policy resolver supplies delivery mode, draft slot, Send label
and enabled state. The Backend independently revalidates current capability and
payload policy before effect. ACP active input is FollowUp, never unsupported
Steer; idle input with an existing host-owned FollowUp queue stays in that lane.
Stop is independently available. Picker, paste and drop use the same image policy
and exact aggregate serialized limit; refusal retains existing text and images.
An invalid retained payload has a persistent localized status explanation next
to the editor, not only a disabled button or hover tooltip. Send exposes that
same explanation as its accessible label; removal stays available.

Advertised command inventories replace atomically across query, event and
bootstrap, including a truthful empty inventory and bounded display-only argument
hints. Application/Agent collisions require an explicit execution target. Keep
that target through queue/recovery, invalidate it on editing and revalidate its
lease/inventory before effect. Completion inserts the command, never its hint as
arguments. `@` is literal workspace-path text, not implicit upload or reading.

Additional session settings use the retained inline confirmation shelf described
in the settings contract: original fence, visible session scope, Cancel-first
focus and no editor submission while pending. Inline permission decisions are a
separate exact-request channel, never settings or extension-dialog authority;
only advertised choices can be selected, with no default approval. An actual
permission deadline settlement retains its generation/request identity across
snapshot coalescing and announces a localized timeout once without moving focus
or consuming the draft. Stop, requester cancellation and teardown are not expiry.

An admitted permission decision retains one original completion, retained owner,
runtime lease, choice and absolute deadline. Internal runtime-poll mutex contention
is bounded unsent work, not a terminal user-visible Busy result. Revalidate owner,
lease, request membership and deadline before sending; only this mutex contention
may defer delivery. Capture the responding epoch at command admission, not when a
worker eventually sends it. An authenticated remote decision additionally carries
the exact connection/workspace grant captured at client submission; each grant has
independent host-local revocation custody through publication and every unsent
runtime attempt. Another client's continuing interest cannot authorize a departed
grant's queued decision. Do not replace the completion or extend its deadline. A receipt
marks downstream acceptance and forbids redispatch, including after unknown outcome.
Ack is not request settlement: retain no-replay custody until the authoritative
request disappears or the owner retires. A completed, settled tombstone is no longer
semantic work and must not suppress the final parent-settlement idle origin.

Responding authority follows explicit controller guards, never event subscription,
focus or socket lifetime. Foreground registration retains a cancellable pending
request; it must not wait for remote I/O or publish a guard before validation.
A validated bootstrap continues observing while registration is pending so closure,
workspace release or terminal observation failure can withdraw that interest.
Dropping an unclaimed completion also releases its guard; ordinary resync retains
pending or granted interest. Final guard destruction withdraws its epoch and queues
remote release without blocking on I/O. A serial control lane must acknowledge
withdrawal before registering the next epoch; registration/withdrawal uncertainty
closes that connection, allowing daemon EOF to revoke its grants. Explicit release
and EOF revoke each grant before reporting cleanup complete. A fresh grant cannot
approve an old ACP request from a withdrawn aggregate epoch; withdrawal cancels
that request rather than selecting an advertised approval. Already accepted
receipts retain their original outcome/no-replay custody.

A paused host-owned queue shows its reason and a guarded explicit Continue action
for the exact head. Continue routes to the existing queue transaction, not Send,
and preserves the visible draft. Bounded queue scrolling and independent Stop
remain reachable. Session-scoped context usage shows actual occupancy/capacity
without inventing model identity, a model ring or unreported zero consumption.
Unreported counters are explicit when actual usage is available. Effective
configuration changes retire old ACP occupancy until a fresh observation;
identical snapshots do not. Preserve the existing context ring/Info glyphs and
hover tooltip without introducing button chrome or a separate click inspector.
No usage observation means no context control; a retired occupancy-only snapshot
also adds no Info glyph. Actual reported totals remain inspectable after a model
change, without authorizing a ring from mismatched capacity.

Agent → Connect/Model → Thinking → additional options → Retry share the original
primary toolbar, alongside attachments and trailing context/Stop/Send. All session
settings stay in one inline viewport; none creates a supplemental row. Live session
availability flags supersede static `model_switch` / `thinking_levels` capability
evidence. Without live facts, static support controls presence, not old recorded
values or an agent-name branch. Disconnected session-only discovery shows Agent
and Connect rather than unsupported model/thinking placeholders. Temporary busy
states preserve supported controls and their existing mutation guards.

The feature-local settings viewport shrinks/truncates labels where possible and
uses bounded horizontal overflow when the controls cannot fit. Keyboard focus and
layout/visibility changes reveal the exact focused trigger without continuously
resetting ordinary wheel scrolling. Keep stock trigger chrome and context glyph /
hover presentation unchanged. At minimum pane width and larger text, settings,
independent context/Stop/Send and the retained editor remain reachable without
changing editor identity or draft ownership.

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
| Click visible padding outside content-sized input engine | Retained composer acquires focus and accepts typing |
| Many queued cards in short pane | Wheel reaches last card; editor/Send/Stop remain reachable |
| Newline growth reaches cap | Internal scrolling; bounded caret; later shrink preserves entity |

## 5. Good / base / bad cases

Good: the queue source held `old`, the editor now shows `new`, and `clear_queue` restored `old\n\nreturned` before the idle notification. Prompt shows `new\n\nreturned`, followed by any distinct existing Prompt, with complete image multiplicity and an empty consumed source.

Base: a queue payload with a whitespace-only caption and an image becomes an idle Prompt with the same visible caption and image. The worker still recognizes this recovered payload, but the Composer Send button requires non-whitespace committed text. An explicit Steer-to-Follow-up choice still displays Follow-up's independent draft.

Bad: rebind idle input to an old Prompt without adopting the visible queue payload; clear a local draft because `clear_queue` returned empty; enable thinking from stale offline levels; or move every import job whenever the displayed mode changes.

## 6. Tests required / assertion points

- Backend attached initialization: usable dormant reasoning catalog, actual first-prompt start/send, current state/levels/history chain without popup Refresh, wrong generation/duplicate receipts and current-model thinking setter. Timeout/Retry retains original history ownership and does not replay accepted mutations.
- First-prompt regression: once-only delivery, captured startup argv, original identity/version/lease, both saved-read orders and history projection before retry.
- Binding and painted composer: both queue modes, Stop and natural settlement, ordinary/whitespace/image-only input, existing Prompt, exact source consumption, next-turn non-resurrection and ordinary idle Send exactly once. Assert visible textarea, binding identity, stored payload and delivery separately.
- Restored-queue interleaving: restoration before dirty-editor flush preserves current input, returned text/images, distinct Prompt and inactive sibling. Preserve the original same-slot user-input-wins assertion for unrelated updates.
- Imports: held late completion, loading/disabled Send, cancellation/removal, order, current slot, sibling and explicit-switch independence.
- Legacy correlated queue controls and typed completion ownership: empty/nonempty returned work, local edits around completion, image multiplicity, foreign/duplicate rejection and once-only outcomes.
- Typed item recovery: both Stop/item observer orders, rejected/deadline clear,
  active/settled slots, exact duplicate captions/images beside a newer dirty
  editor and zero command replay. Use real Backend/stock Root controls for
  pointer actions; label controlled completion-order cases separately from real
  producer deadline controls.
- `composer_layout` proves real newline growth/cap/scroll/shrink, long-token
  containment at narrow/wide widths and padding pointer focus. Retain original
  composer Copy/outside-click controls. `many_cards_scroll_without_displacing_editor_send_or_stop`
  wheels to the last card and clicks its actual action, Send and Stop.

Historical pre-Quiet accepted bounded evidence (including the former 92px minimum,
not acceptance of the current styling): Backend22 + UI sessions553 + architecture12 + Pi fake-subprocess argv1 = 588 distinct passing cases, with one overlapping Backend control counted once. Frozen integration all-target check, strict Clippy and the exact18 task-source formatting checks pass. The earlier Backend555 suite is separate component-cutoff coverage.

Label source/shared-primitive evidence accurately: same-caption settlement, the full typed empty/nonempty plus dirty-editor combinations, and retained-job settlement exclusion were not separately executed as new painted end-to-end cases. Controlled runtime, fake subprocess and GPUI TestPlatform receipts do not establish installed SDK/provider or native desktop acceptance. Task receipts and source cutoffs are in final acceptance.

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
on_independent_queue_return: append_exact_once(visible_or_originating_slot, returned_text, images)
on_same_owner_refusal: restore_payload(originating_slot, returned_text, images)
on_automatic_transfer: retarget_only_source_nonretained_jobs(); consume_exact_source()
```

Current composer-queue settlement is source-bound to executable tree
`2feac61b707049afafeb60d7b2881b4f9e535c9f`. The ordinary late-Stop Root control
requires two images before abort and four after independent recovery and idle
Send; private `DraftBinding::restore_visible_prompt` appends the independently
retained Prompt as well. Final UI917 is910/7 (exit101), not whole-task PASS;
all seven failures are retained historical foundation cases. Binding7,
controller195, queue43 and architecture12 pass without adding overlapping counts.
Native/provider acceptance and independent repaired-source review remain open.
