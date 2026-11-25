//! Check the locked NSH backend's own clip and input behavior, without the old bridge.
use std::{
    cell::RefCell,
    ptr::NonNull,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use nsh_core::prelude::*;
use nsh_platform_gpui::{
    App as NshApp, AppOptions, AppView, Components, NativeComponent, Root,
    gpui::{self as g, AppContext, IntoElement as _},
};
use nsh_platform_macos::{
    objc2::{MainThreadMarker, MainThreadOnly, rc::Retained},
    objc2_app_kit::NSView,
    objc2_foundation::{NSRect, NSSize},
};

use super::{nsh_probe::appkit_click, terminal_probe::hits_grid};

static OVERLAY_PRESSES: AtomicUsize = AtomicUsize::new(0);
static CONTROL_PRESSES: AtomicUsize = AtomicUsize::new(0);

struct Fixture;
impl Component for Fixture {
    type Props = ();
    type Event = NoEvent;

    fn view(_: (), _: Scope<NoEvent>) -> impl IntoElement {
        view()
            .w_full()
            .h_full()
            .relative()
            .child(
                view()
                    .absolute()
                    .left(px(24.))
                    .top(px(24.))
                    .w(px(280.))
                    .h(px(160.))
                    .rounded(px(24.))
                    .overflow_hidden()
                    .child(native("native-view-probe").w_full().h_full()),
            )
            .child(
                view().absolute().left(px(72.)).top(px(60.)).child(
                    nsh_base::button()
                        .w(px(100.))
                        .h(px(48.))
                        .on_press(|| {
                            OVERLAY_PRESSES.fetch_add(1, Ordering::SeqCst);
                        })
                        .child(text("NSH overlay")),
                ),
            )
            .child(
                view().absolute().left(px(310.)).top(px(60.)).child(
                    nsh_base::button()
                        .w(px(40.))
                        .h(px(48.))
                        .on_press(|| {
                            CONTROL_PRESSES.fetch_add(1, Ordering::SeqCst);
                        })
                        .child(text("Test")),
                ),
            )
    }
}

struct Host(Retained<NSView>, Option<g::NativeView>);
impl NativeComponent for Host {
    fn render(&mut self, window: &mut g::Window, cx: &mut g::App) -> Option<g::AnyElement> {
        // SAFETY: created unparented on the main thread; only GPUI places it.
        let native = self.1.get_or_insert_with(|| unsafe {
            g::NativeView::new(NonNull::from(&*self.0).cast(), window, cx).unwrap()
        });
        Some(native.clone().into_any_element())
    }

    fn input_overlays(&self) -> Vec<Option<g::Bounds<g::Pixels>>> {
        vec![Some(g::Bounds::new(g::point(g::px(48.), g::px(36.)), g::size(g::px(100.), g::px(48.))))]
    }

    fn set_prop(
        &mut self,
        _: &str,
        _: Option<&serde_json::Value>,
        _: &mut g::Window,
        _: &mut g::App,
    ) {
    }
}

pub(super) fn run() {
    gpui_platform::application().run(|cx| {
        cx.set_activation_policy(g::ActivationPolicy::Regular);
        cx.activate(true);
        let observed = Rc::new(RefCell::new(None));
        let mounted = observed.clone();
        let components = Components::default();
        components.register("native-view-probe", Rc::new(move |_| {
            let mtm = MainThreadMarker::new().unwrap();
            let grid = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
            *mounted.borrow_mut() = Some(grid.clone());
            Box::new(Host(grid, None))
        }));
        let window = cx.open_window(
            g::WindowOptions {
                window_bounds: Some(g::WindowBounds::Windowed(g::Bounds::new(
                    g::point(g::px(40.), g::px(40.)),
                    g::size(g::px(360.), g::px(240.)),
                ))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| {
                let view = AppView::new(AppOptions { components, ..Default::default() }, window, cx);
                view.load(NshApp::Rust(Root::new::<Fixture>(|| ())));
                view
            }),
        ).unwrap();
        let any: g::AnyWindowHandle = window.into();
        cx.spawn(async move |cx| {
            let mut ready = None;
            for _ in 0..120 {
                cx.background_executor().timer(Duration::from_millis(25)).await;
                if let Some(grid) = observed.borrow().as_ref()
                    && grid.frame().size == NSSize::new(280., 160.)
                {
                    ready = Some(grid.clone());
                    break;
                }
            }
            let grid = ready.expect("NSH component must place a NativeView");
            let win = grid.window().unwrap();
            win.makeKeyAndOrderFront(None);
            cx.background_executor().timer(Duration::from_millis(150)).await;
            assert!(win.isKeyWindow(), "the probe window must have keyboard focus");
            let content = win.contentView().unwrap();
            let rect = grid.convertRect_toView(grid.bounds(), Some(&content));
            let content_y = if content.isFlipped() {
                rect.origin.y
            } else {
                content.bounds().size.height - rect.origin.y - rect.size.height
            };
            let x = rect.origin.x;
            let uncovered_routes_native = hits_grid(&win, &grid, x + 26., content_y + 76.);
            let corner_routes_native = hits_grid(&win, &grid, x + 1., content_y + 1.);
            let covered_routes_native = hits_grid(&win, &grid, x + 76., content_y + 56.);
            appkit_click(&win, [(x + 306.) as f32, (content_y + 56.) as f32]);
            appkit_click(&win, [(x + 76.) as f32, (content_y + 56.) as f32]);
            cx.background_executor().timer(Duration::from_millis(200)).await;
            let control = CONTROL_PRESSES.load(Ordering::SeqCst);
            let overlay = OVERLAY_PRESSES.load(Ordering::SeqCst);
            println!("NSH NativeView at ({x}, {content_y}): uncovered_routes_native={uncovered_routes_native} corner_routes_native={corner_routes_native} covered_routes_native={covered_routes_native} overlay_presses={overlay} control_presses={control}");
            let passed = control == 1
                && uncovered_routes_native
                && !corner_routes_native
                && !covered_routes_native
                && overlay == 1;
            if !passed {
                eprintln!("NSH NativeView routing failed; expected uncovered=true, corner=false, covered=false, overlay=1, control=1");
            }
            any.update(cx, |_, window, cx| {
                window.remove_window();
                cx.quit();
            }).unwrap();
            if !passed {
                std::process::exit(1);
            }
        }).detach();
    });
}
