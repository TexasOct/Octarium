//! Replace the host, not the editor: mount Octarium's Composer in a GPUI NativeView.
use std::{cell::RefCell, ptr::NonNull, rc::Rc, time::Duration};

use nsh_core::prelude::*;
use nsh_platform_gpui::{
    App as NshApp, AppOptions, AppView, Components, NativeComponent, Root,
    gpui::{self as g, AppContext as _, Focusable as _, IntoElement as _},
};
use nsh_platform_macos::{
    NativeComponent as AppKitComponent,
    objc2::rc::Retained,
    objc2_app_kit::{NSResponder, NSScrollView, NSTextInputClient, NSTextView},
    objc2_foundation::NSPoint,
};
use octarium_domain::session::DraftMode;
use octarium_ui_sessions::composer::{
    binding::{Binding, Proposal, Source},
    macos,
    protocol::{EditorEvent, EditorRequest, Selection},
};
use serde_json::Value;

use super::nsh_probe::{appkit_click_at_window_point, appkit_ime, appkit_key};

struct Composer {
    // Drop the native attachment before releasing the retained editor.
    attachment: Option<g::NativeView>,
    editor: Box<dyn AppKitComponent>,
}

impl NativeComponent for Composer {
    fn render(&mut self, window: &mut g::Window, cx: &mut g::App) -> Option<g::AnyElement> {
        let native = self.attachment.get_or_insert_with(|| {
            let root = self.editor.view();
            // SAFETY: each component owns one unparented AppKit root on the main thread.
            // GPUI retains it and places it in the NSH slot for the attachment's lifetime.
            unsafe { g::NativeView::new(NonNull::from(&*root).cast(), window, cx) }
                .expect("attach Composer NativeView")
        });
        Some(native.clone().into_any_element())
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>, _: &mut g::Window, _: &mut g::App) {
        self.editor.set_prop(name, value);
    }

    fn command(&mut self, name: &str, args: &Value, window: &mut g::Window, cx: &mut g::App) {
        if name == "restoreFocus" {
            let Some(native) = &self.attachment else {
                return;
            };
            window.focus(&native.focus_handle(cx), cx);
        }
        self.editor.command(name, args);
    }
}

fn proposal() -> Proposal {
    Proposal {
        request: EditorRequest {
            text: "draft".into(),
            selection: Some(Selection { anchor: 5, head: 5 }),
            editable: true,
            ..Default::default()
        },
        source: Source {
            key: None,
            slot: DraftMode::Prompt,
            binding: 11,
            restoration: 1,
        },
        authority_request: 13,
        observed_context: None,
        predecessor: None,
    }
}

fn draft_binding() -> Binding {
    let mut binding = Binding::new();
    binding.propose(proposal(), false).unwrap();
    binding
}

struct Fixture;
impl Component for Fixture {
    type Props = ();
    type Event = NoEvent;

    fn view(_: (), _: Scope<NoEvent>) -> impl IntoElement {
        view().size_full().relative().child(
            view()
                .absolute()
                .left(px(24.))
                .top(px(24.))
                .w(px(280.))
                .h(px(120.))
                .rounded(px(12.))
                .overflow_hidden()
                .child(native(macos::NAME).w_full().h_full().prop("proposal", || {
                    serde_json::to_value(draft_binding().proposal().unwrap()).unwrap()
                })),
        )
    }
}

#[derive(Default)]
struct Observed {
    view: Option<Retained<NSTextView>>,
    events: Vec<EditorEvent>,
}

fn components(observed: Rc<RefCell<Observed>>) -> Components {
    let components = Components::default();
    components.register(
        macos::NAME,
        Rc::new(move |context| {
            let out = observed.clone();
            let editor = macos::native_host(move |name, value| {
                if name == "editor" {
                    out.borrow_mut()
                        .events
                        .push(serde_json::from_value(value.clone()).unwrap());
                }
                context.emit(name, value);
            });
            let scroll = editor
                .view()
                .downcast::<NSScrollView>()
                .expect("Composer root scroll view");
            let text = scroll
                .documentView()
                .expect("Composer document view")
                .downcast::<NSTextView>()
                .expect("Composer text view");
            observed.borrow_mut().view = Some(text);
            Box::new(Composer {
                attachment: None,
                editor,
            })
        }),
    );
    components
}

