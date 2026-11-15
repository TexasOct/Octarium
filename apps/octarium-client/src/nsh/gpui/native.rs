//! Mount the existing AppKit component in a GPUI Fast native surface.
//! This deliberately does not translate NSTextView/Grid input into GPUI input.
use nsh_platform_gpui::{
    NativeComponent,
    gpui::{
        AnyElement, AnyWindowHandle, App, AsyncApp, Bounds, Pixels, Window,
        WindowCompositionSurface,
    },
};
use nsh_platform_macos::{
    NativeComponent as AppKitComponent,
    objc2::rc::Retained,
    objc2_app_kit::{NSAutoresizingMaskOptions, NSView},
    objc2_foundation::{NSPoint, NSRect, NSSize},
};

mod edit;
mod keyboard;
pub(super) mod lifecycle;
pub(super) mod placement;
use lifecycle::{Event, record};

pub(super) struct Host {
    host: Box<dyn AppKitComponent>,
    surface: Option<Surface>,
    scale: f32,
    keyboard: Option<keyboard::Keyboard>,
    occluded: bool,
    placed: bool,
    placement: placement::Placement,
}

struct Surface {
    surface: WindowCompositionSurface,
    window: AnyWindowHandle,
    cx: AsyncApp,
}

impl Host {
    pub(super) fn new(host: Box<dyn AppKitComponent>) -> Self {
        record(Event::HostCreated);
        Self {
            host,
            surface: None,
            scale: 1.0,
            keyboard: None,
            occluded: false,
            placed: false,
            placement: placement::Placement::default(),
        }
    }

    fn mount(&mut self, window: &Window, cx: &App) {
        self.scale = window.scale_factor();
        if self.surface.is_some() {
            return;
        }
        let surface = window
            .enable_window_composition()
            .and_then(|composition| composition.create_native_surface())
            .expect("GPUI Fast native composition is required for Octarium's AppKit input hosts");
        record(Event::SurfaceCreated);
        // Keep cleanup ownership even if getting the platform handle fails.
        let owned = Surface {
            surface,
            window: window.window_handle(),
            cx: cx.to_async(),
        };
        let platform = owned.surface.platform_surface().expect("native surface");
        let handle = platform.platform_handle().expect("native surface handle");
        let address = *handle
            .downcast_ref::<usize>()
            .expect("GPUI Fast macOS native surface provides an NSView pointer");
        assert_ne!(address, 0, "GPUI Fast returned a null native surface");
        // SAFETY: the macOS composition attachment documents this handle as an
        // NSView pointer. We retain a borrowed view; Surface owns its lifetime.
        let parent =
            unsafe { Retained::retain(address as *mut NSView) }.expect("retained native surface");
        let view = self.host.view();
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.setFrame(parent.bounds());
        parent.addSubview(&view);
        self.keyboard = Some(keyboard::Keyboard::new(view));
        platform.set_visible(false).expect("hide unplaced host");
        self.surface = Some(owned);
    }
}

impl NativeComponent for Host {
    fn render(&mut self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.mount(window, cx);
        // NSH may rebuild menus when chrome changes. Native prepaint follows
        // chrome rendering, so repair the current items, never a stale snapshot.
        edit::install();
        None
    }

    fn placed(&mut self, bounds: Option<Bounds<Pixels>>) {
        self.placed =
            bounds.is_some_and(|b| f32::from(b.size.width) > 0.0 && f32::from(b.size.height) > 0.0);
        let Some(surface) = &self.surface else {
            return;
        };
        let platform = surface.surface.platform_surface().expect("native surface");
        let Some(bounds) = bounds.filter(|bounds| {
            f32::from(bounds.size.width) > 0.0 && f32::from(bounds.size.height) > 0.0
        }) else {
            if self.placement.visibility_changed(false) {
                platform
                    .set_visible(false)
                    .expect("hide parked native host");
            }
            return;
        };
        let device_bounds = bounds.to_device_pixels(self.scale);
        if self.placement.bounds_changed(device_bounds) {
            platform
                .set_bounds(device_bounds)
                .expect("position native host");
        }
        let size = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        if self.placement.size_changed(size) {
            self.host.view().setFrame(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(f64::from(size[0]), f64::from(size[1])),
            ));
        }
        if self.placement.visibility_changed(!self.occluded) {
            platform
                .set_visible(!self.occluded)
                .expect("show unoccluded native host");
        }
    }

    fn set_prop(
        &mut self,
        name: &str,
        value: Option<&serde_json::Value>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.mount(window, cx);
        if name == "occluded" {
            self.occluded = value.and_then(serde_json::Value::as_bool).unwrap_or(false);
            let visible = self.placed && !self.occluded;
            if let Some(surface) = &self.surface
                && self.placement.visibility_changed(visible)
            {
                surface
                    .surface
                    .platform_surface()
                    .expect("native surface")
                    .set_visible(visible)
                    .expect("update native occlusion");
            }
        } else {
            self.host.set_prop(name, value);
        }
    }

    fn command(&mut self, name: &str, args: &serde_json::Value, window: &mut Window, cx: &mut App) {
        // Commands can arrive while hidden, without a render callback.
        self.mount(window, cx);
        // A late queued focus request must not steal focus from a popup or
        // resurrect a parked pane. Other protocol commands retain their custody.
        if name == "restoreFocus" && (!self.placed || self.occluded) {
            return;
        }
        self.host.command(name, args);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        record(Event::HostDropped);
        // Detach our view before releasing GPUI's parent. Terminal's own Drop
        // still runs and emits Dispose through the original frame protocol.
        self.keyboard.take();
        self.host.view().removeFromSuperview();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        record(Event::SurfaceDropped);
        if let Ok(platform) = self.surface.platform_surface() {
            let _ = platform.set_visible(false);
        }
        // A component may be dropped while GPUI's app is borrowed. Match the
        // backend's deferred native-surface teardown rather than reenter App.
        let surface = self.surface.clone();
        let window = self.window;
        record(Event::RemovalScheduled);
        self.cx
            .spawn(async move |cx| {
                let result = window.update(cx, |_, window, _| {
                    window
                        .enable_window_composition()?
                        .remove_surface(surface.id())
                });
                record(match result {
                    Ok(Ok(())) => Event::Removed,
                    Ok(Err(_)) => Event::RemoveFailed,
                    Err(_) => Event::WindowUnavailable,
                });
            })
            .detach();
    }
}
