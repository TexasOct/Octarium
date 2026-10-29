//! Independent reading panes over Kit 0.7's window-level selection.
//!
//! Kit reserves the active scope for dialogs/sheets and resets ordinary content
//! to Default each Root frame. Keep the current pane in Default and park sibling
//! registrations in opaque scopes. On transfer, replay the original press only
//! after a fresh paint has registered the new scopes (never a second click).
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, PlatformInput, RenderOnce, Window, WindowId,
    base::{ElementExt as _, TextSelection, TextSelectionScopeId},
    component::WindowExt as _,
};

#[cfg(test)]
mod tests;

#[derive(Default)]
struct Windows(HashMap<WindowId, Weak<RefCell<State>>>);
impl Global for Windows {}
struct Pending {
    target: TextSelectionScopeId,
    events: Vec<PlatformInput>,
    scheduled: bool,
    revision: u64,
}
struct State {
    active: TextSelectionScopeId,
    pending: Option<Pending>,
    revision: u64,
}

/// Retain once in the pane owner. Immutable content/documents remain shareable;
/// only the window's active selection domain is coordinated here.
#[derive(Clone)]
pub struct PaneSelection {
    id: TextSelectionScopeId,
    state: Rc<RefCell<State>>,
    lifetime: Rc<()>,
}
impl Drop for PaneSelection {
    fn drop(&mut self) {
        if Rc::strong_count(&self.lifetime) == 1 {
            let mut state = self.state.borrow_mut();
            if state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.target == self.id)
            {
                state.pending = None;
            }
        }
    }
}
impl PaneSelection {
    pub fn new(window: &Window, cx: &mut App) -> Self {
        if !cx.has_global::<Windows>() {
            cx.set_global(Windows::default());
        }
        let id = TextSelectionScopeId::new();
        let windows = &mut cx.global_mut::<Windows>().0;
        windows.retain(|_, state| state.strong_count() > 0);
        let state = windows
            .entry(window.window_handle().window_id())
            .or_default();
        let owner = state.upgrade().unwrap_or_else(|| {
            let owner = Rc::new(RefCell::new(State {
                active: id,
                pending: None,
                revision: 0,
            }));
            *state = Rc::downgrade(&owner);
            owner
        });
        Self {
            id,
            state: owner,
            lifetime: Rc::new(()),
        }
    }
    pub fn wrap<E: IntoElement + gpui_kit::ParentElement + 'static>(
        &self,
        child: E,
    ) -> impl IntoElement {
        Pane {
            owner: self.clone(),
            child,
        }
    }
}
#[derive(IntoElement)]
struct Pane<E: IntoElement + gpui_kit::ParentElement + 'static> {
    owner: PaneSelection,
    child: E,
}
impl<E: IntoElement + gpui_kit::ParentElement + 'static> RenderOnce for Pane<E> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let scope = if self.owner.state.borrow().active == self.owner.id {
            TextSelectionScopeId::default()
        } else {
            self.owner.id
        };
        Surface {
            owner: self.owner,
            child: self.child.text_selection_scope(scope).into_any_element(),
        }
    }
}
fn overlay_active(window: &mut Window, cx: &mut App) -> bool {
    window.root::<gpui_kit::base::Root>().flatten().is_some()
        && (window.has_active_dialog(cx) || window.has_active_sheet(cx))
}

struct Surface {
    owner: PaneSelection,
    child: AnyElement,
}
impl IntoElement for Surface {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Surface {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        hitbox
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let owner = self.owner.clone();
        let hitbox = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if !phase.capture()
                || event.button != MouseButton::Left
                || !hitbox.is_hovered(window)
                || overlay_active(window, cx)
            {
                return;
            }
            let transfer = {
                let mut state = owner.state.borrow_mut();
                if state.active == owner.id && state.pending.is_none() {
                    false
                } else {
                    state.active = owner.id;
                    state.revision = state.revision.wrapping_add(1);
                    let revision = state.revision;
                    state.pending = Some(Pending {
                        target: owner.id,
                        events: vec![PlatformInput::MouseDown(event.clone())],
                        scheduled: false,
                        revision,
                    });
                    true
                }
            };
            if transfer {
                TextSelection::clear(window, cx);
                window.refresh();
                cx.stop_propagation();
            }
        });
        let owner = self.owner.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if overlay_active(window, cx) {
                owner.state.borrow_mut().pending = None;
                return;
            }
            if phase.capture()
                && let Some(pending) = owner.state.borrow_mut().pending.as_mut()
                && pending.target == owner.id
            {
                if matches!(pending.events.last(), Some(PlatformInput::MouseMove(_))) {
                    pending.events.pop();
                }
                pending.events.push(PlatformInput::MouseMove(event.clone()));
                cx.stop_propagation();
            }
        });
        let owner = self.owner.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if overlay_active(window, cx) {
                owner.state.borrow_mut().pending = None;
                return;
            }
            if phase.capture()
                && event.button == MouseButton::Left
                && let Some(pending) = owner.state.borrow_mut().pending.as_mut()
                && pending.target == owner.id
            {
                pending.events.push(PlatformInput::MouseUp(event.clone()));
                cx.stop_propagation();
            }
        });
        self.child.paint(window, cx);
        let scheduled = {
            let mut state = self.owner.state.borrow_mut();
            state.pending.as_mut().is_some_and(|pending| {
                if pending.target != self.owner.id || pending.scheduled {
                    false
                } else {
                    pending.scheduled = true;
                    true
                }
            })
        };
        if scheduled {
            let owner = self.owner.clone();
            let revision = owner
                .state
                .borrow()
                .pending
                .as_ref()
                .map(|pending| pending.revision);
            window.defer(cx, move |window, cx| {
                let pending = {
                    let mut state = owner.state.borrow_mut();
                    if state.pending.as_ref().is_some_and(|pending| {
                        pending.target == owner.id && Some(pending.revision) == revision
                    }) {
                        state.pending.take()
                    } else {
                        None
                    }
                };
                if let Some(pending) = pending
                    && pending.target == owner.id
                    && !overlay_active(window, cx)
                {
                    for event in pending.events {
                        window.dispatch_event(event, cx);
                    }
                }
            });
        }
    }
}
