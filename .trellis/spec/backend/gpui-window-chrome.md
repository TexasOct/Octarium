# GPUI Window Chrome

## Scope

Use this contract when changing native window options, pane headers, or window controls in `crates/minipi-ui/src/ui/shell/chrome.rs`, `crates/minipi-ui/src/ui/shell/layout.rs`, and `crates/minipi-ui/src/ui/launch.rs`. The public `crates/minipi-ui/src/ui.rs` remains a facade. The application has no extra global title-bar row: Sessions, Conversation, and Workspace headers share the top edge.

The project currently locks `gpui-kit`, `gpui-component` and registry `gpui-base`
to 0.7.0, and `gpui-pre` to 0.3.7. Preserve the exact UI dev dependency with
`test-support`; see [Directory Structure](./directory-structure.md). Check the
locked dependency source again before changing these APIs after an upgrade.

## Window and placement contract

- `app_window_options()` uses `gpui_kit::component::TitleBar::window_options()` on macOS and Windows, and `WindowOptions::default()` elsewhere. The former hides the native title-bar background and enables app-owned movement on macOS.
- `ChromePlacement::for_workspace_shell(navigator_visible, files_visible)` assigns the macOS traffic-light inset to Sessions when the navigator is visible, otherwise Conversation. Windows controls belong to Workspace when Files are visible, otherwise Conversation. Conversation always remains visible.
- Keep the macOS traffic-light inset clear of application controls. Never insert a banner above these headers; render error and background notices below the Conversation header.
- Only the dedicated flexible spacer in a header is a window-drag region. The Workspace pane renders its own top spacer when Files are visible. Do not mark a whole header, button, resize handle, text input, or session row as draggable chrome.

## Platform input behavior

| Platform | Spacer | Window controls |
| --- | --- | --- |
| macOS | Arm on left press; call `Window::start_window_move()` only after movement while the left button remains pressed; disarm on release, release outside, or a new press outside the spacer; call `Window::titlebar_double_click()` on double click. Keep the spacer visually inert on hover. | Keep native traffic lights unobstructed. |
| Windows | Use `WindowControlArea::Drag` for native `HTCAPTION` hit testing. | Mark Min, Max, and Close hit regions with their corresponding `WindowControlArea`; show Restore when maximized. Do not add competing click handlers. |
| Linux | Spacer only affects layout. | Retain default window decorations and native controls. |

The historical GPUI 0.3.5 observation was that `on_mouse_exit` means the pointer left the **window**, not the element. Keep the current spacer handlers and their regression tests: `on_mouse_move` runs in the bubble phase only while the spacer is hovered; movement while the left button is held is enough to initiate native movement. Use `on_mouse_up_out` for release outside the hitbox and `on_mouse_down_out` to clear stale drag state when the next press begins elsewhere. A hover-exit handler can disarm before the first move callback when the pointer crosses the spacer edge, so omit it from this path.

## Narrow headers

Pane widths can shrink while platform control widths remain fixed. Make header titles shrinkable with `min_w_0().truncate()` and keep button groups and native controls non-shrinking. The header drag spacer reserves at least 136 px on macOS and 48 px on Windows. The Sessions header removes right padding when it owns the macOS 80 px traffic-light inset; a visible Windows control group sits at the top and outer right edge without vertical or right header padding.

## Verification

- Unit-test all four Sessions/Workspace visibility combinations against `ChromePlacement` and confirm target-specific window options.
- Run the workspace formatter, all-target check, strict Clippy and tests in [Directory Structure](./directory-structure.md). A Cargo build lock or timeout is inconclusive, not a pass or a code failure.
- On macOS, test dragging each available spacer, double click, traffic lights, buttons, banners, pane resizing, session sorting, and narrow sidebars. The flexible spacer is at least 136 px wide.
- On Windows, repeat the same interactions and inspect the Min/Max/Restore/Close hitboxes at minimum pane widths, maximized and fullscreen. A macOS build cannot prove Windows native hit testing.
