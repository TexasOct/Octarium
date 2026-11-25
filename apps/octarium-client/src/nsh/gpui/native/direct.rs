//! GPUI owns the attachment, geometry, clipping and platform focus.
use std::{cell::RefCell, ptr::NonNull};

use nsh_platform_gpui::{
    ComponentContext, NativeComponent,
    gpui::{AnyElement, AnyWindowHandle, App, AsyncApp, Bounds, FocusHandle, Focusable, IntoElement, NativeView, Pixels, Window, point, px, size},
};
use nsh_platform_macos::{
    NativeComponent as AppKitComponent,
    objc2::rc::Retained,
    objc2_app_kit::NSView,
};
use serde_json::Value;

use super::{FocusGate, edit, handoff, keyboard};

pub(in super::super) struct Direct {
    attachment: Option<NativeView>,
    keyboard: Option<keyboard::Keyboard>,
    host: Box<dyn AppKitComponent>,
    context: ComponentContext,
    gate: FocusGate,
    blocked: bool,
    placed: bool,
    overlays: Vec<Option<[f32; 4]>>,
}

impl Direct {
    pub(in super::super) fn new(host: Box<dyn AppKitComponent>, context: ComponentContext, gate: FocusGate) -> Self {
        Self { attachment: None, keyboard: None, host, context, gate, blocked: false, placed: false, overlays: Vec::new() }
    }
}

impl NativeComponent for Direct {
    fn render(&mut self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let view = self.attachment.get_or_insert_with(|| {
            let grid = self.host.view();
            // SAFETY: the factory supplies a live, unparented NSView on the main thread.
            // The attachment exclusively owns its placement until dropped.
            let native = unsafe { NativeView::new(NonNull::from(&*grid).cast(), window, cx) }
                .expect("mount AppKit component in GPUI NativeView");
            MOUNTED.with_borrow_mut(|entries| entries.push(Mounted {
                grid: grid.clone(), window: window.window_handle(), app: cx.to_async(), focus: native.focus_handle(cx),
            }));
            self.keyboard = Some(keyboard::Keyboard::new(grid, |_, _| {}));
            native
        });
        edit::install();
        Some(view.clone().into_any_element())
    }

    fn placed(&mut self, bounds: Option<Bounds<Pixels>>) {
        self.placed = bounds.is_some_and(|b| !b.is_empty());
    }

    fn input_overlays(&self) -> Vec<Option<Bounds<Pixels>>> {
        self.overlays.iter().map(|region| region.map(|[x, y, w, h]| Bounds::new(point(px(x), px(y)), size(px(w), px(h))))).collect()
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>, _: &mut Window, _: &mut App) {
        if name == "gpuiInputOverlays" {
            self.overlays = value.and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
            self.context.redraw();
            return;
        }
        if matches!(name, "focusBlocked" | "occluded") {
            self.blocked = value.and_then(Value::as_bool).unwrap_or_default();
        }
        self.host.set_prop(name, value);
    }

    fn command(&mut self, name: &str, args: &Value, window: &mut Window, cx: &mut App) {
        if name == "restoreFocus" {
            if !self.placed || self.blocked || self.gate.blocked() { return; }
            let Some(view) = &self.attachment else { return; };
            window.focus(&view.focus_handle(cx), cx);
        }
        self.host.command(name, args);
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        let grid = self.host.view();
        MOUNTED.with_borrow_mut(|entries| entries.retain(|entry| !std::ptr::eq(&*entry.grid, &*grid)));
        RELEASED.with_borrow_mut(|saved| {
            if saved.as_ref().is_some_and(|(entry, _)| std::ptr::eq(&*entry.grid, &*grid)) { saved.take(); }
        });
        self.keyboard.take();
        self.attachment.take();
    }
}

#[derive(Clone)]
struct Mounted {
    grid: Retained<NSView>,
    window: AnyWindowHandle,
    app: AsyncApp,
    focus: FocusHandle,
}

thread_local! {
    static MOUNTED: RefCell<Vec<Mounted>> = const { RefCell::new(Vec::new()) };
    static RELEASED: RefCell<Option<(Mounted, Retained<NSView>)>> = const { RefCell::new(None) };
}

fn take_on_main() {
    let entries = MOUNTED.with_borrow(Clone::clone);
    for entry in entries {
        let Some(nswindow) = entry.grid.window() else { continue; };
        if !nswindow.isKeyWindow() || entry.grid.isHiddenOrHasHiddenAncestor() { continue; }
        if let Some(responder) = nswindow.firstResponder().and_then(|r| r.downcast::<NSView>().ok())
            .filter(|r| std::ptr::eq(&**r, &*entry.grid) || r.isDescendantOf(&entry.grid)) {
            let mut app = entry.app.clone();
            if entry.window.update(&mut app, |_, window, cx| window.blur(cx)).is_ok() {
                RELEASED.with_borrow_mut(|saved| *saved = Some((entry, responder)));
            }
            return;
        }
    }
}

fn restore_on_main() {
    let Some((entry, responder)) = RELEASED.with_borrow_mut(Option::take) else { return; };
    let Some(nswindow) = entry.grid.window() else { return; };
    if entry.grid.isHiddenOrHasHiddenAncestor() || responder.window().as_deref() != Some(&*nswindow) { return; }
    let entries = MOUNTED.with_borrow(Clone::clone);
    let mut app = entry.app.clone();
    let _ = entry.window.update(&mut app, |_, window, cx| {
        if !entries.iter().any(|other| other.focus.is_focused(window)) {
            window.focus(&entry.focus, cx);
            // The attachment may be an NSScrollView; its actual editor, not
            // the attachment root, was the first responder before the overlay.
            nswindow.makeFirstResponder(Some(&responder));
        }
    });
}

pub(in super::super) fn take_keyboard() { handoff::on_main(take_on_main); }
pub(in super::super) fn restore_keyboard() { handoff::on_main(restore_on_main); }
