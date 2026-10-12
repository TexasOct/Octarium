//! Retained keyboard focus for composer setting controls.

use gpui_kit::base::actions::Confirm;
use gpui_kit::{
    App, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Window, div,
};

/// Wrap a configured control without changing its stock pointer/popover behavior.
///
/// The caller supplies stable wrapper and control identities, the announced name,
/// current expanded state, and its retained focus handle. Confirm is consumed
/// once at this focus node before invoking the caller's eligibility/open policy.
/// The returned div permits caller-owned Cancel capture and focus restoration.
/// Button styling, menu/list content, and overlay dismissal remain on `control`.
#[allow(dead_code)] // Registered foundation; production migration awaits user confirmation.
pub(super) fn setting_trigger(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    expanded: bool,
    focus: &FocusHandle,
    control: impl IntoElement,
    confirm: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .aria_expanded(expanded)
        .track_focus(focus)
        .key_context("Popover")
        .on_action(move |_: &Confirm, window, cx| {
            cx.stop_propagation();
            confirm(window, cx);
        })
        .child(control)
}

#[cfg(test)]
mod tests;
