//! Desktop commands for one independently retained selection participant.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    App, ClipboardItem, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _,
    base::{TextSelection, TextSelectionHandle, TextSelectionRun, input::SelectAll},
    div,
};
use octarium_component::shortcuts::{self, RETAINED_TEXT_CONTEXT};

use super::Slot;

pub(super) fn focus_for(handle: &TextSelectionHandle, cx: &mut App) -> FocusHandle {
    shortcuts::init(cx);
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
            let (source, copy_source, handle, geometry) = {
                let slot = slot.borrow();
                (
                    slot.source.clone(),
                    slot.copy_source.clone(),
                    slot.handle.clone(),
                    slot.copy_geometry.clone(),
                )
            };
            if handle.has_local_selection(cx) {
                return copy_source.to_string();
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
        .key_context(RETAINED_TEXT_CONTEXT)
        // A rich-text ancestor's bubble Copy trims whitespace. This leaf owns
        // the source selection, so capture first and preserve its exact bytes.
        .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
            let text = TextSelection::selected_text(window, cx);
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.stop_propagation();
            }
        })
        .capture_action(move |_: &SelectAll, window, cx| {
            TextSelection::clear(window, cx);
            handle.set_local_selection(true, cx);
            window.refresh();
            cx.stop_propagation();
        })
        .child(child)
}
