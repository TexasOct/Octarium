//! The in-tree terminal grid renders the frame's cells as text.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{element::Root, prelude::*};
use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::workspace::{WorkspaceId, WorkspaceTerminalId};
use octarium_ui_terminal::{
    controller::{TerminalController, TerminalScope},
    pty::{Pty, PtyOpen, PtyRead, PtyStatus},
    runtime::TerminalSize,
    view::{TerminalLeaf, terminal_body},
};

use crate::nsh::ui::shell::menu::tests::MenuHarness;

#[derive(Default)]
struct Lane {
    output: Mutex<Vec<u8>>,
    writes: Mutex<Vec<Vec<u8>>>,
    resizes: Mutex<Vec<TerminalSize>>,
}

struct MemoryPty(Arc<Lane>);

impl Pty for MemoryPty {
    fn id(&self) -> u64 {
        7
    }
    fn mapped_cursor(&self) -> u64 {
        0
    }
    fn read(&self, cursor: u64) -> Result<PtyRead, String> {
        let bytes: Vec<u8> = self.0.output.lock().unwrap().drain(..).collect();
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
    fn resize(&self, size: TerminalSize) -> Result<(), String> {
        self.0.resizes.lock().unwrap().push(size);
        Ok(())
    }
    fn close(&self) -> Result<(), String> {
        Ok(())
    }
}

struct Opener(Arc<Lane>);

impl PtyOpen for Opener {
    fn open_terminal(
        &self,
        _: TerminalSize,
        _: &WorkspaceTerminalId,
    ) -> Result<Box<dyn Pty>, String> {
        Ok(Box::new(MemoryPty(self.0.clone())))
    }
    fn attach(&self, _: u64) -> Result<Box<dyn Pty>, String> {
        Err("never".into())
    }
}

struct Fixture {
    controller: TerminalController,
    scope: TerminalScope,
    opener: Arc<Opener>,
    touch_keys: bool,
}

thread_local! {
    static FIXTURE: RefCell<Option<Fixture>> = const { RefCell::new(None) };
    static SINK: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

#[component]
fn GridFixture() -> impl IntoElement {
    let fixture = FIXTURE.with(|fixture| fixture.borrow_mut().take()).unwrap();
    let touch_keys = fixture.touch_keys;
    let leaf = TerminalLeaf::new(fixture.controller, fixture.scope, fixture.opener)
        .with_focus(octarium_ui_terminal::view::TerminalFocus {
            register: Rc::new(|focus| SINK.with(|sink| *sink.borrow_mut() = Some(focus))),
            focused: Rc::new(|| {}),
            is_focused: Rc::new(|| true),
            content_focused: Rc::new(|| true),
        })
        .with_touch_keys(computed(move || touch_keys));
    let locale = RefCell::new(octarium_i18n::I18n::new(Default::default()));
    let copy: octarium_ui_terminal::view::TerminalPageCopy = Rc::new(move |message| {
        octarium_ui_terminal::view::localize_terminal_page_text(&mut locale.borrow_mut(), message)
    });
    terminal_body(leaf, None, copy)
}

#[test]
fn compact_terminal_touch_keys_write_to_the_same_pty() {
    let lane = Arc::new(Lane::default());
    let controller = TerminalController::start().unwrap();
    let scope = TerminalScope::new(
        WorkspaceKey {
            backend: BackendId::parse("local").unwrap(),
            workspace: WorkspaceId::new(),
        },
        std::env::temp_dir(),
        WorkspaceTerminalId::new(),
    );
    let opener = Arc::new(Opener(lane.clone()));
    controller.launch(1, scope.clone(), opener.clone()).unwrap();
    FIXTURE.with(|fixture| {
        *fixture.borrow_mut() = Some(Fixture {
            controller: controller.clone(),
            scope,
            opener,
            touch_keys: true,
        });
    });
    let mut app = MenuHarness::new(&Root::new::<GridFixture>(|| ()), 320.0, 400.0);
    let clipboard = Arc::new(nsh_core::clipboard::MemoryClipboard::new(Some(
        "fixture paste".into(),
    )));
    app.core.set_clipboard(Some(clipboard));
    for _ in 0..160 {
        std::thread::sleep(Duration::from_millis(10));
        app.settle();
        if app.labels.contains_key("Escape") && !lane.resizes.lock().unwrap().is_empty() {
            break;
        }
    }
    let keys = [
        "Escape",
        "Tab",
        "Hold Control for terminal shortcuts",
        "Up arrow",
        "Paste into terminal",
    ];
    for key in keys {
        let id = app.labels[key];
        let bounds = app.core.measure(id).unwrap().frame;
        assert!(
            bounds.size.width.0 >= 36.0 && bounds.size.height.0 >= 36.0,
            "{key}: {bounds:?}"
        );
        app.press(key);
    }
    let expected: &[&[u8]] = &[b"\x1b", b"\t", b"\x1b[1;5A", b"fixture paste"];
    for _ in 0..160 {
        std::thread::sleep(Duration::from_millis(10));
        app.settle();
        if lane.writes.lock().unwrap().len() >= expected.len() {
            break;
        }
    }
    let writes = lane.writes.lock().unwrap().clone();
    controller.dispose();
    assert_eq!(writes, expected);
}

#[test]
fn in_tree_grid_renders_the_pty_text() {
    // Default is the in-tree grid; keep the native escape out of this test.
    // SAFETY: no other thread reads the environment in this test process.
    unsafe {
        std::env::remove_var("OCTARIUM_TERMINAL_GRID");
        std::env::set_var("OCTARIUM_TERMINAL_DEBUG", "1");
    }
    let lane = Arc::new(Lane::default());
    let controller = TerminalController::start().unwrap();
    let scope = TerminalScope::new(
        WorkspaceKey {
            backend: BackendId::parse("local").unwrap(),
            workspace: WorkspaceId::new(),
        },
        std::env::temp_dir(),
        WorkspaceTerminalId::new(),
    );
    let opener = Arc::new(Opener(lane.clone()));
    controller.launch(1, scope.clone(), opener.clone()).unwrap();
    lane.output
        .lock()
        .unwrap()
        .extend_from_slice(b"hello-grid\r\n");
    FIXTURE.with(|fixture| {
        *fixture.borrow_mut() = Some(Fixture {
            controller: controller.clone(),
            scope,
            opener,
            touch_keys: false,
        })
    });
    let mut app = MenuHarness::new(&Root::new::<GridFixture>(|| ()), 640.0, 320.0);
    let mut rendered = false;
    for _ in 0..160 {
        std::thread::sleep(Duration::from_millis(20));
        app.settle();
        if app.texts.values().any(|text| text.contains("hello-grid")) {
            rendered = true;
            break;
        }
    }
    if rendered {
        // Resize follows the mounted grid, not a fixed default.
        for _ in 0..20 {
            if !lane.resizes.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            app.settle();
        }
        let resizes = lane.resizes.lock().unwrap().clone();
        assert!(!resizes.is_empty(), "grid never resized the PTY");
        let first = *resizes.last().unwrap();
        // A smaller viewport reflows the program, not just the frame.
        app.core
            .set_viewport(nsh_core::geometry::Size::new(px(640.0), px(160.0)));
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(20));
            app.settle();
            if lane
                .resizes
                .lock()
                .unwrap()
                .last()
                .is_some_and(|size| size.rows < first.rows)
            {
                break;
            }
        }
        let resizes = lane.resizes.lock().unwrap().clone();
        let last = *resizes.last().unwrap();
        assert!(
            last.rows < first.rows && last.columns == first.columns,
            "resize did not follow a smaller viewport: {resizes:?}"
        );
        // Real focus: the window hands the sink focus, and Enter is a key the
        // terminal encodes itself rather than text.
        let sink = SINK
            .with(|sink| sink.borrow().clone())
            .expect("registered focus");
        let node = *app.inputs.keys().next().expect("mounted input sink");
        sink();
        app.focus(node);
        app.settle();
        // Text arrives as committed input text (what an IME also commits).
        let _ = app.core.component_event(
            node,
            nsh_core::EventKind::ChangeText,
            &nsh_core::EventPayload::Text {
                text: "a".into(),
                count: 1,
            },
        );
        app.settle();
        // Named keys arrive through the platform key map, not text editing.
        app.key("backspace");
        app.key("enter");
        app.settle();
        // A new frame must not drop the sink's focus or its bindings.
        lane.output
            .lock()
            .unwrap()
            .extend_from_slice(b"frame-2\r\n");
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(15));
            app.settle();
            if app.texts.values().any(|text| text.contains("frame-2")) {
                break;
            }
        }
        app.key("delete");
        app.key("enter");
        app.settle();
        // Agent input boxes use Shift+Enter for a newline; the terminal must
        // encode it once, not twice (an unmodified Enter binding must not also
        // fire).
        let before = lane
            .writes
            .lock()
            .unwrap()
            .iter()
            .filter(|bytes| bytes.as_slice() == b"\r")
            .count();
        app.key("shift+enter");
        app.settle();
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(10));
            app.settle();
            if lane
                .writes
                .lock()
                .unwrap()
                .iter()
                .filter(|bytes| bytes.as_slice() == b"\r")
                .count()
                > before
            {
                break;
            }
        }
        let after = lane
            .writes
            .lock()
            .unwrap()
            .iter()
            .filter(|bytes| bytes.as_slice() == b"\r")
            .count();
        assert_eq!(
            after - before,
            1,
            "Shift+Enter must send one carriage return"
        );
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(10));
            app.settle();
            let written = lane.writes.lock().unwrap();
            let typed = written.iter().any(|bytes| bytes == b"a");
            let erased = written.iter().any(|bytes| bytes == b"\x7f");
            let deleted = written.iter().any(|bytes| bytes == b"\x1b[3~");
            let enters = written
                .iter()
                .filter(|bytes| bytes.as_slice() == b"\r")
                .count();
            drop(written);
            if typed && erased && deleted && enters >= 2 {
                let before_clear = lane.writes.lock().unwrap().clone();
                assert!(app.texts.values().any(|text| text.contains("frame-2")));
                app.key("cmd+k");
                for _ in 0..80 {
                    std::thread::sleep(Duration::from_millis(10));
                    app.settle();
                    if !app
                        .texts
                        .values()
                        .any(|text| text.contains("hello-grid") || text.contains("frame-2"))
                    {
                        break;
                    }
                }
                assert!(
                    !app.texts
                        .values()
                        .any(|text| { text.contains("hello-grid") || text.contains("frame-2") }),
                    "Cmd+K must clear the NSH viewport"
                );
                assert_eq!(*lane.writes.lock().unwrap(), before_clear);
                controller.dispose();
                return;
            }
        }
        let writes = lane.writes.lock().unwrap().clone();
        controller.dispose();
        panic!("keys did not reach the PTY (text, backspace, enter): {writes:?}");
    }
    let texts: Vec<&String> = app.texts.values().collect();
    controller.dispose();
    panic!("in-tree grid did not render the PTY text: {texts:?}");
}
