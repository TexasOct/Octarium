//! Window-local focus capabilities, keyed by logical tab and exact content kind.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_api::WorkspaceKey;
use octarium_store::workspaces::layout::{FocusTarget, LayoutFocus};

use crate::nsh::{
    ui::dock::pane::{Pane, PaneItem},
    window::ViewState,
};

#[cfg(test)]
mod tests;

pub(crate) type Restore = Rc<dyn Fn()>;
pub(crate) type Registry = Rc<RefCell<Vec<(WorkspaceKey, PaneItem, FocusTarget, Restore)>>>;
impl ViewState {
    pub(crate) fn register_content_focus(
        &self,
        workspace: WorkspaceKey,
        item: PaneItem,
        target: FocusTarget,
        restore: Restore,
    ) {
        let mut refs = self.content_focus.borrow_mut();
        refs.retain(|(w, i, t, _)| w != &workspace || i != &item || *t != target);
        refs.push((workspace.clone(), item.clone(), target, restore.clone()));
        let refs = self.content_focus.clone();
        cleanup(move || {
            refs.borrow_mut().retain(|(w, i, t, callback)| {
                w != &workspace || i != &item || *t != target || !Rc::ptr_eq(callback, &restore)
            })
        });
    }
    pub(crate) fn observe_content_focus(
        &self,
        workspace: &WorkspaceKey,
        item: &PaneItem,
        target: FocusTarget,
    ) {
        if self
            .model
            .with_untracked(|m| m.selected.as_ref() != Some(workspace))
        {
            return;
        }
        let owner = self.placements.with_untracked(|p| {
            p.destinations.iter().find_map(|((w, leaf), d)| {
                (w == workspace && d.selected.as_ref() == Some(item)).then_some(*leaf)
            })
        });
        if let Some(leaf) = owner.filter(|leaf| self.topology.with_untracked(|t| t.contains(*leaf)))
        {
            self.for_leaf(leaf.0).activate();
            self.focused_content.set(Some((
                workspace.clone(),
                LayoutFocus {
                    leaf: leaf.0 as u32,
                    target,
                },
            )));
        }
    }
    pub(crate) fn restore_content_focus(
        &self,
        workspace: &WorkspaceKey,
        focus: &LayoutFocus,
    ) -> bool {
        if self.navigation_blocked() {
            return false;
        }
        let owner = self.for_leaf(focus.leaf as usize);
        let selected = Pane::new(&owner).selected().get_untracked();
        let restore = self
            .content_focus
            .borrow()
            .iter()
            .find_map(|(w, item, target, restore)| {
                (w == workspace && Some(item) == selected.as_ref() && target == &focus.target)
                    .then(|| restore.clone())
            });
        if let Some(restore) = restore {
            restore();
            return self.focused_content.with_untracked(|current| {
                current
                    .as_ref()
                    .is_some_and(|(w, observed)| w == workspace && observed == focus)
            });
        }
        if focus.target == FocusTarget::Pane
            && let Some(element) = self
                .leaf_focus
                .with_untracked(|refs| refs.get(&owner.leaf_id()).copied())
        {
            element.focus();
            return true;
        }
        false
    }
}
