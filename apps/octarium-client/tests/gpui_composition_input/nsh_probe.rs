//! Exercise the real NSH engine, Menu and Dialog over the production GPUI Host.
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use nsh_core::prelude::*;
use nsh_platform_macos::{
    NativeComponent,
    objc2::{MainThreadMarker, MainThreadOnly, rc::Retained},
    objc2_app_kit::NSView,
    objc2_foundation::{NSPoint, NSRect, NSSize},
};

static ACTIONS: AtomicUsize = AtomicUsize::new(0);
static CONFIRMS: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static INPUTS: RefCell<Vec<Retained<NSView>>> = const { RefCell::new(Vec::new()) };
}
static POSITIONS: OnceLock<Mutex<BTreeMap<&'static str, [f32; 4]>>> = OnceLock::new();
fn positions() -> &'static Mutex<BTreeMap<&'static str, [f32; 4]>> {
    POSITIONS.get_or_init(Mutex::default)
}
fn positioned(name: &'static str, bounds: &nsh_core::Bounds<Points>) {
    positions().lock().unwrap().insert(
        name,
        [
            bounds.origin.x.0,
            bounds.origin.y.0,
            bounds.size.width.0,
            bounds.size.height.0,
        ],
    );
}
fn measured(name: &'static str, element: ElementRef) {
    spawn(async move {
        loop {
            if let Some(m) = element.measure().await {
                positions().lock().unwrap().insert(
                    name,
                    [
                        m.page.x.0,
                        m.page.y.0,
                        m.frame.size.width.0,
                        m.frame.size.height.0,
                    ],
                );
            }
            timer(std::time::Duration::from_millis(16)).await;
        }
    });
}
fn center(name: &str) -> [f32; 2] {
    let b = positions().lock().unwrap()[name];
    [b[0] + b[2] / 2., b[1] + b[3] / 2.]
}
fn native_ready() -> bool {
    INPUTS.with_borrow(|inputs| {
        inputs.first().is_some_and(|input| {
            unsafe { input.superview() }.is_some_and(|parent| {
                !parent.isHidden()
                    && parent.bounds().size == NSSize::new(400., 200.)
                    && input.frame().size == parent.bounds().size
            })
        })
    })
}
fn assert_native_hit(local: [f32; 2], covered: bool) {
    INPUTS.with_borrow(|inputs| {
        let input = inputs.first().expect("native input mounted");
        let parent = unsafe { input.superview() }.unwrap();
        let y = if parent.isFlipped() {
            f64::from(local[1])
        } else {
            parent.bounds().size.height - f64::from(local[1])
        };
        let point = parent.convertPoint_toView(
            NSPoint::new(f64::from(local[0]), y),
            unsafe { parent.superview() }.as_deref(),
        );
        let hit = parent.hitTest(point);
        if covered {
            assert!(
                hit.is_none(),
                "actual overlay/clip must exclude native AppKit input at {local:?}"
            );
        } else {
            assert!(
                hit.as_deref()
                    .is_some_and(|v| std::ptr::eq(v, input.as_ref())),
                "uncovered native input must recover at {local:?}"
            );
        }
    });
}
fn assert_covered_point(name: &str) {
    let point = center(name);
    let slot = positions().lock().unwrap()["slot"];
    let local = [point[0] - slot[0], point[1] - slot[1]];
    assert!(
        local[0] > 0. && local[0] < slot[2] && local[1] > 0. && local[1] < slot[3],
        "{name} click must overlap the native slot, got {local:?} in {slot:?}"
    );
    assert_native_hit(local, true);
}
struct Input(Retained<NSView>);
impl NativeComponent for Input {
    fn view(&self) -> Retained<NSView> {
        self.0.clone()
    }
    fn set_prop(&mut self, _: &str, _: Option<&serde_json::Value>) {}
}
#[component]
fn Fixture() -> impl IntoElement {
    octarium_ui_theme::occlusion::Occlusion::install();
    super::presentation::install();
    let owner = Owner::current();
    let viewport = element_ref();
    measured("slot", viewport);
    let clips = super::presentation::capture_clips().unwrap();
    let slot = {
        let _clips = clips.enter();
        octarium_ui_theme::native::clip_scope(
            viewport,
            || 12.,
            || {
                octarium_ui_theme::native::present(
                    native("probe"),
                    view().relative().w(px(400.)).h(px(200.)),
                    |native| native.w(px(400.)).h(px(200.)),
                )
            },
        )
    };
    assert_eq!(
        Owner::current(),
        owner,
        "presentation must preserve the retained owner"
    );
    let open = signal(false);
    let dialog = signal(false);
    let trigger = element_ref();
    measured("trigger", trigger);
    view()
        .w_full()
        .h_full()
        .relative()
        .child(
            octarium_ui_theme::occlusion::menu()
                .open(move || Some(open.get()))
                .on_open_change(move |event: &nsh_base::MenuEvent| {
                    if let nsh_base::MenuEvent::OpenChange(next, _) = event {
                        open.set(*next);
                    }
                })
                .on_position(|event: &nsh_base::MenuEvent| {
                    if let nsh_base::MenuEvent::Position(_, b, _) = event {
                        positioned("menu", b);
                    }
                })
                .trigger(
                    nsh_base::button()
                        .element_ref(&trigger)
                        .w(px(100.))
                        .h(px(36.))
                        .child(text("Open")),
                )
                .child(
                    nsh_base::menu_item()
                        .w(px(180.))
                        .h(px(40.))
                        .on_select(move || {
                            ACTIONS.fetch_add(1, Ordering::SeqCst);
                            dialog.set(true);
                        })
                        .child(text("Show Dialog")),
                ),
        )
        .child(
            view()
                .element_ref(&viewport)
                .relative()
                .w(px(400.))
                .h(px(200.))
                .child(slot),
        )
        .child(when(
            move || dialog.get(),
            move || {
                octarium_ui_theme::occlusion::modal();
                let confirm = octarium_ui_theme::occlusion::region(|| true);
                measured("confirm", confirm);
                nsh_base::dialog()
                    .label("Test Dialog")
                    .close_on_swipe(false)
                    .child(
                        view()
                            .w_full()
                            .h_full()
                            .items_center()
                            .justify_center()
                            .child(
                                nsh_base::button()
                                    .element_ref(&confirm)
                                    .w(px(160.))
                                    .h(px(50.))
                                    .on_press(move || {
                                        CONFIRMS.fetch_add(1, Ordering::SeqCst);
                                        dialog.set(false);
                                    })
                                    .child(text("Confirm")),
                            ),
                    )
            },
        ))
}
fn click(
    w: &mut nsh_platform_gpui::gpui::Window,
    cx: &mut nsh_platform_gpui::gpui::App,
    p: [f32; 2],
) {
    use nsh_platform_gpui::gpui::*;
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(p[0]), px(p[1])),
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: point(px(p[0]), px(p[1])),
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
}
pub fn run() {
    use g::AppContext;
    use nsh_platform_gpui::{AppOptions, AppView, Components, gpui as g};
    gpui_platform::application().run(|cx| {
        let components=Components::default();
        components.register("probe",Rc::new(|context| {
            let mtm=MainThreadMarker::new().unwrap();
            let input = NSView::initWithFrame(NSView::alloc(mtm),NSRect::new(NSPoint::new(0.,0.),NSSize::new(400.,200.)));
            INPUTS.with_borrow_mut(|inputs| inputs.push(input.clone()));
            Box::new(super::native::Host::new(Box::new(Input(input))).with_context(context))
        }));
        let h=cx.open_window(g::WindowOptions {show:false,focus:false,window_bounds:Some(g::WindowBounds::Windowed(g::Bounds::new(g::point(g::px(0.),g::px(0.)),g::size(g::px(500.),g::px(300.))))),..Default::default()},|w,cx| cx.new(|cx| {
            let v=AppView::new(AppOptions {components,..Default::default()},w,cx);
            v.load(nsh_platform_gpui::App::Rust(nsh_platform_gpui::Root::of::<Fixture>())); v
        })).unwrap();
        let any: g::AnyWindowHandle = h.into();
        cx.spawn(async move |cx| {
            for _ in 0..80 {
                cx.background_executor().timer(std::time::Duration::from_millis(25)).await;
                any.update(cx,|_,w,cx| w.draw(cx).clear(cx)).unwrap();
                if native_ready() && positions().lock().unwrap().contains_key("trigger") {break;}
            }
            assert!(native_ready(),"production measurement must mount a visible native slot");
            assert_native_hit([200.,100.],false);
            assert_native_hit([0.,0.],true);
            // Placement schedules the next native prepaint automatically.
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            any.update(cx,|_,w,cx| {
                w.draw(cx).clear(cx);
                let slot = positions().lock().unwrap()["slot"];
                let p = g::point(g::px(slot[0]+200.),g::px(slot[1]+100.));
                let result = w.dispatch_event(g::PlatformInput::MouseDown(g::MouseDownEvent {
                    button: g::MouseButton::Left,
                    position: p,
                    click_count: 1,
                    ..Default::default()
                }),cx);
                assert!(result.propagate && !result.default_prevented,
                    "a settled native slot must keep NSH from consuming its original mouse down");
                w.dispatch_event(g::PlatformInput::MouseUp(g::MouseUpEvent {
                    button: g::MouseButton::Left,
                    position: p,
                    click_count: 1,
                    ..Default::default()
                }),cx);
            }).unwrap();
            any.update(cx,|_,w,cx| click(w,cx,center("trigger"))).unwrap();
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            any.update(cx,|_,w,cx| {w.draw(cx).clear(cx); assert_covered_point("menu"); click(w,cx,center("menu"));}).unwrap();
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            assert_eq!(ACTIONS.load(Ordering::SeqCst),1,"actual NSH Menu must receive the click above a native terminal slot");
            // A real default Slide modal must finish its entry before sampling
            // its final position; a fixed 100ms click tests an animation race.
            for _ in 0..24 {
                any.update(cx,|_,w,cx| w.draw(cx).clear(cx)).unwrap();
                cx.background_executor().timer(std::time::Duration::from_millis(25)).await;
            }
            INPUTS.with_borrow(|inputs| {
                use nsh_platform_macos::objc2::{msg_send, runtime::AnyObject};
                let parent = unsafe { inputs[0].superview() }.unwrap();
                let layer: Retained<AnyObject> = unsafe { msg_send![&*parent, layer] };
                let mask: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer, mask] };
                if let Some(mask) = mask {
                    let pieces: Option<Retained<nsh_platform_macos::objc2_foundation::NSArray<AnyObject>>> = unsafe { msg_send![&*mask, sublayers] };
                    assert!(pieces.is_some_and(|p| p.count() > 0), "a modal must block native input without erasing the whole terminal paint");
                }
            });
            assert_native_hit([30.,30.],true);
            any.update(cx,|_,w,cx| { assert_covered_point("confirm"); click(w,cx,center("confirm")); }).unwrap();
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            assert_eq!(CONFIRMS.load(Ordering::SeqCst),1,"actual NSH Dialog button must receive the click above a native terminal slot");
            // Reopen after the dialog has left; the same native host and menu
            // must still work, without remounting the terminal/editor.
            for _ in 0..24 {
                any.update(cx,|_,w,cx| w.draw(cx).clear(cx)).unwrap();
                cx.background_executor().timer(std::time::Duration::from_millis(25)).await;
            }
            assert_native_hit([200.,100.],false);
            INPUTS.with_borrow(|inputs| assert_eq!(inputs.len(),1,"overlays must retain the same native host"));
            any.update(cx,|_,w,cx| click(w,cx,center("trigger"))).unwrap();
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            any.update(cx,|_,w,cx| {w.draw(cx).clear(cx); assert_covered_point("menu"); click(w,cx,center("menu"));}).unwrap();
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            assert_eq!(ACTIONS.load(Ordering::SeqCst),2,"closing a dialog must not leave a stale native barrier");
            h.update(cx,|v,w,cx| { v.stop(); w.remove_window(); cx.quit(); }).unwrap();
            println!("Real hidden NSH/GPUI composition: menu action and modal confirmation are interactive");
        }).detach();
    });
}
