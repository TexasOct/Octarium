//! Real AppKit key events: editing remains NSTextView's responsibility.
use nsh_platform_macos::{
    objc2::{ClassType, MainThreadMarker, msg_send, rc::Retained, runtime::AnyObject},
    objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType},
    objc2_foundation::{NSPoint, NSRange, NSString},
};
use octarium_ui_sessions::composer::protocol::{EditorEvent, EventKind, Selection};

use super::Fixture;

fn arrow(f: &Fixture, right: bool, modifiers: NSEventModifierFlags, repeat: bool) {
    let key = if right { "\u{f703}" } else { "\u{f702}" };
    // Hardware arrows include these flags even without a user modifier.
    let modifiers = modifiers | NSEventModifierFlags::NumericPad | NSEventModifierFlags::Function;
    key_down(f, key, if right { 124 } else { 123 }, modifiers, repeat);
}

fn key_down(f: &Fixture, key: &str, code: u16, modifiers: NSEventModifierFlags, repeat: bool) {
    let key = NSString::from_str(key);
    // SAFETY: documented AppKit event constructor, with a nil graphics context.
    let event: Retained<NSEvent> = unsafe {
        msg_send![NSEvent::class(),
            keyEventWithType: NSEventType::KeyDown,
            location: NSPoint::new(0.0, 0.0),
            modifierFlags: modifiers,
            timestamp: 0.0f64,
            windowNumber: f._window.windowNumber(),
            context: Option::<&AnyObject>::None,
            characters: &*key,
            charactersIgnoringModifiers: &*key,
            isARepeat: repeat,
            keyCode: code
        ]
    };
    // The window is intentionally offscreen, so NSApplication has no key
    // window to dispatch to. Exercise window/responder dispatch directly.
    f._window.sendEvent(&event);
}

fn selected(f: &Fixture, location: usize, length: usize) {
    let expected = NSRange::new(location, length);
    assert_eq!(f.view.selectedRange(), expected, "native caret/selection");
    let events = f.events.borrow();
    let event: EditorEvent = events
        .iter()
        .rev()
        .find_map(|(name, value)| {
            (name == "editor").then(|| serde_json::from_value(value.clone()).unwrap())
        })
        .expect("selection is published to the composer");
    assert!(matches!(event.kind, EventKind::Changed));
    assert_eq!(event.request_id, Some(1));
    assert_eq!(event.current.text, f.view.string().to_string());
    assert_eq!(
        event.current.selection,
        Selection {
            anchor: location,
            head: location + length
        }
    );
}

fn send_shortcut(mtm: MainThreadMarker) {
    let mut f = Fixture::new(mtm);
    f.width(400.0);
    f.propose(1, "draft", Selection { anchor: 5, head: 5 });
    assert!(f._window.makeFirstResponder(Some(&f.view)));
    f.host
        .set_prop("sendShortcut", Some(&serde_json::json!("cmd-enter")));
    let command = NSEventModifierFlags::Command;
    let sends = || {
        f.events
            .borrow()
            .iter()
            .filter(|(name, _)| name == "send")
            .count()
    };
    key_down(&f, "\r", 36, command, false);
    assert_eq!(sends(), 1);
    key_down(&f, "\r", 36, command, true);
    assert_eq!(sends(), 1);
    assert_eq!(f.view.string().to_string(), "draft");
    key_down(&f, "\r", 36, NSEventModifierFlags::empty(), false);
    assert_eq!(f.view.string().to_string(), "draft\n");
    assert_eq!(sends(), 1);
    f.host.set_prop("sendShortcut", None);
    key_down(&f, "\r", 36, command, false);
    assert_eq!(sends(), 1);
}

pub(super) fn run(mtm: MainThreadMarker) {
    send_shortcut(mtm);
    let mut f = Fixture::new(mtm);
    f.width(400.0);
    f.propose(
        1,
        "draft pasted",
        Selection {
            anchor: 12,
            head: 12,
        },
    );
    assert!(f._window.makeFirstResponder(Some(&f.view)));
    let none = NSEventModifierFlags::empty();
    arrow(&f, false, none, false);
    selected(&f, 11, 0);
    arrow(&f, false, none, true);
    selected(&f, 10, 0);
    arrow(&f, true, none, false);
    selected(&f, 11, 0);
    arrow(&f, false, NSEventModifierFlags::Shift, false);
    selected(&f, 10, 1);
    arrow(&f, true, NSEventModifierFlags::Shift, false);
    selected(&f, 11, 0);
    arrow(&f, false, NSEventModifierFlags::Option, false);
    selected(&f, 6, 0);
    arrow(&f, true, NSEventModifierFlags::Option, false);
    selected(&f, 12, 0);
    arrow(&f, false, NSEventModifierFlags::Command, false);
    selected(&f, 0, 0);
    arrow(&f, true, NSEventModifierFlags::Command, false);
    selected(&f, 12, 0);
    assert_eq!(f.view.string().to_string(), "draft pasted");

    // UTF-16 snapshots must not split surrogate pairs, combining characters or
    // a joined emoji when AppKit advances by one visible character.
    f.text("中a😀e\u{301}👩‍💻");
    f.view.setSelectedRange(NSRange::new(11, 0));
    for location in [6, 4, 2, 1, 0] {
        arrow(&f, false, none, false);
        selected(&f, location, 0);
    }
    for location in [1, 2, 4, 6, 11] {
        arrow(&f, true, none, false);
        selected(&f, location, 0);
    }
    f.view.setSelectedRange(NSRange::new(1, 5));
    arrow(&f, false, none, false);
    selected(&f, 1, 0);
    f.view.setSelectedRange(NSRange::new(1, 5));
    arrow(&f, true, none, false);
    selected(&f, 6, 0);
    assert_eq!(f.view.string().to_string(), "中a😀e\u{301}👩‍💻");

    f.text("first\nsecond\nthird");
    f.view.setSelectedRange(NSRange::new(9, 0));
    arrow(&f, false, NSEventModifierFlags::Command, false);
    selected(&f, 6, 0);
    arrow(&f, true, NSEventModifierFlags::Command, false);
    selected(&f, 12, 0);
    arrow(&f, true, none, false);
    selected(&f, 13, 0);
    arrow(&f, false, none, false);
    selected(&f, 12, 0);
    assert_eq!(f.view.string().to_string(), "first\nsecond\nthird");
}
