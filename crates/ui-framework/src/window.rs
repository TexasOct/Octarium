//! Normal Kit roots with window-local close admission.
//!
//! Call `gpui_kit::init` (and register application plugins/themes) before `open`.
//! The caller supplies platform chrome unchanged and retains all shutdown policy.
mod close;

pub use close::{WindowCloseRequest, WindowCloseSink};

use gpui_kit::base::Root;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Entity, Render, Window, WindowOptions};
use std::{cell::RefCell, rc::Rc};

/// Native options supplied by the original chrome owner.
pub struct WindowSpec {
    pub options: WindowOptions,
}

impl WindowSpec {
    pub fn new(options: WindowOptions) -> Self {
        Self { options }
    }
}

/// One Root installation, independent of application-wide quit authority.
#[derive(Clone)]
pub struct WindowHost {
    window: AnyWindowHandle,
    state: Rc<RefCell<close::State>>,
}

impl WindowHost {
    /// Construct content once, then mount it in the ordinary Kit Root. The
    /// builder may retain this host for window-bearing controls and decisions.
    /// `close` must resolve the captured request after the original owner settles.
    pub fn open<V: Render>(
        spec: WindowSpec,
        close: Rc<WindowCloseSink>,
        cx: &mut App,
        build: impl FnOnce(&Self, &mut Window, &mut App) -> Entity<V>,
    ) -> gpui_kit::Result<(Self, Entity<V>)> {
        let mut built = None;
        cx.open_window(spec.options, |window, cx| {
            let host = Self {
                window: window.window_handle(),
                state: Rc::new(RefCell::new(close::State::new(close))),
            };
            let content = build(&host, window, cx);
            let root = cx.new(|cx| Root::new(content.clone(), window, cx));
            host.state.borrow_mut().root = Some(root.downgrade());
            let captured = host.clone();
            window.on_window_should_close(cx, move |window, cx| {
                captured.request_close(window, cx);
                // Acceptance removes exactly this Root through resolve_close.
                false
            });
            built = Some((host, content));
            root
        })?;
        Ok(built.expect("window builder ran"))
    }

    pub fn window(&self) -> AnyWindowHandle {
        self.window
    }
}
