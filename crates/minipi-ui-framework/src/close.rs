//! One close-admission authority shared by mounted controls and direct requests.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use crate::{HostScope, PanelKey};
use gpui_kit::component::dock::{BasePanelView, DockArea, PanelId, PanelState};
use gpui_kit::{App, Entity, SharedString, WeakEntity, Window};

pub(crate) type Removal = dyn Fn(&Entity<DockArea>, &mut Window, &mut App) + Send + Sync;
pub type CloseSink = dyn Fn(CloseRequest, &mut Window, &mut App) + Send + Sync;
type ControlAction = dyn Fn(&mut Window, &mut App) + Send + Sync;
#[derive(Clone)]
pub(crate) struct CloseControl {
    pub label: SharedString,
    pub invoke: Arc<ControlAction>,
}

#[derive(Clone)]
pub(crate) struct Target {
    pub key: Option<PanelKey>,
    pub panel: PanelId,
    pub view: Arc<dyn BasePanelView>,
    pub remove: Arc<Removal>,
    pub unavailable: bool,
    pub saved: PanelState,
}

impl Target {
    pub fn current_in(&self, area: &Entity<DockArea>, cx: &App) -> bool {
        area.read(cx)
            .panel(self.panel)
            .is_some_and(|view| Arc::ptr_eq(view, &self.view))
    }
}

#[derive(Clone)]
pub struct CloseRequest {
    pub(crate) host: HostScope,
    pub(crate) sequence: u64,
    pub(crate) target: Target,
}

impl CloseRequest {
    pub fn key(&self) -> Option<&PanelKey> {
        self.target.key.as_ref()
    }
    pub fn is_unavailable(&self) -> bool {
        self.target.unavailable
    }
    /// Exact captured leaf, for owner routing; it grants no resource authority.
    pub fn saved_leaf(&self) -> &PanelState {
        &self.target.saved
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseResolution {
    Pending,
    Accepted,
    Cancelled,
    Refused,
}

#[derive(Default)]
struct Pending {
    sequence: u64,
    requests: HashMap<PanelId, CloseRequest>,
    sink: Option<Arc<CloseSink>>,
}

pub(crate) struct CloseProtocol {
    pub identity: HostScope,
    pub scope: HostScope,
    pub area: WeakEntity<DockArea>,
    pending: Mutex<Pending>,
}

impl CloseProtocol {
    pub fn new(area: &Entity<DockArea>, scope: HostScope) -> Self {
        Self {
            identity: HostScope::new(),
            scope,
            area: area.downgrade(),
            pending: Mutex::new(Pending::default()),
        }
    }
    pub fn set_sink(&self, sink: Arc<CloseSink>) {
        self.pending.lock().expect("close protocol lock").sink = Some(sink);
    }
    pub fn has_sink(&self) -> bool {
        self.pending
            .lock()
            .expect("close protocol lock")
            .sink
            .is_some()
    }
    pub fn prune(&self, cx: &App) {
        let area = self.area.upgrade();
        self.pending
            .lock()
            .expect("close protocol lock")
            .requests
            .retain(|_, request| {
                area.as_ref()
                    .is_some_and(|area| request.target.current_in(area, cx))
            });
    }
    pub fn admit(&self, target: Target, cx: &App) -> Option<CloseRequest> {
        let area = self.area.upgrade()?;
        if target
            .key
            .as_ref()
            .is_some_and(|key| key.scope() != self.scope)
            || !target.current_in(&area, cx)
        {
            return None;
        }
        self.prune(cx);
        let mut pending = self.pending.lock().expect("close protocol lock");
        if pending.requests.contains_key(&target.panel) {
            return None;
        }
        pending.sequence = pending.sequence.checked_add(1)?;
        let request = CloseRequest {
            host: self.identity,
            sequence: pending.sequence,
            target,
        };
        pending
            .requests
            .insert(request.target.panel, request.clone());
        Some(request)
    }
    pub fn emit(&self, target: Target, window: &mut Window, cx: &mut App) {
        let sink = self
            .pending
            .lock()
            .expect("close protocol lock")
            .sink
            .clone();
        if let Some(sink) = sink
            && let Some(request) = self.admit(target, cx)
        {
            sink(request, window, cx);
        }
    }
    pub fn contains(&self, request: &CloseRequest) -> bool {
        request.host == self.identity
            && self
                .pending
                .lock()
                .expect("close protocol lock")
                .requests
                .get(&request.target.panel)
                .is_some_and(|original| {
                    original.sequence == request.sequence
                        && Arc::ptr_eq(&original.target.view, &request.target.view)
                })
    }
    pub fn is_closing(&self, panel: PanelId) -> bool {
        self.pending
            .lock()
            .expect("close protocol lock")
            .requests
            .contains_key(&panel)
    }
    pub fn finish(&self, request: &CloseRequest) {
        let mut pending = self.pending.lock().expect("close protocol lock");
        if request.host == self.identity
            && pending
                .requests
                .get(&request.target.panel)
                .is_some_and(|original| original.sequence == request.sequence)
        {
            pending.requests.remove(&request.target.panel);
        }
    }
}
