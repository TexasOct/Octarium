//! Keep native navigation out of GPUIView's competing input context.
use std::ptr::NonNull;

use block2::RcBlock;
use nsh_platform_macos::{
    objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject},
    objc2_app_kit::{NSEvent, NSEventMask, NSTextView, NSView},
};

/// Owned by exactly one mounted native subtree, removed before detaching it.
pub(super) struct Keyboard(Retained<AnyObject>);

impl Keyboard {
    pub(super) fn new(view: Retained<NSView>) -> Self {
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit's local monitor supplies a live event on the main thread.
            let event_ref = unsafe { event.as_ref() };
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
                    NSEventMask::KeyDown,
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
    // This workaround is for the retained TextKit editor, not terminal views
    // or NSH/GPUI controls, whose navigation keeps its existing dispatch.
    let Some(view) = responder.downcast_ref::<NSTextView>() else {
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
