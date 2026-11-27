//! The embedding app's menu bar.
//!
//! This backend draws no tray of its own: a system tray is a platform surface a
//! host application owns, so the app installs a [`TrayHost`] here and receives
//! the tray the core published. A host that installs none simply has no tray.
use std::{cell::RefCell, rc::Rc};

use nsh_core::desktop::Tray;

/// Reports a tray selection back into the app by menu item id.
pub type TraySelect = Box<dyn Fn(u32)>;

/// What the host app must implement to show the app's tray.
pub trait TrayHost {
    /// Replace the tray with `tray`, or remove it when `None`. `select` reports
    /// a selection back into the app, and may be kept for as long as the tray is
    /// shown.
    fn set_tray(&self, tray: Option<Tray>, select: TraySelect);
}

thread_local! {
    static HOST: RefCell<Option<Rc<dyn TrayHost>>> = const { RefCell::new(None) };
}

/// Install the app's tray implementation. Main thread only; a later call
/// replaces the earlier host.
pub fn install(host: Rc<dyn TrayHost>) {
    HOST.with(|slot| *slot.borrow_mut() = Some(host));
}

/// Forward the core's tray to the installed host, with a dispatcher for its
/// selections.
pub(crate) fn set(surface: &Rc<crate::surface::Surface>, tray: Option<&Tray>) {
    let Some(host) = HOST.with(|slot| slot.borrow().clone()) else {
        return;
    };
    let weak = Rc::downgrade(surface);
    let select: TraySelect = Box::new(move |id| {
        let weak = weak.clone();
        crate::rt::outside_app(move || {
            let Some(surface) = weak.upgrade() else {
                return;
            };
            use nsh_core::{EventKind, EventPayload, PayloadValue, ROOT_ID};
            surface.event(
                ROOT_ID,
                EventKind::Menu,
                EventPayload::Map(vec![("id", PayloadValue::Number(f64::from(id)))]),
            );
        });
    });
    host.set_tray(tray.cloned(), select);
}
