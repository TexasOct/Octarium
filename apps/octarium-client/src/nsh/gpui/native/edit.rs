//! Repair Octarium's stock NSH Edit menu, whose roles use private GPUI actions.
//! AppKit's first responder gets its normal opportunity, then GPUI's delegate
//! falls back to the same action (identified by the unchanged tag).
//!
//! NSH does not expose role metadata here. Do not infer arbitrary custom-menu
//! semantics from shortcuts: only the stock Edit menu shape is supported.
use nsh_platform_macos::{
    objc2::{MainThreadMarker, sel},
    objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu},
};

pub(super) fn install() {
    let marker = MainThreadMarker::new().expect("native menu installation on main thread");
    if let Some(menu) = NSApplication::sharedApplication(marker).mainMenu() {
        install_in(&menu);
    }
}

fn install_in(menu: &NSMenu) {
    for parent in menu.itemArray() {
        let Some(edit) = parent.submenu() else {
            continue;
        };
        if parent.title().to_string() != "Edit" || !is_stock_edit(&edit) {
            continue;
        }
        for (index, action) in [
            (3, sel!(cut:)),
            (4, sel!(copy:)),
            (5, sel!(paste:)),
            (6, sel!(selectAll:)),
        ] {
            let item = edit.itemAtIndex(index).expect("checked stock menu shape");
            if item.action() == Some(sel!(handleGPUIMenuItem:)) {
                // SAFETY: standard responder-chain actions with one sender.
                // GPUI's delegate implements these fallback aliases. Preserve
                // each live item's tag, target and enabled state.
                unsafe {
                    item.setAction(Some(action));
                }
            }
        }
    }
}

fn is_stock_edit(menu: &NSMenu) -> bool {
    // AppKit may append AutoFill, Dictation and Emoji items after this prefix.
    if menu.numberOfItems() < 7 {
        return false;
    }
    let command = NSEventModifierFlags::Command;
    for (index, label, key, modifiers) in [
        (0, "Undo", "z", command),
        (1, "Redo", "z", command | NSEventModifierFlags::Shift),
        (3, "Cut", "x", command),
        (4, "Copy", "c", command),
        (5, "Paste", "v", command),
        (6, "Select All", "a", command),
    ] {
        let item = menu.itemAtIndex(index).expect("checked item count");
        let action = item.action();
        let supported = action == Some(sel!(handleGPUIMenuItem:))
            || action
                == Some(match key {
                    "x" => sel!(cut:),
                    "c" => sel!(copy:),
                    "v" => sel!(paste:),
                    "a" => sel!(selectAll:),
                    _ => sel!(handleGPUIMenuItem:),
                });
        if !supported
            || item.target().is_some()
            || item.submenu().is_some()
            || item.title().to_string() != label
            || item.keyEquivalent().to_string() != key
            || item.keyEquivalentModifierMask() != modifiers
        {
            return false;
        }
    }
    menu.itemAtIndex(2)
        .is_some_and(|item| item.isSeparatorItem())
}
