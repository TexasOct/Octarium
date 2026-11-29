//! Client-side termination bridge for the pinned GPUI macOS delegate.
use std::{cell::RefCell, mem};

use nsh_platform_macos::{
    objc2::{
        MainThreadMarker, ffi,
        runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Imp, Sel},
        sel,
    },
    objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply},
};

#[derive(Default)]
struct Gate {
    send: Option<Box<dyn Fn() -> bool>>,
    pending: bool,
    approved: bool,
}

impl Gate {
    fn request(&mut self) -> Reply {
        if mem::take(&mut self.approved) {
            self.pending = false;
            return Reply::TerminateNow;
        }
        if !self.pending {
            self.pending = self.send.as_ref().is_some_and(|send| send());
        }
        if self.pending {
            Reply::TerminateCancel
        } else {
            Reply::TerminateNow
        }
    }
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::default();
}

/// Extend the existing delegate without replacing it or overriding a method.
/// Install before AppKit assigns the delegate and caches its optional selectors.
pub(super) fn install(_mtm: MainThreadMarker) -> bool {
    let Some(class) = AnyClass::get(c"GPUIApplicationDelegate") else {
        return false;
    };
    let Some(protocol) = AnyProtocol::get(c"NSApplicationDelegate") else {
        return false;
    };
    let selector = sel!(applicationShouldTerminate:);
    if class.instance_method(selector).is_some() {
        return false;
    }
    // SAFETY: Apple's delegate protocol supplies the encoding of this optional
    // instance method. The implementation below has the same receiver,
    // selector, NSApplication argument and NSUInteger-backed result ABI.
    unsafe {
        let description =
            ffi::protocol_getMethodDescription(protocol, selector, Bool::NO, Bool::YES);
        if description.types.is_null() {
            return false;
        }
        let implementation: unsafe extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> Reply =
            should_terminate;
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            mem::transmute::<_, Imp>(implementation),
            description.types,
        )
        .as_bool()
    }
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &NSApplication) -> Reply {
    GATE.with(|gate| gate.borrow_mut().request())
}

pub(in crate::nsh) fn bind(send: impl Fn() -> bool + 'static) {
    GATE.with(|gate| gate.borrow_mut().send = Some(Box::new(send)));
}

pub(in crate::nsh) fn cancel() {
    GATE.with(|gate| gate.borrow_mut().pending = false);
}

pub(in crate::nsh) fn approve() {
    GATE.with(|gate| gate.borrow_mut().approved = true);
}

pub(super) fn clear() {
    GATE.with(|gate| *gate.borrow_mut() = Gate::default());
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use super::*;

    #[test]
    fn native_quit_coalesces_until_cancel_or_single_approval() {
        let mut gate = Gate::default();
        assert_eq!(gate.request(), Reply::TerminateNow);
        let requests = Rc::new(Cell::new(0));
        let count = requests.clone();
        gate.send = Some(Box::new(move || {
            count.set(count.get() + 1);
            true
        }));
        assert_eq!(gate.request(), Reply::TerminateCancel);
        assert_eq!(gate.request(), Reply::TerminateCancel);
        assert_eq!(requests.get(), 1);
        gate.pending = false;
        assert_eq!(gate.request(), Reply::TerminateCancel);
        assert_eq!(requests.get(), 2);
        gate.approved = true;
        assert_eq!(gate.request(), Reply::TerminateNow);
        assert_eq!(gate.request(), Reply::TerminateCancel);
        assert_eq!(requests.get(), 3);
    }
}
