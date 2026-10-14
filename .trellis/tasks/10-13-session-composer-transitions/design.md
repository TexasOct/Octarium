# Session composer transition repair

## Behavior boundaries

The typed Backend owns runtime attachment, command context and current-generation settings confirmation. The retained GPUI panel owns visible input and draft binding. The domain ConversationDrafts owner already supplies merge restoration. Repairs should remain at these boundaries.

## Attached settings

After successful retained-resource attachment invalidates old capabilities, initiate a correlated current-generation settings read chain. Reuse the attached settings projection rather than infer levels from an offline catalog or change a menu callback. Stamp the new resource settings context onto the RuntimeService before issuance. Respect the existing state -> levels -> coalesced history confirmation and failure/retry semantics.

Automatic settings initialization must not silently change first-prompt ownership or startup argv. Preserve existing pump projection-before-delivery ordering and the rule that a pending history receipt blocks deferred delivery. Test the relevant response order, old context/generation and duplicate synchronization. Treat fixtures that explicitly expect no initialization reads as behavioral fixture migrations, not permission to remove original assertions.

## Visible draft continuity

Explicit mode changes retain independent Prompt/Steer/FollowUp behavior. A resource-driven queue -> idle Prompt transition is different: the currently visible unsent payload should become the idle composer payload, including images. Reconcile any existing Prompt payload without replacement, keep the visible payload first when merging, and consume only the exact source payload that was transferred so it cannot reappear on the next turn. Other slots remain independent.

Use the existing payload restoration/matching primitives, not a new persistence owner. Keep the bound draft slot and ordinary Prompt delivery consistent. Cover editor/resource notifications, accepted/refused delivery, pending attachment imports and late returned queue work. If a more elaborate editor model is necessary, escalate before widening the scope.

## Legacy queue restoration

Remove the pure-text direct-assignment shortcut in controller/projection.rs. Always restore returned Steer and FollowUp work with ConversationDrafts::restore_payload, as the typed completion adapter already does. Preserve clear-before-abort identity and order.

## Component ownership and integration

Use two serial component writers in the shared dirty checkout. Backend writer owns backend attachment/projection and Backend tests. UI writer owns panel draft binding/composer/observer, legacy projection and UI tests. They never run concurrently. A subsequent Trellis checker owns in-scope integration fixes and package gates. The parent owns task artifacts, scope decisions and final acceptance.

Capture original target bytes and staged/unstaged patches outside the repository before writers run. No reset, checkout restoration, staging or commit is permitted. No public API or dependency change is expected. Rollback, if needed, must be against this captured task baseline rather than HEAD.
