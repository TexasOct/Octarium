# GPUI Window Chrome

[UI contracts](../../docs/spec/ui/README.md) · [Spec index](../README.md)

## Scope

Use this contract when changing native window options or shell controls in `crates/ui-shell/src/chrome.rs` and `crates/ui-shell/src/view.rs`. The shell owns the single window-wide top band; production Dock tabs stay with their panes below it. The current visual target is `docs/previews/visual-languages-20261025/` with the Quiet overrides. Browser frame dimensions are reference material, not native window-placement rules.

The project currently locks `gpui-kit`, `gpui-component` and registry `gpui-base`
to 0.8.1, and `gpui-pre` to 0.3.10. Preserve the exact UI dev dependency with
`test-support`; see [Directory Structure](../../docs/spec/architecture/directory-structure.md). Check the
locked dependency source again before changing these APIs after an upgrade.

## Window and placement contract

- `app_window_options()` uses `gpui_kit::component::TitleBar::window_options()` on macOS and Windows, and `WindowOptions::default()` elsewhere. The former hides the native title-bar background and enables app-owned movement on macOS. On macOS it also overrides `traffic_light_position` so the three window buttons share the native band's usable control-row centre line, excluding its bottom hairline. The vertical origin is `centre - 7` because AppKit's standard window-button frame is 14 pt tall. GPUI sizes the native container from this actual frame height plus twice the configured vertical inset; do not substitute a 20 pt control-slot height. Keep `MACOS_TRAFFIC_LIGHT_X` at the kit's 9 and derive the vertical origin from the native band when its geometry changes.
- The whole-window 42 px top band contains the Octarium brand, left drawer toggle, real project/workspace context, dedicated flexible drag region and right drawer toggle. Dock tab bands and the right drawer heading remain below it in their own resizable columns; do not duplicate the production Dock strip. Both drawer toggles stay available when their drawer is closed. Reserve the macOS traffic-light inset outside fullscreen regardless of navigator visibility.
- Keep the macOS traffic-light inset clear of application controls. Errors float as the shell toast stack in the window's bottom-right corner (see [UI module guidelines](../../docs/spec/ui/ui-module-guidelines.md)); never insert a banner above these headers, and render only the derived background-input notice below the Conversation header.
- Only the dedicated flexible spacer in the whole-window top band is a window-drag region. There is one, `conversation-window-drag-region`. The right drawer is a continuous resizable column below its own heading. Do not mark the menu, a whole header, button, resize handle, text input, or session row as draggable chrome.
- The top band has no create-session plus or settings button. Host creation controls remain in their existing owners. The labeled Settings action emits `ShellAction::OpenSettings` from a fixed footer at the bottom of the left drawer. With that drawer closed, reopen it to reach the footer; the footer does not move into workspace chrome.
- The top band shows the brand plus the real owning project and active workspace from the window-owned navigator's registry projection. Workspace selection and rename refresh this context; session selection does not change it. With no active workspace the existing `Octarium` fallback remains. Project and workspace labels use separate bounded, shrinkable allocations with full accessible names. Do not invent a branch or replace workspace context with the selected session.
- On macOS, `Window::is_fullscreen()` releases the traffic-light inset but keeps the window-wide top band and aligned columns below it. It does not move projects into a different per-column header space. Leaving fullscreen restores native clearance. Navigator, footer, scroll state and pane-slot identities remain retained through both transitions.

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
flex basis. `ShellView::render` compares the state's sizes against
`ShellPanelPreferences` and calls `ResizableState::resize_panel` to put every visible
drawer back, letting the conversation pane absorb the difference. Keep that restore.

Skip the restore while a divider handle is pressed or dragging. `ShellView::divider_held`
records whether any handle's `ResizeHandleContext::is_active` was true in the last layout,
because `ResizableState::resizing_panel_ix` is private. The group draws one handle per
divider, so the appearance callback must not overwrite the flag: `ShellView::render`
snapshots the previous frame's value, clears the flag, and each callback ORs its own
state into it. A plain overwrite let the resting right handle clear the flag the dragged
left handle had just set, and the restore then snapped the rail back every frame, which
is the locked-drawer regression. `on_resize` is the only path that writes drawer widths
into the preferences and it fires on drag-end, so the restore never persists a rescaled
value. `workspace_header_and_drawer_menu_follow_live_divider_widths` holds each
divider through intermediate frames, checks actual size changes and header/content
alignment, then verifies drag-end persistence. Both headers inherit their own
panel's live width; neither uses persisted widths to simulate its position.

## Narrow headers

Pane widths can shrink while platform control widths remain fixed. Make header titles shrinkable with `min_w_0().truncate()` and keep button groups and native controls non-shrinking. The single drag spacer reserves at least 88 px on macOS and 48 px on Windows. The navigator has a 280 px minimum and the center pane a 480 px minimum; its settings footer is outside the scrollable navigation content.

## Header controls and spacing

The native whole-window band reserves `MAIN_CHROME_HEIGHT` (42 px). The resizable
columns begin directly below it without an extra card gutter or top step. Dock
tab bands and the drawer heading own their lower control rows and fine boundaries.
Keep the native traffic-light positioning relation; the browser's frame or band
height is not a replacement for the platform contract.

Centre the brand, project/workspace labels and both drawer toggles in the usable
native row above the single bottom hairline. They have symmetric vertical
clearance within that row; do not add a one-sided top step. The native band stays
42px and the Dock's independently scaled height does not move its centre line.

The navigator uses compact project headings and workspace rows with stable icon,
label and trailing-action lanes. Active workspaces use accent selection; the
project count means real workspaces, not session count. The localized Workspaces
heading and labeled Settings footer share the navigation hierarchy. Preserve
long-label containment and the existing rename/menu callbacks; no nonfunctional
search field or fabricated branch/count is added to imitate preview data.

The drawer's inset choice and flexible content share one continuous column.
Its heading sits below global chrome, aligned to the production Dock control band;
there are no sibling menu/content cards or decorative gap. Native window controls
remain with the whole-window top band. Neither drawer content nor the navigation
footer becomes a draggable region.

The left toggle (`toggle-sessions`) updates `ShellPanelPreferences::session_visible` and swaps `IconName::PanelLeftClose` for `PanelLeftOpen`. The files toggle (`toggle-workspace-files`) mirrors it with `PanelRightClose` / `PanelRightOpen`. Neither toggle takes `.selected()` or `.toggled()`: the paired icons carry the state. Appearance and language are reached through the footer's unified settings dialog.

## Verification

- Unit-test all four Sessions/Workspace visibility combinations, workspace toggle placement, footer settings actions, and target-specific window options. Verify macOS fullscreen entry and exit release only native traffic-light clearance while retaining the global band, footer, pane slots and navigation state.
- Run the workspace formatter, all-target check, strict Clippy and tests in [Directory Structure](../../docs/spec/architecture/directory-structure.md). A Cargo build lock or timeout is inconclusive, not a pass or a code failure.
- On macOS, test the band's dedicated drag spacer, double click, traffic lights, buttons, pane resizing, session sorting, and narrow sidebars. The spacer is at least 88 px wide. Confirm ordinary-window traffic lights sit level with the header controls; `window_options_match_platform_chrome_strategy` asserts the relation arithmetically, not the literal origin. Virtual fullscreen tests prove layout decisions; actual desktop transitions require separate observation.
- On Windows, repeat the same interactions and inspect the Min/Max/Restore/Close hitboxes at minimum pane widths, maximized and fullscreen. A macOS build cannot prove Windows native hit testing.
