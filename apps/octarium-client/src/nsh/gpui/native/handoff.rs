//! A menu opened over a native editor hands the keyboard back to the surface.
//! Kept apart from keyboard.rs, whose routing native-only harnesses compile alone.
use std::{cell::RefCell, ffi::c_void};

use nsh_platform_macos::{
    objc2::{MainThreadMarker, msg_send, rc::Retained, sel},
    objc2_app_kit::{NSResponder, NSView, NSWindow},
};

unsafe extern "C" {
    /// libdispatch's main queue (`dispatch_get_main_queue()` is this address).
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

thread_local! {
    /// Views of the mounted native hosts: a menu that opens over one of them
    /// must find the host that holds the window's keyboard.
    static MOUNTED: RefCell<Vec<Retained<NSView>>> = const { RefCell::new(Vec::new()) };
    /// The native editor whose keyboard focus was taken for an overlay, if any.
    static RELEASED: RefCell<Option<Retained<NSResponder>>> = const { RefCell::new(None) };
    /// The surface ancestor the keyboard went to instead; only while it still
    /// holds the keyboard does the editor get it back.
    static RELEASED_TO: RefCell<Option<Retained<NSView>>> = const { RefCell::new(None) };
}

pub(super) fn mounted(view: Retained<NSView>) {
    MOUNTED.with_borrow_mut(|mounted| mounted.push(view));
}

pub(super) fn unmounted(view: &NSView) {
    MOUNTED.with_borrow_mut(|mounted| mounted.retain(|held| !std::ptr::eq(&**held, view)));
}

/// A menu's field must receive keys while a native editor it floats over holds
/// the window's first responder. AppKit refuses a click handoff to the surface
/// root while an editor is first responder, so this resigns the editor first
/// (then the surface accepts), and gives first responder to the surface view
/// that takes composed text: an input method inserts through the window's
/// first responder, so it must be GPUI's view rather than a plain attachment.
pub(super) fn release_to_surface() {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let hosts = MOUNTED.with_borrow(Clone::clone);
    for host in hosts {
        let Some(window) = host.window() else {
            continue;
        };
        let Some(first) = window.firstResponder() else {
            continue;
        };
        let Some(view) = first.downcast_ref::<NSView>() else {
            continue;
        };
        if !view.isDescendantOf(&host) {
            continue;
        }
        window.makeFirstResponder(None);
        if let Some(target) = composed_text_view(&host, &window) {
            RELEASED.with_borrow_mut(|released| {
                released.get_or_insert(first.clone());
            });
            RELEASED_TO.with_borrow_mut(|released_to| {
                released_to.get_or_insert(target);
            });
            return;
        }
        // SAFETY: NSView's superview accessor on the main thread.
        let mut ancestor = unsafe { host.superview() };
        while let Some(view) = ancestor {
            let responder: &NSResponder = &view;
            if window.makeFirstResponder(Some(responder)) {
                RELEASED.with_borrow_mut(|released| {
                    released.get_or_insert(first.clone());
                });
                RELEASED_TO.with_borrow_mut(|released_to| {
                    released_to.get_or_insert(view);
                });
                break;
            }
            // SAFETY: as above.
            ancestor = unsafe { view.superview() };
        }
        return;
    }
}

/// Makes the nearest ancestor that accepts composed text the first responder,
/// so an input method has somewhere to insert while the menu's field is focused.
fn composed_text_view(host: &NSView, window: &NSWindow) -> Option<Retained<NSView>> {
    // SAFETY: NSView's superview accessor on the main thread.
    let mut ancestor = unsafe { host.superview() };
    while let Some(view) = ancestor {
        // SAFETY: asking a live main-thread view for the input-method selector,
        // then handing it the keyboard only when it accepts.
        let composes: bool = unsafe {
            msg_send![&*view, respondsToSelector: sel!(setMarkedText:selectedRange:replacementRange:)]
        };
        if composes && window.makeFirstResponder(Some(&view)) {
            return Some(view);
        }
        // SAFETY: as above.
        ancestor = unsafe { view.superview() };
    }
    None
}

/// Returns the keyboard to the editor [`release_to_surface`] took it from, as
/// long as nothing moved it since and the editor is still there.
fn give_back_to_editor() {
    let Some(editor) = RELEASED.with_borrow_mut(Option::take) else {
        return;
    };
    let released_to = RELEASED_TO.with_borrow_mut(Option::take);
    let Some(view) = editor.downcast_ref::<NSView>() else {
        return;
    };
    let Some(window) = view.window() else {
        return;
    };
    if view.isHiddenOrHasHiddenAncestor() {
        return;
    }
    // Only a keyboard nobody moved since the handoff goes back: a terminal the
    // user clicked keeps it, and an editor the user focused is left alone.
    let holds_it = released_to.as_deref().is_some_and(|root| {
        window.firstResponder().as_deref().is_some_and(|current| {
            std::ptr::eq(
                root as *const NSView as *const (),
                current as *const NSResponder as *const (),
            )
        })
    });
    if !holds_it {
        return;
    }
    window.makeFirstResponder(Some(&editor));
}

/// [`give_back_to_editor`] on the main thread, after the close that asked for it.
pub(super) fn give_back_on_main() {
    on_main(give_back_work);
}

extern "C" fn give_back_work(_: *mut c_void) {
    give_back_to_editor();
}

/// [`release_to_surface`] on the main thread. Menus are placed on the engine
/// thread, where AppKit's first responder cannot be changed, and the host views
/// [`MOUNTED`] holds belong to the main thread.
pub(super) fn release_on_main() {
    on_main(release_work);
}

extern "C" fn release_work(_: *mut c_void) {
    release_to_surface();
}

fn on_main(work: extern "C" fn(*mut c_void)) {
    // SAFETY: the main queue is a process-wide libdispatch object, and `work`
    // ignores its null context and runs once on the main thread.
    unsafe {
        dispatch_async_f(
            std::ptr::addr_of!(_dispatch_main_q).cast(),
            std::ptr::null_mut(),
            work,
        );
    }
}
