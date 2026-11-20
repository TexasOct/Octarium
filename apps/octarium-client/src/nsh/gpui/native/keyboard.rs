//! Keep native navigation out of GPUIView's competing input context.
use std::ptr::NonNull;

use block2::RcBlock;
use nsh_platform_macos::{
    objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject},
    objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSView},
};

/// Owned by exactly one mounted native subtree, removed before detaching it.
pub(super) struct Keyboard(Retained<AnyObject>);

impl Keyboard {
    pub(super) fn new(
        view: Retained<NSView>,
        on_click: impl Fn(&NSView, &NSEvent) + 'static,
    ) -> Self {
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit's local monitor supplies a live event on the main thread.
            let event_ref = unsafe { event.as_ref() };
            if event_ref.r#type() == NSEventType::LeftMouseDown {
                on_click(&view, event_ref);
                // Keep stock hit testing, caret placement and selection intact.
                return event.as_ptr();
            }
            if route(&view, event_ref) {
                std::ptr::null_mut()
            } else {
                event.as_ptr()
            }
        });
        // SAFETY: the callback returns its borrowed event or null. AppKit copies
        // the block; our monitor token removes it before releasing the native host.
        Self(
            unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                    NSEventMask::KeyDown | NSEventMask::LeftMouseDown,
                    &handler,
                )
            }
            .expect("native navigation keyboard monitor"),
        )
    }
}

pub(super) fn route(host: &NSView, event: &NSEvent) -> bool {
    // Only navigation keys: menu equivalents (notably Command-V) and printable
    // input retain their normal AppKit dispatch. Forward the original event,
    // including repeat/modifiers, so TextKit/IME owns movement and selection.
    if !(123..=126).contains(&event.keyCode()) || host.isHiddenOrHasHiddenAncestor() {
        return false;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(window) = host.window() else {
        return false;
    };
    if event.window(mtm).as_deref() != Some(&*window) {
        return false;
    }
    let Some(responder) = window.firstResponder() else {
        return false;
    };
    // Both TextKit editors and the terminal's NSTextInputClient Grid own
    // navigation. Scope by the mounted native subtree, not NSTextView class:
    // otherwise GPUIView consumes terminal arrows before Grid.keyDown runs.
    let Some(view) = responder.downcast_ref::<NSView>() else {
        return false;
    };
    if !view.isDescendantOf(host) {
        return false;
    }
    // NSApplication normally offers function keys to performKeyEquivalent:
    // first. GPUIView can consume them via its own NSTextInputContext, even
    // while this foreign native view is first responder (Left became U+001C).
    // Calling the owning responder directly bypasses only that arbitration.
    responder.keyDown(event);
    true
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        // SAFETY: this is the token returned by addLocalMonitor above.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}
