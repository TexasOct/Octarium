//! Feature-owned bodies for dock tabs, keyed by registered kind id.
//!
//! The dock card owns geometry, focus and the tab strip; a kind that renders
//! entirely inside the dock registers how to build its body here instead of
//! being named by the card.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;

use super::{ViewState, pane::item::PaneItem};

pub(crate) type TabCopy = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;
pub(crate) type TabBody = Rc<dyn Fn(ViewState, PaneItem, TabCopy) -> AnyElement>;

#[derive(Default)]
pub(crate) struct TabBodies(Vec<(&'static str, TabBody)>);

impl TabBodies {
    pub(crate) fn register(&mut self, id: &'static str, body: TabBody) {
        self.0.push((id, body));
    }

    pub(crate) fn body(&self, kind: &str) -> Option<TabBody> {
        self.0
            .iter()
            .find(|(id, _)| *id == kind)
            .map(|(_, body)| body.clone())
    }

    pub(crate) fn has(&self, kind: &str) -> bool {
        self.0.iter().any(|(id, _)| *id == kind)
    }
}
