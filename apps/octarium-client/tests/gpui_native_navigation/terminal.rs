//! Original AppKit arrows -> production local-monitor route -> real Grid/body -> PTY.
//! Private unordered windows only; not physical GPUIView/IME acceptance.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId,
    element::{AnyValue, Children, PropError, PropSpec, Slot, TsTypes},
    prelude::*,
};
use nsh_platform_macos::{
    NativeComponent,
    objc2::{MainThreadMarker, MainThreadOnly, msg_send, rc::Retained},
    objc2_app_kit::{
        NSBackingStoreType, NSEvent, NSEventModifierFlags as Flags, NSEventType, NSView, NSWindow,
        NSWindowStyleMask,
    },
    objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString},
};
use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::workspace::{WorkspaceId, WorkspaceTerminalId};
use octarium_ui_terminal::{
    controller::{TerminalController, TerminalScope, TerminalState},
    pty::{Pty, PtyOpen, PtyRead, PtyStatus},
    runtime::TerminalSize,
    view::{self, TerminalLeaf},
};
use serde_json::Value;

use super::keyboard;

#[derive(Default)]
struct Lane {
    output: Mutex<Vec<u8>>,
    writes: Mutex<Vec<Vec<u8>>>,
}
struct MemoryPty(Arc<Lane>);
impl Pty for MemoryPty {
    fn id(&self) -> u64 {
        42
    }
    fn mapped_cursor(&self) -> u64 {
        0
    }
    fn read(&self, cursor: u64) -> Result<PtyRead, String> {
        let bytes: Vec<_> = self.0.output.lock().unwrap().drain(..).collect();
        Ok(PtyRead {
            next: cursor + bytes.len() as u64,
            bytes,
            gap: false,
            replay_prelude: vec![],
            status: PtyStatus::Running,
            agent: None,
        })
    }
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        self.0.writes.lock().unwrap().push(bytes.to_vec());
        Ok(())
    }
    fn resize(&self, _: TerminalSize) -> Result<(), String> {
        Ok(())
    }
    fn close(&self) -> Result<(), String> {
        panic!("fixture must never close a process")
    }
}
struct Open(Arc<Lane>);
impl PtyOpen for Open {
    fn open_terminal(
        &self,
        _: TerminalSize,
        _: &WorkspaceTerminalId,
    ) -> Result<Box<dyn Pty>, String> {
        Ok(Box::new(MemoryPty(self.0.clone())))
    }
    fn attach(&self, _: u64) -> Result<Box<dyn Pty>, String> {
        panic!("fixture never reattaches")
    }
}
#[derive(Clone)]
struct Props {
    controller: TerminalController,
    lane: Arc<Lane>,
}
impl PartialEq for Props {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.lane, &other.lane)
    }
}
impl nsh_core::element::Props for Props {
    fn spec(_: &mut TsTypes) -> Vec<PropSpec> {
        vec![]
    }
    fn initial() -> Self {
        Self {
            controller: TerminalController::start().unwrap(),
            lane: Arc::default(),
        }
    }
    fn set(&mut self, name: &str, _: Option<AnyValue>) -> Result<bool, PropError> {
        Err(PropError(format!("Rust-only prop {name}")))
    }
    fn set_slot(&mut self, _: &str, _: Option<Slot>) -> bool {
        false
    }
    fn set_children(&mut self, _: Children) -> bool {
        false
    }
}
struct Root;
impl Component for Root {
    type Props = Props;
    type Event = NoEvent;
    fn view(props: Props, _: Scope<NoEvent>) -> impl IntoElement {
        let scope = TerminalScope::new(
            WorkspaceKey {
                backend: BackendId::parse("local").unwrap(),
                workspace: WorkspaceId::new(),
            },
            std::env::temp_dir(),
            WorkspaceTerminalId::new(),
        );
        let opener = Arc::new(Open(props.lane));
        props
            .controller
            .launch(17, scope.clone(), opener.clone())
            .unwrap();
        view::terminal_body(
            TerminalLeaf::new(props.controller, scope, opener),
            None,
            Rc::new(|_| String::new()),
        )
    }
}
struct Fixture {
    core: Core<ApproxTextEngine>,
    host: Box<dyn NativeComponent>,
    grid: Retained<NSView>,
    window: Retained<NSWindow>,
    events: Rc<RefCell<Vec<(String, Value)>>>,
    history: Vec<Value>,
    id: Option<NodeId>,
    frame: Option<Value>,
    geometry: bool,
    controller: TerminalController,
    lane: Arc<Lane>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.controller.dispose();
    }
}
impl Fixture {
    fn new(mtm: MainThreadMarker) -> Self {
        let controller = TerminalController::start().unwrap();
        let lane = Arc::new(Lane::default());
        let c = controller.clone();
        let l = lane.clone();
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(nsh_core::Points(640.), nsh_core::Points(400.)),
        );
        core.mount_root(&nsh_core::element::Root::new::<Root>(move || Props {
            controller: c.clone(),
            lane: l.clone(),
        }));
        let events: Rc<RefCell<Vec<(String, Value)>>> = Rc::default();
        let sink = events.clone();
        let host =
            view::native_host(move |name, value| sink.borrow_mut().push((name.into(), value)));
        let grid = host.view();
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0., 0.), NSSize::new(640., 400.)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setContentView(Some(&grid));
        grid.setFrameSize(NSSize::new(640., 400.));
        let mut f = Self {
            core,
            host,
            grid,
            window,
            events,
            history: vec![],
            id: None,
            frame: None,
            geometry: false,
            controller,
            lane,
        };
        f.until(|f| {
            f.geometry
                && f.controller
                    .latest()
                    .is_some_and(|v| v.state == TerminalState::Running)
        });
        assert!(f.window.makeFirstResponder(Some(&f.grid)));
        assert!(!f.window.isVisible());
        assert!(!f.window.isKeyWindow());
        f
    }
    fn pump(&mut self) {
        self.core.run_component_tasks();
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::Component { id, name } if name.as_ref() == view::COMPONENT => {
                        self.id = Some(id)
                    }
                    MountItem::ComponentProps { id, props } if Some(id) == self.id => {
                        for (name, value) in props {
                            if name.as_ref() == view::FRAME_PROP {
                                self.frame = value.clone();
                            }
                            if name.as_ref() == "geometry" {
                                self.geometry =
                                    value.as_ref().is_some_and(|v| v["state"] == "Confirmed");
                            }
                            self.host.set_prop(&name, value.as_ref());
                        }
                    }
                    _ => {}
                }
            }
        }
        let events: Vec<_> = self.events.borrow_mut().drain(..).collect();
        for (name, data) in events {
            self.history.push(data.clone());
            assert!(self.core.component_event(
                self.id.unwrap(),
                EventKind::NativeEvent,
                &EventPayload::Native {
                    name: name.into(),
                    data
                }
            ));
        }
    }
    fn until(&mut self, mut done: impl FnMut(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "terminal routing fixture timeout");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn event(&self, code: u16, flags: Flags, repeat: bool) -> Retained<NSEvent> {
        let text = NSString::from_str(match code {
            123 => "\u{f702}",
            124 => "\u{f703}",
            125 => "\u{f701}",
            126 => "\u{f700}",
            _ => unreachable!(),
        });
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, NSPoint::new(0., 0.), Flags::NumericPad | Flags::Function | flags, 0., self.window.windowNumber(), None, &text, &text, repeat, code).unwrap()
    }
    fn arrow(&mut self, code: u16, flags: Flags, repeat: bool, expected: &[u8]) {
        let count = self.lane.writes.lock().unwrap().len();
        let history = self.history.len();
        assert!(keyboard::route(
            &self.host.view(),
            &self.event(code, flags, repeat)
        ));
        self.until(|f| f.lane.writes.lock().unwrap().len() > count);
        assert_eq!(self.lane.writes.lock().unwrap().len(), count + 1);
        assert_eq!(self.lane.writes.lock().unwrap()[count], expected);
        assert_eq!(
            self.history[history..]
                .iter()
                .filter(|e| e["command"].get("Key").is_some())
                .count(),
            1
        );
    }
    fn mode(&mut self, application: bool) {
        let (bytes, title): (&[u8], &str) = if application {
            (b"\x1b[?1h\x1b]2;route-app\x07", "route-app")
        } else {
            (b"\x1b[?1l\x1b]2;route-normal\x07", "route-normal")
        };
        self.lane.output.lock().unwrap().extend_from_slice(bytes);
        self.until(|f| {
            f.controller.latest().is_some_and(|v| {
                v.title == title
                    && f.frame.as_ref().is_some_and(|n| {
                        n["sequence"].as_u64().is_some_and(|seq| seq >= v.sequence)
                    })
            })
        });
    }
}

