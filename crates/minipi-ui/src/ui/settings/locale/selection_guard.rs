//! Locale controls intercept presses before Base's window selection layer.

use gpui_kit::base::{Root, RootPlugin};
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Element, ElementId, EntityId, GlobalElementId,
    Hitbox, HitboxBehavior, InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton,
    MouseClickEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Subscription,
    Window, div,
};
use std::{cell::RefCell, rc::Rc};

pub(super) type Activation = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlId {
    Trigger(EntityId),
    Choice(EntityId, usize),
}

struct PaintedControl {
    id: ControlId,
    bounds: Bounds<Pixels>,
    hitbox: Hitbox,
    activate: Option<Activation>,
    dismiss: Option<Dismiss>,
}

#[derive(Default)]
struct Frame {
    controls: Vec<PaintedControl>,
    press: Option<(ControlId, MouseDownEvent)>,
}

impl Frame {
    fn target(&self, window: &Window) -> Option<&PaintedControl> {
        let position = window.mouse_position();
        // Select row probes include the stock row's inset in their protected area.
        self.controls
            .iter()
            .rev()
            .find(|control| {
                let (bounds, hovered) = self.hit_area(control, window);
                hovered && bounds.contains(&position)
            })
            .or_else(|| {
                // Kit clips each custom row's hitbox to its content. The surrounding
                // row padding still preserves selection, but never activates a value.
                self.controls.iter().find(|control| {
                    matches!(control.id, ControlId::Choice(_, _))
                        && !control.bounds.contains(&position)
                        && protected_bounds(control.id, control.bounds).contains(&position)
                })
            })
    }

    fn hit_area(&self, control: &PaintedControl, window: &Window) -> (Bounds<Pixels>, bool) {
        (
            protected_bounds(control.id, control.bounds),
            control.hitbox.is_hovered(window),
        )
    }
}

/// Root owns one guard per window. Painted callbacks contain weak app/menu
/// handles; neither the guard nor a pending press retains their entities.
pub(in crate::ui) struct LocaleSelectionGuard {
    frame: Rc<RefCell<Frame>>,
    _activation: Subscription,
}

pub(in crate::ui) fn register(cx: &mut App) {
    Root::register_plugin::<LocaleSelectionGuard>(cx, |window, cx| LocaleSelectionGuard {
        frame: Rc::default(),
        _activation: cx.observe_window_activation(window, |guard, window, _| {
            if !window.is_window_active() {
                guard.frame.borrow_mut().press = None;
            }
        }),
    });
}

impl Render for LocaleSelectionGuard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl RootPlugin for LocaleSelectionGuard {
    fn decorate(
        &self,
        surface: AnyElement,
        _: &Root,
        _: &mut Window,
        _: &mut App,
    ) -> impl IntoElement {
        GuardRoot {
            surface,
            frame: self.frame.clone(),
        }
    }
}

struct GuardRoot {
    surface: AnyElement,
    frame: Rc<RefCell<Frame>>,
}

impl IntoElement for GuardRoot {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for GuardRoot {
    type RequestLayoutState = ();
    type PrepaintState = ();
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
        (self.surface.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.surface.prepaint(window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.frame.borrow_mut().controls.clear();
        let frame = self.frame.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if !phase.capture() {
                return;
            }
            let mut frame = frame.borrow_mut();
            frame.press = None;
            if event.button == MouseButton::Left
                && let Some(target) = frame.target(window)
            {
                frame.press = Some((target.id, event.clone()));
                window.prevent_default();
                cx.stop_propagation();
            } else {
                let dismiss = frame
                    .controls
                    .iter()
                    .filter_map(|control| control.dismiss.clone())
                    .collect::<Vec<_>>();
                drop(frame);
                for dismiss in dismiss {
                    dismiss(window, cx);
                }
                cx.propagate();
            }
        });
        let frame = self.frame.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.capture() && frame.borrow().press.is_some() {
                if event.pressed_button != Some(MouseButton::Left) {
                    frame.borrow_mut().press = None;
                } else {
                    cx.stop_propagation();
                }
            }
        });
        let frame = self.frame.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let mut frame = frame.borrow_mut();
            let Some((id, down)) = frame.press.take() else {
                return;
            };
            let activate = frame
                .target(window)
                .filter(|target| {
                    target.id == id
                        && target.bounds.contains(&down.position)
                        && target.bounds.contains(&event.position)
                })
                .and_then(|target| target.activate.clone());
            drop(frame);
            window.prevent_default();
            cx.stop_propagation();
            if let Some(activate) = activate {
                activate(
                    &ClickEvent::Mouse(MouseClickEvent {
                        down,
                        up: event.clone(),
                    }),
                    window,
                    cx,
                );
            }
        });
        let frame = self.frame.clone();
        window.on_key_event(move |_: &KeyDownEvent, phase, _, _| {
            // Keyboard activation/dismissal supersedes an unfinished pointer
            // press; its later release must not activate the control again.
            if phase.capture() {
                frame.borrow_mut().press = None;
            }
        });
        // Registration precedes the child's TextSelectionLayer paint. Probes
        // below populate this frame with only the controls actually painted.
        self.surface.paint(window, cx);
    }
}

pub(super) fn probe(
    id: ControlId,
    child: impl IntoElement,
    activate: Option<Activation>,
) -> ControlProbe {
    ControlProbe {
        id,
        child: child.into_any_element(),
        activate,
        dismiss: None,
    }
}

pub(super) struct ControlProbe {
    id: ControlId,
    child: AnyElement,
    activate: Option<Activation>,
    dismiss: Option<Dismiss>,
}

impl ControlProbe {
    pub(super) fn on_outside_press(
        mut self,
        dismiss: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.dismiss = Some(Rc::new(dismiss));
        self
    }
}

impl IntoElement for ControlProbe {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for ControlProbe {
    type RequestLayoutState = ();
    type PrepaintState = (Bounds<Pixels>, Hitbox);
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
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
        let bounds = bounds.intersect(&window.content_mask().bounds);
        (
            bounds,
            window.insert_hitbox(protected_bounds(self.id, bounds), HitboxBehavior::Normal),
        )
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(root) = window.root::<Root>().flatten()
            && let Some(guard) = root.read(cx).plugin::<LocaleSelectionGuard>()
        {
            guard
                .read(cx)
                .frame
                .borrow_mut()
                .controls
                .push(PaintedControl {
                    id: self.id,
                    bounds: state.0,
                    hitbox: state.1.clone(),
                    activate: self.activate.clone(),
                    dismiss: self.dismiss.clone(),
                });
        }
        self.child.paint(window, cx);
    }
}

fn protected_bounds(id: ControlId, mut bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    if matches!(id, ControlId::Choice(_, _)) {
        // Kit's searchable row wraps this content with an 8px horizontal inset.
        // Protect the inset and inter-row padding, but activate only content.
        bounds.origin.x -= gpui_kit::px(8.);
        bounds.origin.y -= gpui_kit::px(8.);
        bounds.size.width += gpui_kit::px(16.);
        bounds.size.height += gpui_kit::px(16.);
    }
    bounds
}
