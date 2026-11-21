//! Commit the settled content tree against the version the window actually restored.
//! This module never sends an editor, terminal, or session command.
use octarium_api::WorkspaceKey;
use octarium_store::{
    persistence::client_store::{
        ClientStore, LayoutRecord, Patch, Selector, Versioned, WorkspaceLayout,
    },
    workspaces::layout::DesktopLayout,
};

use super::{
    Refusal, WorkspaceController,
    layout::{LayoutEffect, LayoutFence, LayoutIntent, LayoutPlan},
};
mod projection;

#[derive(Clone)]
pub(crate) struct ContentLayout {
    key: WorkspaceKey,
    record: Versioned<LayoutRecord>,
}
impl ContentLayout {
    pub(crate) fn read(store: &ClientStore, key: &WorkspaceKey) -> Self {
        Self {
            key: key.clone(),
            record: store.read(&Selector::layout(key.clone())),
        }
    }
    pub(crate) fn first_plain_terminal(
        &self,
    ) -> Option<octarium_domain::workspace::WorkspaceTerminalId> {
        use octarium_store::persistence::client_store::{PaneTree, TabContent};
        fn pick(tree: &PaneTree) -> Option<octarium_domain::workspace::WorkspaceTerminalId> {
            match tree {
                PaneTree::Split { first, second, .. } => pick(first).or_else(|| pick(second)),
                PaneTree::Pane { tabs, .. } => tabs.iter().find_map(|tab| match &tab.content {
                    TabContent::Workspace {
                        target:
                            octarium_domain::workspace::WorkspaceTabKey::Terminal { terminal_id },
                    } => Some(terminal_id.clone()),
                    _ => None,
                }),
            }
        }
        pick(&self.record.value.layout.panes)
    }
    pub(crate) fn desktop(&self) -> Result<DesktopLayout, String> {
        projection::desktop(&self.record.value.layout)
    }
    pub(crate) fn commit(
        &mut self,
        controller: &mut WorkspaceController,
        store: &ClientStore,
        desktop: &DesktopLayout,
    ) -> Result<(), String> {
        let selector = Selector::layout(self.key.clone());
        let current = store.read(&selector);
        // Auxiliary decisions update independent fields on the same record; rebase only if
        // the dock this window restored has not changed.
        if (current.revision != self.record.revision
            && projection::desktop(&current.value.layout)?
                != projection::desktop(&self.record.value.layout)?)
            || current.value.cleared
            || current.value.epoch != self.record.value.epoch
        {
            return Err("Workspace layout has changed; reopen the workspace".into());
        }
        let tabs = controller
            .tab_fence(&self.key)
            .map_err(|e| format!("Workspace layout: {e:?}"))?;
        let fence = LayoutFence {
            workspace: self.key.clone(),
            revision: current.revision.0,
            tabs,
        };
        let layout = projection::update(&current.value.layout, desktop)?;
        if layout == current.value.layout {
            return Ok(());
        }
        let LayoutEffect::Apply(effect) = controller
            .layout(
                LayoutIntent {
                    expected: fence.clone(),
                    change: layout,
                },
                &fence,
                |layout: WorkspaceLayout| Ok::<_, Refusal>(LayoutPlan::<_, ()>::Local(layout)),
            )
            .map_err(|e| format!("Workspace layout: {e:?}"))?
        else {
            unreachable!()
        };
        let result = store.submit(Patch::Layout {
            workspace: self.key.clone(),
            expected: current.revision,
            epoch: current.value.epoch,
            layout: effect.patch.clone(),
        });
        controller.layout_apply_finished(&effect.operation);
        let ticket = result.map_err(|e| e.to_string())?;
        self.record.value.layout = effect.patch;
        self.record.revision = ticket.accepted_revision();
        Ok(())
    }
}
