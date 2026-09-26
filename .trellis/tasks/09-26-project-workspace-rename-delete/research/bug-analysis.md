# Rename menu regression analysis

## Root cause

The row editor and metadata paths existed and passed tests that called `begin_*_rename` directly. The real popup callback used `WeakEntity::update_in` while already holding a mutable window. The locked GPUI implementation attempts to resolve/re-enter that window and returns an error while it is on the update stack. Dropping the result made the menu close without opening the editor. The Project removal menu and confirmation callback had the same issue.

This combines a missing callback contract with a test coverage gap. Compilation alone cannot catch it because the callback's result is fallible and explicitly discarded.

## Fix and prevention

- Use `WeakEntity::update` with the callback-provided `Window` in the two Rename handlers, Project removal menu handler, and dialog OK handler.
- Focus and select the prefilled row name; preserve existing popup focus ordering.
- Test actual menu-item activation and immediate typing without corrective focus, then assert the name and persistence.
- Test Project removal through the menu, confirmation, and OK action, alongside the active-resource cancellation path and storage preservation invariants.
- Capture the window-bearing callback rule in `.trellis/spec/backend/ui-module-guidelines.md` and the reusable `gpui-popup-command-regression` project skill.

## Scope

No global replacement of `update_in` is justified: asynchronous tasks that do not already hold the window need their own context. This task preserves the existing cascade and workspace resource-release protocol. There is no confirmed per-file Save/Discard cancellation defect on the Project removal path, which uses draft capture.
