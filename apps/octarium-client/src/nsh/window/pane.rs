//! Leaf selection, splits and retained resource placement.
use super::*;

pub(crate) mod item;
pub(crate) mod placement;
pub(crate) mod projection;
pub(crate) mod terminal;

impl ViewState {
    pub(super) fn leaf(&self) -> LeafState {
        LeafState {
            selected: self.selected,
            session_surface: self.session_surface,
            selection_revision: self.selection_revision,
            agent_selection: self.agent_selection,
            agent_awaiting: self.agent_awaiting,
            session_awaiting: self.session_awaiting,
        }
    }

    pub(crate) fn for_leaf(&self, index: usize) -> Self {
        let leaf = self.leaves.with_untracked(|leaves| leaves[index].clone());
        Self {
            selected: leaf.selected,
            session_surface: leaf.session_surface,
            selection_revision: leaf.selection_revision,
            agent_selection: leaf.agent_selection,
            agent_awaiting: leaf.agent_awaiting,
            session_awaiting: leaf.session_awaiting,
            leaf_index: index,
            routed: false,
            ..self.clone()
        }
    }

    pub(crate) fn leaf_id(&self) -> LeafId {
        LeafId(self.leaf_index)
    }

    pub(crate) fn leaf_close_locked(&self) -> bool {
        self.closes
            .with(|q| q.requests.iter().any(|r| r.capture.leaf == self.leaf_id()))
    }

    pub(crate) fn retained_leaf_ids(&self) -> Vec<LeafId> {
        self.leaves
            .with(|leaves| (0..leaves.len()).map(LeafId).collect())
    }

    pub(crate) fn switch_pane(&self) {
        if self.navigation_blocked() {
            return;
        }
        self.cancel_file_preparation();
        self.topology.update(|tree| {
            let leaves = tree.leaves();
            let index = leaves
                .iter()
                .position(|id| *id == tree.active())
                .unwrap_or(0);
            tree.focus(leaves[(index + 1) % leaves.len()]);
        });
    }

    pub(crate) fn active(&self) -> Self {
        self.for_leaf(self.topology.with(|tree| tree.active().0))
    }

    pub(crate) fn active_content(&self) -> Self {
        let id = self.topology.with_untracked(|tree| {
            let active = tree.active();
            if self.is_git_leaf(active) {
                tree.leaves()
                    .into_iter()
                    .find(|id| !self.is_git_leaf(*id))
                    .unwrap_or(active)
            } else {
                active
            }
        });
        self.for_leaf(id.0)
    }

    pub(crate) fn active_session(&self) -> Memo<Option<SessionKey>> {
        let state = self.clone();
        computed(move || state.active().selected.get())
    }

    pub(crate) fn activate(&self) {
        if !self.navigation_blocked() {
            self.cancel_file_preparation();
            self.topology.update(|tree| tree.focus(self.leaf_id()));
        }
    }

    pub(crate) fn is_active(&self) -> Memo<bool> {
        let topology = self.topology;
        let id = self.leaf_id();
        computed(move || topology.with(|tree| tree.active() == id))
    }

    /// Additive real-resource placement admission for the next resource owner.
    /// Call only with an observed identity, not a label or active-workspace guess.
    pub(crate) fn place_resource(
        &self,
        resource: crate::nsh::window::pane::placement::ResourcePlacementId,
        leaf: LeafId,
    ) -> bool {
        if !self.resource_admitted(&resource, leaf) {
            return false;
        }
        self.placements.update(|p| p.place_resource(resource, leaf));
        true
    }

    pub(super) fn resource_admitted(
        &self,
        resource: &crate::nsh::window::pane::placement::ResourcePlacementId,
        leaf: LeafId,
    ) -> bool {
        !(self.navigation_blocked()
            || self.is_git_leaf(leaf)
            || !self.topology.with_untracked(|t| t.contains(leaf))
            || self.for_leaf(leaf.0).leaf_close_locked()
            || self.placements.with_untracked(|p| {
                p.resources.iter().any(|(known, origin)| {
                    resource.replaces(known) && self.for_leaf(origin.0).leaf_close_locked()
                })
            })
            || self.closes.with_untracked(|q| {
                q.requests.iter().any(|r| {
                    r.capture
                        .background
                        .iter()
                        .any(|known| resource.replaces(known))
                        || r.capture.workspace.as_ref() == Some(&resource.workspace)
                            && r.capture.resources.iter().any(|(_, identity)| {
                                resource.replaces(
                                    &crate::nsh::window::pane::placement::ResourcePlacementId {
                                        workspace: resource.workspace.clone(),
                                        identity: identity.clone(),
                                    },
                                )
                            })
                })
            }))
    }

    /// Window-owned reactive state, never owned by the menu/effect that split.
    pub(super) fn append_leaf(&self, id: LeafId) {
        assert_eq!(id.0, self.leaves.with_untracked(Vec::len));
        self.leaf_owner.run(|| self.make_leaf());
    }

    fn make_leaf(&self) {
        let selected = signal(None);
        let selection_revision = signal(0);
        let leaf = LeafState {
            selected,
            session_surface: signal(true),
            selection_revision,
            agent_selection: signal(agent::Selection::default()),
            agent_awaiting: signal(None),
            session_awaiting: signal(None),
        };
        self.leaves.update(|leaves| leaves.push(leaf));
        let previous = signal(None);
        effect(move || {
            let next = selected.get();
            if previous.get_untracked() != next {
                previous.set(next);
                selection_revision.update(|revision| *revision += 1);
            }
        });
    }

