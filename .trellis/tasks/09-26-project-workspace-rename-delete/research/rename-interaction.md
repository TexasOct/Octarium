# Rename interaction research

## Findings

The Project and Workspace Rename popup handlers currently call `WeakEntity::update_in` from a callback that already receives `window`, then discard the result. In the locked `gpui-pre 0.3.5`, native input dispatch has the window on the update stack; `App::with_window` returns `None` for a window already being updated. Thus `update_in` fails with `entity has no current window`, so `begin_project_rename` / `begin_workspace_rename` never run and the popup simply closes. This explains the unconnected actual menu interaction despite existing direct-call tests.

Use `WeakEntity::update(cx, |view, cx| ...)` in the popup callback and capture/use the supplied `window` inside the closure to call `begin_*_rename`. Apply to both menu items. The existing `begin_row_rename` synchronous `InputState::focus` should survive popup dismissal: locked popup dismissal does not restore focus if focus moved outside the menu; popover restoration only occurs while its own focus scope retains focus. Avoid adding deferred focus without a failing regression test.

`begin_row_rename` pre-fills and focuses but does not select the text. Call `input.select_all(window, cx)` after focusing so immediate typing replaces the old name.

## Source evidence

- Project callback: `src/ui/workspace/navigator.rs` around 161-173.
- Workspace callback: `src/ui/workspace/navigator.rs` around 307-321.
- Input creation/focus: `src/ui/workspace/navigator.rs` around 535-563.
- Input dispatch and window update-stack guard: locked `gpui-pre-0.3.5/src/window.rs` around 1930-1936, `src/app.rs` around 1898-1924.
- `WeakEntity::update_in` calls `cx.with_window`: locked `gpui-pre-0.3.5/src/app/entity_map.rs` around 792-804.
- Popup handler before dismissal and focus restoration: locked `gpui-component-0.6.4/src/menu/popup_menu.rs` around 859-885, 1055-1073; enclosing popover focus restoration `gpui-base-0.6.4/src/popover.rs` around 119-129.
- Input selection API: locked `gpui-base-0.6.4/src/input/base/state.rs` around 1255-1260 and 2835-2840.

## Test recommendation

Extend `src/ui/app/tests/workspace.rs::navigator_row_rename_validates_persists_and_cancels` or add focused tests to click the actual Project/Workspace menu buttons, select Rename from `popup-menu`, assert inline input target, then type/press Enter without refocusing. Also cover Cancel and invalid-name retention. This catches the broken callback and any focus regression. No runtime reproduction was performed during source research.

## Deletion scope verification

Active Project deletion uses workspace switch draft capture, then releases resources; it does not invoke per-file Save/Discard/Cancel prompts. The existing session cancellation test covers the user-cancel path. Do not add speculative file-close-cancel behavior to this task. Keep cascade metadata deletion and no-filesystem-deletion invariants.
