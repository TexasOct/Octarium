//! Desktop commands for one independently retained selection participant.

use super::Slot;
use gpui_kit::base::{TextSelection, TextSelectionHandle, TextSelectionRun, input::SelectAll};
use gpui_kit::{
    App, FocusHandle, Global, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _,
    Styled as _, div,
};
use std::{cell::RefCell, rc::Rc};

const CONTEXT: &str = "SessionDetailText";

struct CommandBindings;
impl Global for CommandBindings {}

pub(super) fn focus_for(handle: &TextSelectionHandle, cx: &mut App) -> FocusHandle {
    if !cx.has_global::<CommandBindings>() {
        cx.bind_keys([
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-a", SelectAll, Some(CONTEXT)),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        ]);
        cx.set_global(CommandBindings);
    }
    let focus = cx.focus_handle();
    let participant_focus = focus.clone();
    handle.focus_with(move |window, cx| participant_focus.focus(window, cx), cx);
    focus
}

pub(super) fn install_copy(slot: &Rc<RefCell<Slot>>, cx: &mut App) {
    let handle = slot.borrow().handle.clone();
    let owner = Rc::downgrade(slot);
    handle.copy_with(
        move |cx| {
            let Some(slot) = owner.upgrade() else {
                return String::new();
            };
            let (source, handle, geometry) = {
                let slot = slot.borrow();
                (
                    slot.source.clone(),
                    slot.handle.clone(),
                    slot.copy_geometry.clone(),
                )
            };
            if handle.has_local_selection(cx) {
                return source.to_string();
            }
            let Some((layout, bounds)) = geometry else {
                return String::new();
            };
            let projection =
                handle.update_runs(&[TextSelectionRun::new(source.clone(), layout, bounds)], cx);
            projection
                .ranges()
                .iter()
                .flatten()
                .map(|range| &source[range.clone()])
                .collect()
        },
        cx,
    );
}

pub(super) fn scope(
    focus: FocusHandle,
    handle: TextSelectionHandle,
    child: impl IntoElement,
) -> impl IntoElement {
    div()
        .id(format!("retained-text-commands-{:?}", handle.entity_id()))
        .min_w_0()
        .w_full()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .capture_action(move |_: &SelectAll, window, cx| {
            TextSelection::clear(window, cx);
            handle.set_local_selection(true, cx);
            window.refresh();
            cx.stop_propagation();
        })
        .child(child)
}