pub(super) fn run() {
    let mtm = MainThreadMarker::new().unwrap();
    let mut f = Fixture::new(mtm);
    let generation = f.controller.generation();
    for application in [false, true, false] {
        f.mode(application);
        for (code, suffix) in [(123, b'D'), (124, b'C'), (125, b'B'), (126, b'A')] {
            f.arrow(
                code,
                Flags::empty(),
                false,
                &[0x1b, if application { b'O' } else { b'[' }, suffix],
            );
        }
    }
    f.arrow(123, Flags::empty(), true, b"\x1b[D");
    f.arrow(124, Flags::Shift, false, b"\x1b[1;2C");
    f.arrow(125, Flags::Option, false, b"\x1b[1;3B");
    f.arrow(126, Flags::Control, false, b"\x1b[1;5A");
    let count = f.lane.writes.lock().unwrap().len();
    let history = f.history.len();
    assert!(keyboard::route(
        &f.host.view(),
        &f.event(123, Flags::Command, false)
    ));
    f.pump();
    assert_eq!(
        f.history[history..]
            .iter()
            .filter(|e| e["command"].get("Key").is_some())
            .count(),
        0,
        "Command arrows must not be terminal keys"
    );
    let left = f.event(123, Flags::empty(), false);
    let foreign = Fixture::new(mtm);
    assert!(!keyboard::route(&foreign.host.view(), &left));
    let peer = NSView::initWithFrame(NSView::alloc(mtm), f.grid.frame());
    f.grid.addSubview(&peer);
    assert!(!keyboard::route(&peer, &left));
    f.grid.setHidden(true);
    assert!(!keyboard::route(&f.grid, &left));
    f.grid.setHidden(false);
    assert!(f.window.makeFirstResponder(Some(&f.window)));
    assert!(!keyboard::route(&f.grid, &left));
    assert!(f.window.makeFirstResponder(Some(&f.grid)));
    // Actual NSTextInputClient marked text must stay on interpretKeyEvents,
    // never become an additional raw terminal Key command.
    let marked = NSString::from_str("合成");
    unsafe {
        let _: () = msg_send![&*f.grid, setMarkedText: &*marked, selectedRange: NSRange::new(0, 0), replacementRange: NSRange::new(usize::MAX, 0)];
    }
    f.pump();
    let history = f.history.len();
    assert!(keyboard::route(&f.grid, &left));
    f.pump();
    assert!(
        !f.history[history..]
            .iter()
            .any(|e| e["command"].get("Key").is_some())
    );
    unsafe {
        let _: () = msg_send![&*f.grid, unmarkText];
    }
    f.pump();
    assert_eq!(f.lane.writes.lock().unwrap().len(), count);
    f.grid.removeFromSuperview();
    assert!(!keyboard::route(&f.grid, &left));
    let mut mount = None;
    let mut sequence = 0;
    for event in &f.history {
        if event.get("command").is_none() {
            continue;
        }
        assert_eq!(event["generation"], generation);
        assert_eq!(*mount.get_or_insert(event["mount"].clone()), event["mount"]);
        let next = event["sequence"].as_u64().unwrap();
        assert!(next > sequence);
        sequence = next;
    }
    assert!(!f.window.isVisible());
    assert!(!f.window.isKeyWindow());
    println!(
        "Offscreen terminal production route: all four arrows, cursor modes, modifiers/repeat, marked input and custody guards passed"
    );
}
