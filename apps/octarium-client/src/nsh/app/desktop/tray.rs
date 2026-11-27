//! macOS menu bar for the GPUI host. No GPUI frame is needed.
//!
//! The GPUI backend draws no tray itself: it hands the tray the core published to
//! the host that installed [`TrayHost`], so the menu bar is the app's own
//! implementation rather than backend code. The AppKit host draws its own tray
//! upstream, so nothing here is installed there.
use std::{cell::RefCell, rc::Rc};

use nsh_core::desktop::{MenuItem, Tray};
use nsh_platform_gpui::{TrayHost, TraySelect};
use nsh_platform_macos::{
    objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
    },
    objc2_app_kit::{NSMenu, NSMenuItem, NSStatusBar, NSStatusItem},
    objc2_foundation::{NSObject, NSString},
};

/// The tray this app installed, if any.
#[derive(Default)]
pub(super) struct Host {
    state: RefCell<Option<State>>,
}

impl Host {
    /// Install the menu bar for the GPUI host. Main thread only.
    pub(super) fn install() {
        nsh_platform_gpui::install_tray_host(Rc::new(Self::default()));
    }
}

struct State {
    bar: Retained<NSStatusBar>,
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    /// Reports a selection back into the app. Replaced on every tray update, so
    /// the target never outlives the surface it dispatches into.
    select: Rc<RefCell<Option<Rc<TraySelect>>>>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.bar.removeStatusItem(&self.item);
    }
}

impl TrayHost for Host {
    fn set_tray(&self, tray: Option<Tray>, select: TraySelect) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let mut state = self.state.borrow_mut();
        let Some(tray) = tray else {
            state.take();
            return;
        };
        let state = state.get_or_insert_with(|| {
            let bar = NSStatusBar::systemStatusBar();
            let item = bar.statusItemWithLength(-1.0);
            let select = Rc::new(RefCell::new(None::<Rc<TraySelect>>));
            // SAFETY: our own allocated class, initialized here on the main thread.
            let target =
                unsafe { msg_send![super(Target::alloc(mtm).set_ivars(select.clone())), init] };
            State {
                bar,
                item,
                target,
                select,
            }
        });
        *state.select.borrow_mut() = Some(Rc::new(select));
        if let Some(button) = state.item.button(mtm) {
            let title: String = tray.title.iter().map(|run| run.text.as_str()).collect();
            button.setTitle(&NSString::from_str(&title));
            let tooltip = if tray.tooltip.is_empty() {
                title
            } else {
                tray.tooltip.clone()
            };
            button.setToolTip(Some(&NSString::from_str(&tooltip)));
        }
        state.item.setMenu(Some(&menu(mtm, &state.target, &tray)));
    }
}

fn menu(mtm: MainThreadMarker, target: &Target, tray: &Tray) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for item in tray.menu.iter() {
        match item {
            MenuItem::Action(action) => {
                let selector = (action.id != 0).then(|| sel!(octariumTraySelect:));
                // SAFETY: the selector is implemented by the retained target, and an
                // NSMenuItem action's sender is the item itself.
                let entry = unsafe {
                    let entry = NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(&action.label),
                        selector,
                        &NSString::from_str(""),
                    );
                    entry.setTarget(Some(target));
                    entry
                };
                entry.setTag(action.id as isize);
                entry.setEnabled(action.enabled);
                menu.addItem(&entry);
            }
            MenuItem::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
            // A tray is one flat menu; nested items have no place in it.
            MenuItem::Submenu { .. } => {}
        }
    }
    menu
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<RefCell<Option<Rc<TraySelect>>>>]
    struct Target;

    impl Target {
        #[unsafe(method(octariumTraySelect:))]
        fn select(&self, sender: &NSMenuItem) {
            let id = sender.tag() as u32;
            let select = self.ivars().borrow().clone();
            if let Some(select) = select {
                select(id);
            }
        }
    }
);
