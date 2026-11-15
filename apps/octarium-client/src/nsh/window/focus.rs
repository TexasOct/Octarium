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
    /// An explicit terminal command may hand focus to its native host once.
    /// Mount/restore/visibility changes alone never create this intent.
    pub(crate) fn request_terminal_focus(&self, request: u64) {
        if self.terminal_focus_blocked.get_untracked() {
            return;
        }
        if let Some(workspace) = self.model.with_untracked(|m| m.selected.clone()) {
            // A previous acknowledgement is not proof the new dispatch reached
            // a live native responder (it may have unmounted meanwhile).
            self.focused_content.set(None);
            self.terminal_focus_request.set(Some((
                workspace,
                request,
                self.model.with_untracked(|m| m.request),
                std::time::Instant::now(),
            )));
        }
    }

    pub(crate) fn try_terminal_focus(&self, request: u64, visible: bool) {
        let Some((workspace, target, authority, at)) = self.terminal_focus_request.get_untracked()
        else {
            return;
        };
        if target != request {
            return;
        }
        let current = self
            .model
            .with_untracked(|m| m.selected.as_ref() == Some(&workspace) && m.request == authority);
        if !current
            || !visible
            || self.terminal_focus_blocked.get_untracked()
            || self.navigation_blocked()
            || self
                .closes
                .with_untracked(|q| q.unavailable || !q.requests.is_empty())
            || at.elapsed() > std::time::Duration::from_secs(3)
        {
            self.terminal_focus_request.set(None);
            return;
        }
        let leaf = self.placements.with_untracked(|p| {
            p.destinations.iter().find_map(|((w, leaf), d)| {
                (w == &workspace && d.selected == Some(PaneItem::Terminal(request)))
                    .then_some(*leaf)
            })
        });
        if let Some(leaf) = leaf.filter(|leaf| {
            self.topology
                .with_untracked(|tree| tree.contains(*leaf) && tree.active == *leaf)
        }) {
            let focus = LayoutFocus {
                leaf: leaf.0 as u32,
                target: FocusTarget::Terminal,
            };
            if self.restore_content_focus(&workspace, &focus) {
                self.terminal_focus_request.set(None);
            }
        } else {
            self.terminal_focus_request.set(None);
        }
    }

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
