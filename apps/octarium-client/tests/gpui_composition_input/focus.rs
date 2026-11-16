//! Original, window-local AppKit events exercise native/native/NSH handoff.
//! The private window stays hidden and unfocused; no system event queue is used.
use std::{cell::Cell, collections::BTreeMap, rc::Rc, sync::{Mutex, OnceLock}, time::Duration};
use nsh_core::prelude::*;
use nsh_platform_macos::{NativeComponent, objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject, sel}, objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSView}, objc2_foundation::{NSPoint, NSRect, NSSize, NSString}};

static POSITIONS: OnceLock<Mutex<BTreeMap<&'static str, [f32;4]>>> = OnceLock::new();
static TEXT: OnceLock<Mutex<String>> = OnceLock::new();
thread_local! {
    static INPUTS: std::cell::RefCell<Vec<Retained<FocusView>>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn positions() -> &'static Mutex<BTreeMap<&'static str,[f32;4]>> { POSITIONS.get_or_init(Mutex::default) }
fn measured(name: &'static str, element: ElementRef) {
    spawn(async move { loop {
        if let Some(m)=element.measure().await { positions().lock().unwrap().insert(name,[m.page.x.0,m.page.y.0,m.frame.size.width.0,m.frame.size.height.0]); }
        timer(Duration::from_millis(16)).await;
    }});
}
fn center(name: &str) -> [f32;2] { let p=positions().lock().unwrap()[name]; [p[0]+p[2]/2.,p[1]+p[3]/2.] }

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "OctariumGpuiFocusRegression"]
    #[ivars = Cell<usize>]
    struct FocusView;
    impl FocusView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            let window=self.window().unwrap();
            eprintln!("[DEBUG-focus] native mouseDown delivered");
            assert!(window.makeFirstResponder(Some(self)));
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {}
        #[unsafe(method(keyDown:))]
        fn key_down(&self, _: &NSEvent) { self.ivars().set(self.ivars().get()+1); }
        #[unsafe(method(runProbe:))]
        fn run_probe(&self, _: Option<&AnyObject>) {
            let window=self.window().unwrap();
            let root=window.contentView().unwrap();
            let send_click=|name| {
                let p=center(name);
                let point=root.convertPoint_toView(NSPoint::new(f64::from(p[0]), if root.isFlipped() { f64::from(p[1]) } else {root.bounds().size.height-f64::from(p[1])}),None);
                eprintln!("[DEBUG-focus] {name} point {point:?} hit {:?}", root.hitTest(root.convertPoint_toView(root.convertPoint_fromView(point,None),unsafe{root.superview()}.as_deref())));
                for kind in [NSEventType::LeftMouseDown,NSEventType::LeftMouseUp] {
                    let event=NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(kind,point,NSEventModifierFlags::empty(),1.,window.windowNumber(),None,1,1,1.).unwrap();
                    window.sendEvent(&event);
                }
            };
            let type_key=|| {
                let text=NSString::from_str("x");
                let event=NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown,NSPoint::new(0.,0.),NSEventModifierFlags::empty(),1.,window.windowNumber(),None,&text,&text,false,7).unwrap();
                window.sendEvent(&event);
            };
            INPUTS.with_borrow(|inputs| {
                for (index,name) in [(0,"a"),(1,"b"),(0,"a")] {
                    send_click(name);
                    assert_eq!(window.firstResponder().as_deref().map(|r|r as *const _ as usize),Some(Retained::as_ptr(&inputs[index]) as usize),"native {name} must become the real first responder from an original mouse down");
                    type_key();
                }
                assert_eq!(inputs[0].ivars().get(),2);
                assert_eq!(inputs[1].ivars().get(),1);
                send_click("text");
                assert!(!inputs.iter().any(|input| window.firstResponder().as_deref().is_some_and(|r|r as *const _ as usize == Retained::as_ptr(input) as usize)),"clicking an NSH input must yield the old native first responder");
                type_key();
                assert_eq!(inputs[0].ivars().get(),2,"NSH text must not leak into terminal A");
                assert_eq!(inputs[1].ivars().get(),1,"NSH text must not leak into terminal B");
            });
            unsafe { let _: ()=msg_send![self, performSelector:sel!(checkText:), withObject:Option::<&AnyObject>::None, afterDelay:0.15_f64]; }
        }
        #[unsafe(method(checkText:))]
        fn check_text(&self, _:Option<&AnyObject>) {
            assert_eq!(TEXT.get().unwrap().lock().unwrap().as_str(),"x","the real NSH input must receive typed text after native A/B");
            println!("Real hidden GPUI focus: native A -> B -> A -> NSH input, original mouse/key events passed");
            std::process::exit(0);
        }
    }
);
struct Input(Retained<FocusView>);
impl NativeComponent for Input {
    fn view(&self)->Retained<NSView> { self.0.clone().into_super() }
    fn set_prop(&mut self,_:&str,_:Option<&serde_json::Value>) {}
}
#[component]
fn Fixture()->impl IntoElement {
    super::presentation::install();
    let a=element_ref(); let b=element_ref(); let text_ref=element_ref();
    measured("a",a); measured("b",b); measured("text",text_ref);
    let draft=signal(String::new());
    view().w_full().h_full()
        .child(view().flex_row().child(view().element_ref(&a).child(octarium_ui_theme::native::present(native("focus"),view().relative().w(px(180.)).h(px(160.)),|n|n)))
            .child(view().element_ref(&b).child(octarium_ui_theme::native::present(native("focus"),view().relative().w(px(180.)).h(px(160.)),|n|n))))
        .child(nsh_base::input().element_ref(&text_ref).label("Focus regression input").w(px(300.)).h(px(40.)).value(move||draft.get()).on_change(move|s:&str| {draft.set(s.to_owned()); *TEXT.get_or_init(Mutex::default).lock().unwrap()=s.to_owned();}))
}
pub fn run() {
    use nsh_platform_gpui::{AppOptions,AppView,Components,gpui as g}; use g::AppContext;
    std::thread::spawn(||{ std::thread::sleep(Duration::from_secs(20)); eprintln!("private GPUI focus regression timeout"); std::process::exit(1); });
    TEXT.get_or_init(Mutex::default);
    gpui_platform::application().run(|cx| {
        let components=Components::default();
        components.register("focus",Rc::new(|context| {
            let view=FocusView::alloc(MainThreadMarker::new().unwrap()).set_ivars(Cell::new(0));
            let view:Retained<FocusView>=unsafe {msg_send![super(view),initWithFrame:NSRect::new(NSPoint::new(0.,0.),NSSize::new(180.,160.))]};
            INPUTS.with_borrow_mut(|inputs|inputs.push(view.clone()));
            Box::new(super::native::Host::new(Box::new(Input(view))).with_context(context))
        }));
        let h=cx.open_window(g::WindowOptions{show:false,focus:false,window_bounds:Some(g::WindowBounds::Windowed(g::Bounds::new(g::point(g::px(0.),g::px(0.)),g::size(g::px(400.),g::px(240.))))),..Default::default()},|w,cx|cx.new(|cx| {
            let view=AppView::new(AppOptions{components,..Default::default()},w,cx);view.load(nsh_platform_gpui::App::Rust(nsh_platform_gpui::Root::of::<Fixture>()));view
        })).unwrap();
        let any:g::AnyWindowHandle=h.into();
        cx.spawn(async move|cx| {
            for _ in 0..40 { cx.background_executor().timer(Duration::from_millis(25)).await; any.update(cx,|_,w,cx|w.draw(cx).clear(cx)).unwrap(); }
            assert_eq!(positions().lock().unwrap().len(),3);
            INPUTS.with_borrow(|inputs| unsafe {let _:()=msg_send![&*inputs[0],performSelector:sel!(runProbe:),withObject:Option::<&AnyObject>::None,afterDelay:0.05_f64];});
        }).detach();
    });
}
