//! Octarium's native menu bar item when GPUI renders the windows.
use std::cell::RefCell;

use nsh_platform_macos::{
    objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
    },
    objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    },
    objc2_foundation::{NSObject, NSString},
};
use tokio::sync::mpsc::UnboundedSender;

use super::{TRAY_TITLE, TrayAction, TrayEntry};

thread_local! {
    // AppKit objects, for the lifetime of the GPUI runner, not its window.
    static SHOWN: RefCell<Option<State>> = const { RefCell::new(None) };
}

struct State {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    // NSMenuItem does not own its action target.
    _target: Retained<Target>,
}

pub(super) fn show(entries: Vec<TrayEntry>, send: UnboundedSender<TrayAction>) {
    let mtm = MainThreadMarker::new().expect("tray updates run on the main thread");
    if send.is_closed() {
        return;
    }
    let actions = entries
        .iter()
        .filter_map(|entry| match entry {
            TrayEntry::Item(_, action) => *action,
            TrayEntry::Separator => None,
        })
        .collect();
    // SAFETY: initialize our own class with these ivars on the main thread.
    let target: Retained<Target> = unsafe {
        msg_send![
            super(Target::alloc(mtm).set_ivars(Selection { send, actions })),
            init
        ]
    };
    SHOWN.with(|shown| {
        let mut shown = shown.borrow_mut();
        let state = shown.get_or_insert_with(|| {
            let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
            if let Some(button) = item.button(mtm) {
                let title = NSString::from_str(TRAY_TITLE);
                button.setTitle(&title);
                button.setToolTip(Some(&title));
            }
            let menu = NSMenu::new(mtm);
            menu.setAutoenablesItems(false);
            item.setMenu(Some(&menu));
            State {
                item,
                menu,
                _target: target.clone(),
            }
        });
        state.item.setVisible(true);
        populate_menu(mtm, &state.menu, &target, entries);
        state._target = target;
    });
}

pub(super) fn set_background_resident(resident: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let policy = if resident {
        NSApplicationActivationPolicy::Accessory
    } else {
        NSApplicationActivationPolicy::Regular
    };
    app.setActivationPolicy(policy);
}

pub(super) fn activate_app() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.unhide(None);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

pub(super) fn terminate_app() {
    clear();
    let Some(mtm) = MainThreadMarker::new() else {
        std::process::exit(0);
    };
    let app = NSApplication::sharedApplication(mtm);
    // Defer `terminate:` to the next run-loop turn so AppKit does not re-enter
    // GPUI's `App` while `Surface::drain` is still borrowing it.
    // SAFETY: `NSApplication` inherits from `NSObject` and implements `terminate:`.
    unsafe {
        let _: () = msg_send![
            &*app,
            performSelector: sel!(terminate:),
            withObject: Option::<&NSObject>::None,
            afterDelay: 0.0f64
        ];
    }
}

pub(crate) fn clear() {
    let state = SHOWN.with(|shown| shown.borrow_mut().take());
    if let Some(state) = state {
        NSStatusBar::systemStatusBar().removeStatusItem(&state.item);
    }
}

fn populate_menu(mtm: MainThreadMarker, menu: &NSMenu, target: &Target, entries: Vec<TrayEntry>) {
    menu.removeAllItems();
    let mut next_tag = 0;
    for entry in entries {
        match entry {
            TrayEntry::Item(label, action) => {
                let selector = action.map(|_| sel!(octariumTraySelect:));
                // SAFETY: the selector is implemented by the retained target, and an
                // NSMenuItem action's sender is the item itself.
                let item = unsafe {
                    let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(&label),
                        selector,
                        &NSString::from_str(""),
                    );
                    item.setTarget(Some(target));
                    item
                };
                if action.is_some() {
                    item.setTag(next_tag);
                    next_tag += 1;
                }
                item.setEnabled(action.is_some());
                menu.addItem(&item);
            }
            TrayEntry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
        }
    }
}

struct Selection {
    send: UnboundedSender<TrayAction>,
    actions: Vec<TrayAction>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Selection]
    struct Target;

    impl Target {
        #[unsafe(method(octariumTraySelect:))]
        fn select(&self, sender: &NSMenuItem) {
            let selection = self.ivars();
            if let Ok(index) = usize::try_from(sender.tag())
                && let Some(&action) = selection.actions.get(index)
            {
                // The engine receiver ends with its reactive owner.
                let _ = selection.send.send(action);
            }
        }
    }
);
