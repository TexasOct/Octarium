# Empty session and focused composer restoration

## Requested behavior

The user reported two failures and explicitly requested repairs:

- A dock-created session with no submitted prompt becomes an unavailable
  `MiniPiSessionPanel` after leaving and re-entering its workspace.
- After application restart, the focused session's input data remains unloaded
  until a message is submitted.

Restoration must mount the saved session tab and hydrate its draft, model,
thinking selection and available settings without submitting a prompt or
starting Pi. Preserve the saved tab selection and workspace ownership.

## Change boundary

Both failures enter through the existing workspace session restoration seam.
Use one implementation owner because restoration, discovery and panel binding
share the same AppView/controller state. The expected owners are
`ui/workspace/files.rs`, `ui/shell/background.rs`, session opening/activation,
and focused app/controller regression tests. Inspect the actual cause before
changing additional owners. Keep runtime startup lazy and retain history/error
semantics for saved sessions; a missing saved file must not silently become a
new conversation. Preserve foreign-session rejection and closed-tab behavior.

This repair does not migrate the typed UI, redesign the composer, change Pi
protocols or complete the parent extraction task. Preserve all existing staged
and unstaged edits. Do not commit, reset, stash, stage or archive this task.

## Validation plan

1. Add focused failing controls at the production restore/activation seam for
   empty dock sessions on workspace re-entry and process restart.
2. Verify focused input hydration before any Send, with restored draft and
   model/thinking plus an actual offline-reader completion. Assert no runtime
   launch and no new history file.
3. Cover delayed catalog arrival, saved history preservation, unavailable
   saved files and unchanged saved tab selection where relevant.
4. Run the new controls and existing startup, persistence, workspace and
   dormant opening tests with serial locked/offline Cargo gates.
5. Obtain independent review of the task-only delta against the captured live
   baseline and record any verification limits.
