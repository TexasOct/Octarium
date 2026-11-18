//! Session selection, creation and host custody.
use super::*;

pub(crate) mod agent;
pub(crate) mod hosts;

impl ViewState {
    pub(crate) fn navigate_messages(
        &self,
        source: &crate::nsh::ui::conversation::ReadingSource,
        action: crate::nsh::runtime::history::Navigation,
    ) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let Some(namespace) = source.2 else { return };
        if let Some(connection) = &self.connection {
            let intent = crate::nsh::runtime::history::NavigationIntent {
                namespace,
                sequence: NEXT.fetch_add(1, Ordering::Relaxed),
                action,
            };
            if let Err(error) = connection.sessions().navigate_messages(
                self.model.with_untracked(|model| model.request),
                source.0.clone(),
                intent,
            ) {
                self.model.update(|model| model.error = Some(error));
            }
        }
    }

    pub(crate) fn request_history(&self, key: SessionKey, _demand: crate::HistoryDemand) {
        let Some(connection) = &self.connection else {
            return;
        };
        let request = self.model.with_untracked(|model| model.request);
        if let Err(error) = connection.sessions().load_older(request, key) {
            self.model.update(|model| model.error = Some(error));
        }
    }
    #[cfg(test)]
    pub(in crate::nsh) fn fixture_selection(&self) -> agent::Selection {
        self.agent_selection.get()
    }
    /// The production poller's receipt drain, independently testable without a daemon.
    pub(super) fn dispatch_created_sessions(
        &self,
        created: Vec<octarium_ui_sessions::controller::CreatedSession>,
    ) {
        let model = self.model;
        for (index, leaf) in self.leaves.get_untracked().into_iter().enumerate() {
            let owner = self.for_leaf(index);
            let (selected, session_surface, selection_revision, agent_selection) = (
                leaf.selected,
                leaf.session_surface,
                leaf.selection_revision,
                leaf.agent_selection,
            );
            agent_selection.update(|selection| {
                selection.observe(created.clone());
                if !session_surface.get_untracked() {
                    selection.pending = None;
                    selection.created = None;
                }
            });
            // Outcomes are observed even when their original leaf cannot admit
            // navigation. Close/retirement discards navigation (never replays the
            // agent mutation, and never expands a captured close transaction).
            if owner.leaf_close_locked()
                || !self
                    .topology
                    .with_untracked(|tree| tree.contains(LeafId(index)))
            {
                agent_selection.set(agent::Selection::default());
                continue;
            }
            let destination = agent_selection.with_untracked(|selection| {
                let mut next = selection.clone();
                let destination = model.with_untracked(|model| {
                    next.destination(
                        model,
                        selected.get_untracked().as_ref(),
                        selection_revision.get_untracked(),
                        owner
                            .selected_host()
                            .is_some_and(|host| host.composer.composing().get_untracked())
                            || self.file_composing.get_untracked()
                            || !session_surface.get_untracked()
                            || self.navigation_blocked()
                            || owner
                                .selected_host()
                                .is_none_or(|host| host.composer.permission_source().is_none()),
                    )
                });
                (next, destination)
            });
            agent_selection.set(destination.0);
            if let Some(destination) = destination.1 {
                // A settled receipt gets one navigation admission attempt.
                // Composition can defer destination() above; close/placement
                // rejection here discards navigation, not the original outcome.
                owner.admit_session(destination.clone());
                agent_selection.update(|selection| selection.commit(&destination));
            }
        }
    }
    pub(crate) fn select_session(&self, key: SessionKey) {
        if self.routed {
            return self.active().select_session(key);
        }
        self.admit_session(key);
    }
    /// The one admitted path for manual, ordinary creation and agent receipts.
    /// No selection changes until every equivalent owner/capture is unlocked.
    pub(super) fn admit_session(&self, key: SessionKey) -> bool {
        use crate::nsh::ui::dock::{
            pane::PaneItem,
            placement::{ResourceIdentity, ResourcePlacementId},
        };
        if self.navigation_blocked()
            || self.leaf_close_locked()
            || !self
                .topology
                .with_untracked(|tree| tree.contains(self.leaf_id()))
        {
            return false;
        }
        let Some(resource) = self.model.with_untracked(|model| {
            (model.selected.as_ref() == Some(&key.workspace)).then_some(())?;
            let row = model.sessions.iter().find(|row| row.key == key)?;
            Some(ResourcePlacementId {
                workspace: key.workspace.clone(),
                identity: ResourceIdentity::Session {
                    authority_request: model.request,
                    key: key.clone(),
                    service: model.service.clone(),
                    incarnation: row.incarnation,
                    generation: row.generation,
                    revision: row.revision,
                },
            })
        }) else {
            return false;
        };
        let existing = self
            .placements
            .with_untracked(|placements| {
                placements.resources.iter().find_map(|(known, leaf)| {
                    (resource.replaces(known)
                        && self.topology.with_untracked(|tree| tree.contains(*leaf)))
                    .then_some(leaf.0)
                })
            })
            .or_else(|| {
                self.placements
                    .with_untracked(|p| {
                        p.destinations.iter().find_map(|((workspace, id), d)| {
                            (workspace == &key.workspace
                                && self.topology.with_untracked(|t| t.contains(*id))
                                && d.items.contains(
                                    &crate::nsh::ui::dock::pane::PaneItem::Session(key.clone()),
                                ))
                            .then_some(id.0)
                        })
                    })
                    .or_else(|| {
                        self.leaves.with_untracked(|leaves| {
                            leaves
                                .iter()
                                .enumerate()
                                .find(|(index, leaf)| {
                                    *index != self.leaf_index
                                        && self
                                            .topology
                                            .with_untracked(|tree| tree.contains(LeafId(*index)))
                                        && leaf.selected.get_untracked().as_ref() == Some(&key)
                                })
                                .map(|(index, _)| index)
                        })
                    })
            });
        let target = existing
            .map(|index| self.for_leaf(index))
            .unwrap_or_else(|| self.clone());
        let id = target.leaf_id();
        let item = PaneItem::Session(key.clone());
        if !self.resource_admitted(&resource, id)
            || self.placements.with_untracked(|placements| {
                placements
                    .destinations
                    .iter()
                    .any(|((workspace, leaf), tabs)| {
                        workspace == &key.workspace
                            && tabs.items.contains(&item)
                            && self.for_leaf(leaf.0).leaf_close_locked()
                    })
            })
            || self.leaves.with_untracked(|leaves| {
                leaves.iter().enumerate().any(|(index, leaf)| {
                    leaf.selected.get_untracked().as_ref() == Some(&key)
                        && self.for_leaf(index).leaf_close_locked()
                })
            })
        {
            return false;
        }
        if !self.ensure_session_host(&key) {
            return false;
        }
        if let Some(connection) = &self.connection
            && let Err(error) = connection
                .sessions()
                .focus(self.model.with_untracked(|m| m.request), key.clone())
        {
            self.model.update(|model| model.error = Some(error));
            return false;
        }
        self.cancel_file_preparation();
        self.closed_tabs.update(|tabs| {
            tabs.retain(|(workspace, known)| workspace != &key.workspace || known != &item)
        });
        batch(|| {
            self.placements.update(|placements| {
                placements.place_resource(resource, id);
                for ((workspace, leaf), tabs) in &mut placements.destinations {
                    if workspace == &key.workspace && *leaf != id {
                        tabs.items.retain(|known| known != &item);
                        if tabs.selected.as_ref() == Some(&item) {
                            tabs.selected = None;
                        }
                    }
                }
                let tabs = placements
                    .destinations
                    .entry((key.workspace.clone(), id))
                    .or_default();
                if !tabs.items.contains(&item) {
                    tabs.items.push(item.clone());
                }
                tabs.selected = Some(item.clone());
            });
            for (index, leaf) in self.leaves.get_untracked().iter().enumerate() {
                if index != id.0 && leaf.selected.get_untracked().as_ref() == Some(&key) {
                    leaf.selected.set(None);
                    leaf.selection_revision.update(|revision| *revision += 1);
                }
            }
            target.activate();
            target.selection_revision.update(|revision| *revision += 1);
            target.selected.set(Some(key));
            target.session_surface.set(true);
        });
        true
    }
    /// Ask for one new session in the selected workspace. The App opens it
    /// once the worker reports it and the workspace lists it; the request is
    /// never replayed.
    pub(crate) fn create_session(&self) {
        if self.routed {
            return self.active().create_session();
        }
        self.activate();
        if self.creating_blocked().get_untracked() {
            return;
        }
        let (Some(connection), Some(workspace)) = (
            &self.connection,
            self.model.with_untracked(|model| model.selected.clone()),
        ) else {
            return;
        };
        let Some(submission) = self.session_sequence.get_untracked().checked_add(1) else {
            return;
        };
        match connection.create_session(workspace, submission) {
            Ok(()) => {
                self.session_sequence.set(submission);
                self.session_awaiting.set(Some(submission));
            }
            Err(error) => self.model.update(|model| model.error = Some(error)),
        }
    }
    /// New-session presses are unavailable without an observed workspace,
    /// during composition, or while one creation is still open.
    pub(crate) fn creating_blocked(&self) -> Memo<bool> {
        let (model, composing, file_composing, terminal_composing, awaiting) = (
            self.model,
            self.composing(),
            self.file_composing,
            self.terminal_composing,
            self.session_awaiting,
        );
        let unavailable = self.connection.is_none();
        let state = self.clone();
        computed(move || {
            unavailable
                || state.navigation_blocked()
                || state.leaf_close_locked()
                || composing.get()
                || file_composing.get()
                || terminal_composing.get()
                || awaiting.get().is_some()
                || model.with(|model| {
                    !model.connected
                        || model.selected.is_none()
                        || model.service.is_none()
                        || model.creating.is_some()
                })
        })
    }
    /// Open the awaited created session once it is listed; drop the wait
    /// when the request settled without one (the worker reported the error).
    pub(super) fn follow_created_session(&self, next: &Model) {
        let Some(submission) = self.session_awaiting.get_untracked() else {
            return;
        };
        let created = next
            .created
            .as_ref()
            .filter(|(created, _)| *created == submission)
            .map(|(_, key)| key.clone());
        match created {
            Some(key) if next.sessions.iter().any(|row| row.key == key) => {
                if self.navigation_blocked() {
                    return;
                }
                self.session_awaiting.set(None);
                self.select_session(key);
            }
            // Created, but the observation has not listed it yet.
            Some(_) => {}
            // Settled without this session: the worker reported why.
            None if next.creation_settled >= submission => self.session_awaiting.set(None),
            // Not yet admitted, or still open.
            None => {}
        }
    }
    pub(super) fn agent_disabled(&self, choice: &octarium_api::snapshots::SettingChoice) -> bool {
        if self.routed {
            return self.active().agent_disabled(choice);
        }
        self.selected_host()
            .is_none_or(|host| host.composer.permission_source().is_none())
            || self.agent_awaiting.get().is_some()
            || self
                .current()
                .is_none_or(|row| !octarium_ui_sessions::controller::advertised(&row.agent, choice))
    }
    pub(super) fn new_agent_session(&self, choice: octarium_api::snapshots::SettingChoice) {
        if self.routed {
            return self.active().new_agent_session(choice);
        }
        if self.agent_disabled(&choice) {
            return;
        }
        let Some(target) = self.current().and_then(|row| row.agent.target.clone()) else {
            return;
        };
        let Some(submission) = self.agent_sequence.get().checked_add(1) else {
            return;
        };
        let intent = AgentIntent {
            target,
            choice,
            submission,
        };
        if let Some(port) = &self.port {
            match port.new_agent_session(intent.target.connection, intent.clone()) {
                Ok(()) => {
                    self.agent_sequence.set(submission);
                    self.agent_awaiting.set(Some(submission));
                    self.agent_selection.update(|selection| {
                        selection.created = None;
                        selection.pending = Some((intent, self.selection_revision.get()))
                    });
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }
}
pub(super) fn reconcile_selection(
    model: &Model,
    selected: Signal<Option<SessionKey>>,
    revision: Signal<u64>,
) {
    if selected.with(|key| {
        key.as_ref()
            .is_some_and(|key| !model.sessions.iter().any(|session| &session.key == key))
    }) {
        revision.update(|revision| *revision += 1);
        selected.set(None);
    }
}

// Both explicit navigation and receipt selection use the same hydration/focus
// entrance. A creation receipt never opens a runtime or sends editor contents.
