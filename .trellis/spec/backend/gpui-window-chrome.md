# GPUI Window Chrome

## Scope

Use this contract when changing native window options, pane headers, or window controls in `crates/minipi-ui/src/ui/shell/chrome.rs`, `crates/minipi-ui/src/ui/shell/layout.rs`, and `crates/minipi-ui/src/ui/launch.rs`. The public `crates/minipi-ui/src/ui.rs` remains a facade. The application has no extra global title-bar row: Sessions, Conversation, and Workspace headers share the top edge.

The project currently locks `gpui-kit`, `gpui-component` and registry `gpui-base`
to 0.7.0, and `gpui-pre` to 0.3.7. Preserve the exact UI dev dependency with
`test-support`; see [Directory Structure](./directory-structure.md). Check the
locked dependency source again before changing these APIs after an upgrade.

## Window and placement contract

- `app_window_options()` uses `gpui_kit::component::TitleBar::window_options()` on macOS and Windows, and `WindowOptions::default()` elsewhere. The former hides the native title-bar background and enables app-owned movement on macOS. On macOS it also overrides `traffic_light_position` so the three window buttons share the pane header's control-row centre line. `TitleBar::window_options` passes y = 9, which centres them on a platform title bar; this app's header is taller, so the origin becomes `centre - 10` because AppKit's standard window-button frame is 20 pt tall. Keep `MACOS_TRAFFIC_LIGHT_X` at the kit's 9 and change only the vertical origin when the header geometry changes.
- `ChromePlacement::for_workspace_shell(navigator_visible, files_visible)` assigns the macOS traffic-light inset to Sessions when the navigator is visible, otherwise Conversation. Windows controls belong to Workspace when Files are visible, otherwise Conversation. Conversation always remains visible.
- Keep the macOS traffic-light inset clear of application controls. Errors float as the shell toast stack in the window's bottom-right corner (see [UI module guidelines](./ui-module-guidelines.md)); never insert a banner above these headers, and render only the derived background-input notice below the Conversation header.
- Only the dedicated flexible spacer in a header is a window-drag region. The Sessions and Conversation headers each render one. The Workspace pane renders no header row of its own: its file card starts at the pane inset on every side, and a spacer appears there only alongside native window controls. Do not mark a whole header, button, resize handle, text input, or session row as draggable chrome.

## Platform input behavior

| Platform | Spacer | Window controls |
| --- | --- | --- |
| macOS | Arm on left press; call `Window::start_window_move()` only after movement while the left button remains pressed; disarm on release, release outside, or a new press outside the spacer; call `Window::titlebar_double_click()` on double click. Keep the spacer visually inert on hover. | Keep native traffic lights unobstructed. |
| Windows | Use `WindowControlArea::Drag` for native `HTCAPTION` hit testing. | Mark Min, Max, and Close hit regions with their corresponding `WindowControlArea`; show Restore when maximized. Do not add competing click handlers. |
| Linux | Spacer only affects layout. | Retain default window decorations and native controls. |

The historical GPUI 0.3.5 observation was that `on_mouse_exit` means the pointer left the **window**, not the element. Keep the current spacer handlers and their regression tests: `on_mouse_move` runs in the bubble phase only while the spacer is hovered; movement while the left button is held is enough to initiate native movement. Use `on_mouse_up_out` for release outside the hitbox and `on_mouse_down_out` to clear stale drag state when the next press begins elsewhere. A hover-exit handler can disarm before the first move callback when the pointer crosses the spacer edge, so omit it from this path.

## Shell drawer widths

The shell owns the `main-layout` `ResizableState` instead of letting `h_resizable`
create a private one. When the group's container changes size the kit rescales every
panel proportionally, and a panel's recorded size then overrides the `.size(..)`
passed on later renders. A window resize would therefore move both drawers, and
`.flex_none()` alone does not prevent it because the rescale rewrites each panel's
flex basis. `AppView::render` compares the state's sizes against
`ShellPanelPreferences` and calls `ResizableState::resize_panel` to put every visible
drawer back, letting the conversation pane absorb the difference. Keep that restore;
`a_rescaled_drawer_returns_to_its_persisted_width` drives the same mutation the kit
performs.

