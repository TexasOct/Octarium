//! Registered close targets: one kit per resource kind builds consent facts
//! and pane snapshots from its own identity. Close policy only routes.
use std::{any::Any, rc::Rc};

use octarium_ui_surface::window::close::{CloseKind, CloseKindSources, CloseSnapshots};

use crate::nsh::window::{ViewState, pane::item::PaneItem};

pub(crate) type Requirement = fn(&ViewState, &dyn Any) -> Option<CloseKind>;
pub(crate) type Snapshot = fn(&ViewState, &[PaneItem]) -> Option<Box<dyn Any>>;

#[derive(Clone)]
pub(crate) struct Kit {
    pub(crate) id: &'static str,
    pub(crate) requirement: Requirement,
    pub(crate) snapshot: Snapshot,
}

#[derive(Clone)]
pub(crate) struct CloseTargets {
    kits: Vec<Kit>,
    sources: Rc<CloseKindSources>,
}

impl CloseTargets {
    pub(crate) fn new(sources: Rc<CloseKindSources>) -> Self {
        Self {
            kits: super::kinds::kits(),
            sources,
        }
    }

    fn kit(&self, id: &str) -> Option<&Kit> {
        self.kits.iter().find(|kit| kit.id == id)
    }

    pub(crate) fn requirement(&self, state: &ViewState, item: &PaneItem) -> CloseKind {
        self.kit(item.kind())
            .and_then(|kit| (kit.requirement)(state, item.identity()))
            .unwrap_or(CloseKind::Direct)
    }

    /// Pane-scoped snapshots, so the registered kinds count only these tabs.
    pub(crate) fn snapshots(&self, state: &ViewState, items: &[PaneItem]) -> PaneSnapshots {
        PaneSnapshots {
            entries: self
                .kits
                .iter()
                .filter_map(|kit| Some((kit.id, (kit.snapshot)(state, items)?)))
                .collect(),
        }
    }

    pub(crate) fn window_snapshots(&self, state: &ViewState) -> super::kinds::WindowSnapshots {
        super::kinds::window_snapshots(state)
    }
}

pub(crate) struct PaneSnapshots {
    entries: Vec<(&'static str, Box<dyn Any>)>,
}

impl CloseSnapshots for PaneSnapshots {
    fn snapshot(&self, kind: &'static str) -> Option<&dyn Any> {
        self.entries
            .iter()
            .find(|(id, _)| *id == kind)
            .map(|(_, snapshot)| snapshot.as_ref())
    }
}
