//! Captured Root/sequence fences; no resource cleanup or persistence authority.
use std::rc::Rc;

use gpui_kit::{App, WeakEntity, Window, base::Root};

use super::WindowHost;
use crate::{CloseResolution, HostScope};

pub type WindowCloseSink = dyn Fn(WindowCloseRequest, &mut Window, &mut App);

/// Opaque original request. Cloning preserves its exact host and sequence.
#[derive(Clone, Debug)]
pub struct WindowCloseRequest {
    host: HostScope,
    sequence: u64,
}

pub(super) struct State {
    identity: HostScope,
    sequence: u64,
    pending: Option<WindowCloseRequest>,
    pub root: Option<WeakEntity<Root>>,
    sink: Rc<WindowCloseSink>,
}

impl State {
    pub fn new(sink: Rc<WindowCloseSink>) -> Self {
        Self {
            identity: HostScope::new(),
            sequence: 0,
            pending: None,
            root: None,
            sink,
        }
    }
}

impl WindowHost {
    fn is_current(&self, window: &Window) -> bool {
        window.window_handle() == self.window
            && self.state.borrow().root.as_ref().is_some_and(|original| {
                window
                    .root::<Root>()
                    .flatten()
                    .is_some_and(|root| root.entity_id() == original.entity_id())
            })
    }

    /// Same admission path for native close and application-owned controls.
    /// Returns false for a repeated action or a replaced/wrong Root. The sink is
    /// invoked outside the state borrow, so synchronous owner decisions work.
    pub fn request_close(&self, window: &mut Window, cx: &mut App) -> bool {
        if !self.is_current(window) {
            return false;
        }
        let (request, sink) = {
            let mut state = self.state.borrow_mut();
            if state.pending.is_some() {
                return false;
            }
            let Some(sequence) = state.sequence.checked_add(1) else {
                return false;
            };
            state.sequence = sequence;
            let request = WindowCloseRequest {
                host: state.identity,
                sequence,
            };
            state.pending = Some(request.clone());
            (request, state.sink.clone())
        };
        sink(request, window, cx);
        true
    }

    pub fn is_closing(&self) -> bool {
        self.state.borrow().pending.is_some()
    }

    /// Only the original admitted owner outcome can remove this installation.
    /// Pending keeps the Root mounted; Cancelled/Refused permit a later request.
    /// Async owners enter the originating window, then pass that Window here.
    pub fn resolve_close(
        &self,
        request: &WindowCloseRequest,
        resolution: CloseResolution,
        window: &mut Window,
        _cx: &mut App,
    ) -> bool {
        if !self.is_current(window) {
            return false;
        }
        let mut state = self.state.borrow_mut();
        if !state.pending.as_ref().is_some_and(|original| {
            original.host == request.host && original.sequence == request.sequence
        }) {
            return false;
        }
        match resolution {
            CloseResolution::Pending => {}
            CloseResolution::Cancelled | CloseResolution::Refused => state.pending = None,
            CloseResolution::Accepted => {
                state.pending = None;
                // Invalidate this installation before any further callback.
                state.root = None;
                window.remove_window();
            }
        }
        true
    }
}