    pub(crate) fn git_tile_opener(&self) -> octarium_ui_files::view::git::tiled::Open {
        use octarium_ui_files::{
            git::reader::{GitAction, GitIntent},
            view::git::tiled::GitTile,
        };
        let state = self.clone();
        std::rc::Rc::new(move |scope, target| {
            let Some(connection) = &state.connection else {
                return;
            };
            let intent = state.model.with_untracked(|m| {
                let view = &m.git;
                if view.scope.as_ref() != Some(&scope) {
                    return None;
                }
                if target
                    .as_ref()
                    .is_some_and(|target| !view.knows_commit(target))
                {
                    return None;
                }
                let action = target
                    .clone()
                    .filter(|t| view.target.as_ref() != Some(t) || view.changes.is_none())
                    .map(GitAction::Changes);
                Some(action.map(|action| GitIntent {
                    scope: scope.clone(),
                    generation: view.generation,
                    action,
                }))
            });
            if let Some(intent) = intent
                && state.open_git_tile(GitTile { scope, target })
                && let Some(intent) = intent
            {
                let _ = connection.git_intent(intent);
            }
        })
    }

    pub(crate) fn open_git_tile(&self, tile: octarium_ui_files::view::git::tiled::GitTile) -> bool {
        use octarium_ui_surface::dock::tiling::Edge;
        if self.navigation_blocked() || self.active().leaf_close_locked() {
            return false;
        }
        let mut tree = self.topology.get_untracked();
        let existing = self
            .git_tile
            .with_untracked(|slot| slot.as_ref().map(|(id, _)| *id));
        let (id, fresh) = if let Some(id) = existing.filter(|id| tree.contains(*id)) {
            tree.focus(id);
            (id, false)
        } else {
            let Some(id) = tree.split_at(
                tree.active(),
                Edge::Right,
                octarium_domain::workspace::MAX_LAYOUT_NODES,
            ) else {
                return false;
            };
            (id, true)
        };
        self.cancel_file_preparation();
        batch(|| {
            if fresh {
                self.append_leaf(id);
                self.for_leaf(id.0).session_surface.set(false);
                self.git_maximized.set(false);
            }
            self.git_tile.set(Some((id, tile)));
            self.topology.set(tree);
        });
        if let Some(focus) = self
            .leaf_focus
            .with_untracked(|refs| refs.get(&id).copied())
        {
            focus.focus();
        }
        true
    }

    pub(crate) fn is_git_leaf(&self, id: LeafId) -> bool {
        self.git_tile
            .with_untracked(|tile| tile.as_ref().is_some_and(|(leaf, _)| *leaf == id))
    }

    pub(crate) fn close_git_tile(&self, id: LeafId) {
        if !self.navigation_blocked()
            && self
                .git_tile
                .with_untracked(|tile| tile.as_ref().is_some_and(|(leaf, _)| *leaf == id))
        {
            batch(|| {
                self.retire_closed_leaf(id);
                self.git_tile.set(None);
                self.git_maximized.set(false);
            });
        }
    }

    #[cfg(test)]
    pub(crate) fn split_leaf(&self, axis: Axis) -> Option<LeafId> {
        if self.navigation_blocked() || self.leaf_close_locked() {
            return None;
        }
        let mut tree = self.topology.get_untracked();
        let id = tree.split(
            self.leaf_id(),
            axis,
            octarium_domain::workspace::MAX_LAYOUT_NODES,
        )?;
        self.append_leaf(id);
        self.topology.set(tree);
        Some(id)
    }

    #[allow(dead_code)]
    pub(crate) fn split_selected_tab(&self, axis: Axis) -> Option<LeafId> {
        let item = crate::nsh::window::pane::projection::Pane::new(self)
            .selected()
            .get_untracked()?;
        let capture = self.capture_tab_drag(item)?;
        self.drop_tab_at(
            &capture,
            self.leaf_id(),
            match axis {
                Axis::Horizontal => octarium_ui_surface::dock::tiling::Edge::Right,
                Axis::Vertical => octarium_ui_surface::dock::tiling::Edge::Bottom,
            },
        )
    }

    /// Structural retirement is private to successful resource-close resolution.
    pub(crate) fn retire_closed_leaf(&self, id: LeafId) {
        if self.file_activating.get_untracked() {
            return;
        }
        let mut tree = self.topology.get_untracked();
        let Some(next) = tree.retire(id) else {
            return;
        };
        self.cancel_file_preparation();
        if next.0 == self.leaves.with_untracked(Vec::len) {
            self.append_leaf(next);
        }
        self.topology.set(tree);
        self.placements.update(|placements| {
            if placements.editor == Some(id) {
                placements.editor = Some(next);
            }
            if placements.terminal == Some(id) {
                placements.terminal = Some(next);
            }
            let workspace = self.model.with_untracked(|model| model.selected.clone());
            placements.resources.retain(|resource, leaf| {
                *leaf != id || Some(&resource.workspace) != workspace.as_ref()
            });
            let resources = &placements.resources;
            placements
                .canonical
                .retain(|_, resource| resources.contains_key(resource));
        });
    }
}
