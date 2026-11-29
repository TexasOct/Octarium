//! How the host that draws resolves window-derived geometry, and whether the
//! window is being dragged right now.
//!
//! The two client hosts price a window-resize step differently. The AppKit host
//! lays the shell out on an engine thread, blocks the main thread on the result
//! for every step, and draws text with CoreText into per-layer backing stores,
//! so a fractional change of a length that is merely a factor of the window
//! costs far more than it shows. The GPUI host lays out in-process and paints on
//! the GPU, so it keeps the window's own sub-point value.
//!
//! The host installs a [`Viewport`] once, above the shell; every helper here
//! answers exactly when none is installed, which is what tests, previews and a
//! host that draws nothing get. Breakpoints are never resolved through this:
//! they read the window directly so a step across one lands on the step that
//! crosses it.

use std::rc::Rc;

use nsh_core::prelude::*;

/// A host's resolution for continuous window-derived lengths, plus its answer
/// for "is the window being dragged".
#[derive(Clone)]
pub struct Viewport {
    length: Rc<dyn Fn(f32) -> f32>,
    live: Rc<dyn Fn() -> bool>,
}

impl Viewport {
    /// `length` resolves one continuous length; `live` reports a window drag.
    pub fn new(length: impl Fn(f32) -> f32 + 'static, live: impl Fn() -> bool + 'static) -> Self {
        Self {
            length: Rc::new(length),
            live: Rc::new(live),
        }
    }

    /// Provides this host's answers under the current owner.
    pub fn install(self) {
        provide_context(self);
    }
}

fn installed() -> Option<Viewport> {
    use_context::<Viewport>()
}

/// One continuous, window-derived length, resolved for the host that draws.
///
/// For a width that only positions or sizes a box against the window, not for a
/// breakpoint: [`size`]'s width is snapped, so a comparison against one must
/// read [`window`] instead.
pub fn length(value: f32) -> f32 {
    installed().map_or(value, |viewport| (viewport.length)(value))
}

/// The window's size, resolved for the host that draws.
pub fn size() -> Size<Points> {
    let window = window();
    let Some(viewport) = installed() else {
        return window;
    };
    Size::new(
        Points((viewport.length)(window.width.0)),
        Points((viewport.length)(window.height.0)),
    )
}

/// Whether the window is being resized right now.
///
/// Work that only has to land at the size the drag ends on can wait: a program's
/// PTY resize, a native editor's measurement, a media fit. `false` when no host
/// says, so nothing is deferred where the answer is unknown.
pub fn live_resize() -> bool {
    installed().is_some_and(|viewport| (viewport.live)())
}
