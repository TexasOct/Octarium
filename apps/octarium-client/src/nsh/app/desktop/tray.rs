//! macOS menu bar for the GPUI host. No GPUI frame is needed.
//!
//! The GPUI backend draws no tray itself: it hands the tray the core published to
//! the host that installed [`TrayHost`], so the menu bar is the app's own
//! implementation rather than backend code. The AppKit host draws its own tray
//! upstream, so nothing here is installed there.
use std::rc::Rc;

use nsh_core::desktop::{MenuItem, Tray};
use nsh_platform_gpui::{TrayActivation, TrayHost};
use nsh_platform_macos::{
    objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
    },
    objc2_app_kit::{NSMenu, NSMenuItem, NSStatusBar, NSStatusItem},
    objc2_foundation::{NSObject, NSString},
};

/// Presents Octarium's menu-bar item for the GPUI host.
pub(super) struct Host;

struct State {
    bar: Retained<NSStatusBar>,
    item: Retained<NSStatusItem>,
    _target: Retained<Target>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.bar.removeStatusItem(&self.item);
    }
}

impl TrayHost for Host {
    fn show(&self, tray: &Tray, activate: Rc<dyn Fn(TrayActivation)>) -> Box<dyn FnOnce()> {
        let mtm = MainThreadMarker::new().expect("the GPUI tray runs on the main thread");
        let bar = NSStatusBar::systemStatusBar();
        let item = bar.statusItemWithLength(-1.0);
        // SAFETY: our own allocated class, initialized here on the main thread.
        let target: Retained<Target> =
            unsafe { msg_send![super(Target::alloc(mtm).set_ivars(activate)), init] };
        if let Some(button) = item.button(mtm) {
            let title: String = tray.title.iter().map(|run| run.text.as_str()).collect();
            button.setTitle(&NSString::from_str(&title));
            let tooltip = if tray.tooltip.is_empty() {
                title
            } else {
                tray.tooltip.clone()
            };
            button.setToolTip(Some(&NSString::from_str(&tooltip)));
        }
        item.setMenu(Some(&menu(mtm, &target, tray)));
        let state = State {
            bar,
            item,
            _target: target,
        };
        Box::new(move || drop(state))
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
    #[ivars = Rc<dyn Fn(TrayActivation)>]
    struct Target;

    impl Target {
        #[unsafe(method(octariumTraySelect:))]
        fn select(&self, sender: &NSMenuItem) {
            let id = sender.tag() as u32;
            (self.ivars())(TrayActivation::new(id));
        }
    }
);