Skip the restore while a divider handle is pressed or dragging. `ShellState::divider_held`
records whether any handle's `ResizeHandleContext::is_active` was true in the last layout,
because `ResizableState::resizing_panel_ix` is private. The group draws one handle per
divider, so the appearance callback must not overwrite the flag: `AppView::render`
snapshots the previous frame's value, clears the flag, and each callback ORs its own
state into it. A plain overwrite let the resting right handle clear the flag the dragged
left handle had just set, and the restore then snapped the rail back every frame, which
is the locked-drawer regression. `on_resize` is the only path that writes drawer widths
into the preferences and it fires on drag-end, so the restore never persists a rescaled
value. `dragging_the_divider_still_resizes_a_drawer` guards this.

## Narrow headers

Pane widths can shrink while platform control widths remain fixed. Make header titles shrinkable with `min_w_0().truncate()` and keep button groups and native controls non-shrinking. The header drag spacer reserves at least 88 px on macOS and 48 px on Windows. The Sessions rail is 280 px at its minimum and carries the 80 px traffic-light inset plus two compact controls (appearance and language), which leaves the spacer 96 px there; the Conversation pane is never narrower than 480 px, so its spacer is far larger. A lower floor is acceptable because the spacer is the only draggable chrome and 88 px stays comfortably grabbable. The Sessions header removes right padding when it owns the macOS 80 px traffic-light inset; a visible Windows control group sits at the top and outer right edge without vertical or right header padding.

## Header controls and spacing

All pane headers share the top edge and use `min_h(TITLE_BAR_HEIGHT)` plus `pt(theme::spacing::SM)`, so each renders 42 px tall. Only the top inset is padding inside the row; the matching gap below the controls is supplied by whatever sits under the header. Every pane's content starts 8 px below its header: the conversation dock through its own inset, and the rail through `pt(spacing::SM)` on `workspace-project-list`. Controls are centred in the 34 px content box, which puts them 9 px from the window edge and 9 px from the content below. Header heights must stay equal across panes that draw a header, or the rounded cards under them stop lining up.

The rail also insets its header and list by `spacing::SM`, and each navigator row adds `spacing::XS`, so project and workspace cards sit `spacing::MD` (12 px) from the window edge while the Projects heading sits 20 px in. Keep those navigator insets aligned with `.trellis/previews/workspace-m3-prototype.html`; the prototype is the visual reference for the rail, and a change on one side belongs on the other.

The Workspace pane draws no header row while it hosts no native window controls, so its file card begins at the pane inset instead of below an empty 42 px band. On Windows the row appears to carry Min/Max/Close, and its spacer uses `MACOS_WORKSPACE_DRAG_MIN_WIDTH`. Its card therefore sits 8 px from the pane top on macOS and below the control row on Windows.

The collapsed-rail toggle (`toggle-sessions`) leads the Conversation header, before its drag region, so it keeps its place when the rail collapses. It toggles `ShellPanelPreferences::session_visible` and swaps `IconName::PanelLeftClose` for `PanelLeftOpen`. The rail owns the appearance and language controls; while the rail is collapsed, `render_rail_controls` renders them in the Conversation header so neither becomes unreachable. The files toggle (`toggle-workspace-files`) mirrors it at the right end with `PanelRightClose` / `PanelRightOpen`. Neither toggle takes `.selected()` or `.toggled()`: the paired icons carry the state, and a primary-tinted fill would read worse in one of the two themes.

## Verification

- Unit-test all four Sessions/Workspace visibility combinations against `ChromePlacement` and confirm target-specific window options.
- Run the workspace formatter, all-target check, strict Clippy and tests in [Directory Structure](./directory-structure.md). A Cargo build lock or timeout is inconclusive, not a pass or a code failure.
- On macOS, test dragging each available spacer, double click, traffic lights, buttons, pane resizing, session sorting, and narrow sidebars. The flexible spacer in the Sessions and Conversation headers is at least 88 px wide; the file pane contributes none. Confirm the traffic lights sit level with the header controls; `window_options_match_platform_chrome_strategy` asserts the relation arithmetically, not the literal origin.
- On Windows, repeat the same interactions and inspect the Min/Max/Restore/Close hitboxes at minimum pane widths, maximized and fullscreen. A macOS build cannot prove Windows native hit testing.