fn type_into(editor: &NSTextView) {
    let window = editor.window().expect("mounted Composer");
    let bounds = editor.bounds();
    let y = if editor.isFlipped() {
        bounds.origin.y + 14.
    } else {
        bounds.origin.y + bounds.size.height - 14.
    };
    // Click beyond the end of the line to set the insertion point after "draft".
    let location = editor.convertPoint_toView(NSPoint::new(bounds.origin.x + 140., y), None);
    appkit_click_at_window_point(&window, location);
    let responder: &NSResponder = editor;
    if !window
        .firstResponder()
        .is_some_and(|r| std::ptr::eq(&*r, responder))
    {
        eprintln!("Composer click did not reach the NativeView editor");
        std::process::exit(1);
    }
    appkit_key(&window, "x", 7);
    assert_eq!(editor.string().to_string(), "draftx");
    appkit_ime(&window, "ni", "你");
    assert_eq!(editor.string().to_string(), "draftx你");
    assert!(!editor.hasMarkedText());
}

fn check_events(events: &[EditorEvent]) {
    let mut binding = draft_binding();
    let adopted = binding.proposal().unwrap();
    // AppKit may report both text and selection changes for a single edit.
    let routed = events.iter().map(|event| binding.receive(event));
    let mut saw_adoption = false;
    let mut edits = Vec::new();
    for effect in routed {
        saw_adoption |= effect.adopted.as_ref() == Some(&adopted);
        if let Some((source, text)) = effect.edit {
            assert_eq!(source, adopted.source);
            edits.push(text);
        }
    }
    assert!(saw_adoption, "the binding must accept the native adoption");
    assert_eq!(
        edits,
        ["draftx", "draftx你"],
        "the binding must deliver one edit per commit"
    );
}

pub(super) fn run() {
    gpui_platform::application().run(|cx| {
        cx.set_activation_policy(g::ActivationPolicy::Regular);
        cx.activate(true);
        let observed = Rc::new(RefCell::new(Observed::default()));
        let components = components(observed.clone());
        let window = cx
            .open_window(
                g::WindowOptions {
                    window_bounds: Some(g::WindowBounds::Windowed(g::Bounds::new(
                        g::point(g::px(40.), g::px(40.)),
                        g::size(g::px(360.), g::px(240.)),
                    ))),
                    ..Default::default()
                },
                |window, cx| {
                    cx.new(|cx| {
                        let view = AppView::new(
                            AppOptions {
                                components,
                                ..Default::default()
                            },
                            window,
                            cx,
                        );
                        view.load(NshApp::Rust(Root::new::<Fixture>(|| ())));
                        view
                    })
                },
            )
            .unwrap();
        cx.spawn(async move |cx| {
            let mut editor = None;
            for _ in 0..120 {
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
                if let Some(view) = observed.borrow().view.as_ref()
                    && view.isEditable()
                    && view.window().is_some()
                    && view.visibleRect().size.width > 150.
                    && view.visibleRect().size.height > 20.
                {
                    editor = Some(view.clone());
                    break;
                }
            }
            let editor =
                editor.expect("editable Composer must be visible in a nonzero NativeView slot");
            let win = editor.window().unwrap();
            win.makeKeyAndOrderFront(None);
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            assert!(win.isKeyWindow(), "probe window is not key");
            type_into(&editor);
            check_events(&observed.borrow().events);
            println!("Composer NativeView: draft adoption, click, typing and IME commit passed");
            window
                .update(cx, |_, window, cx| {
                    window.remove_window();
                    cx.quit();
                })
                .unwrap();
        })
        .detach();
    });
}
