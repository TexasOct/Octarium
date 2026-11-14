//! Window-owned session bodies. Placements move; native parents never do.
use std::{cell::Cell, rc::Rc};

use nsh_core::{
    element::reactive::{Owner, create_root},
    prelude::*,
};
use octarium_api::SessionKey;
use octarium_ui_sessions::{
    composer::{state::Composer, view::AgentActions},
    controller::mailbox::Watermarks,
};

use crate::nsh::{
    ui::dock::{
        pane::PaneItem,
        placement::{ResourceIdentity, ResourcePlacementId},
        tree::LeafId,
    },
    window::{Model, ViewState, session::reconcile_selection},
};

/// Revision/generation are receipt fences, not native-host identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HostId {
    pub(crate) key: SessionKey,
    pub(crate) incarnation: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct SessionHost {
    pub(crate) id: HostId,
    pub(crate) composer: Composer<Model>,
    pub(crate) model: Signal<Model>,
    owner: Owner,
    alive: Rc<Cell<bool>>,
    mounted: Rc<Cell<bool>>,
    retired: Signal<bool>,
}

impl PartialEq for SessionHost {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl SessionHost {
    pub(crate) fn live(&self) -> bool {
        self.alive.get() && self.owner.is_live()
    }

    /// The keyed row is the native parent's lifetime boundary. Dispose reactive
    /// custody only after that row's callbacks have been disconnected.
    pub(crate) fn mount(&self) {
        assert!(!self.mounted.replace(true), "session host mounted twice");
        let host = self.clone();
        cleanup(move || {
            host.mounted.set(false);
            host.dispose();
        });
    }

    fn dispose(&self) {
        self.alive.set(false);
        self.owner.dispose();
    }
}

/// Hard admission bound, not an eviction policy. Unknown or unresolved custody
/// remains retained; admission failure never destroys an existing native host.
pub(crate) const HOST_LIMIT: usize = 128;

impl ViewState {
    pub(crate) fn session_hosts(&self) -> Vec<SessionHost> {
        self.hosts.get()
    }

    pub(crate) fn selected_host(&self) -> Option<SessionHost> {
        let key = self.selected.get()?;
        let incarnation = self.model.with(|m| {
            m.sessions
                .iter()
                .find(|r| r.key == key)
                .map(|r| r.incarnation)
        })?;
        self.hosts.with(|hosts| {
            hosts
                .iter()
                .find(|h| {
                    h.id.key == key
                        && h.id.incarnation == incarnation
                        && !h.retired.get()
                        && self.placed_host_leaf(&h.id) == Some(self.leaf_id())
                })
                .cloned()
        })
    }

    /// A selected logical tab can be waiting for an incarnation transition.
    /// This is presentation, not permission to use the old native host.
    pub(crate) fn session_transition(&self) -> Option<octarium_i18n::message::MessageId> {
        use octarium_i18n::message::MessageId;
        let key = self.selected.get()?;
        if self.selected_host().is_some() || !self.session_surface.get() {
            return None;
        }
        let resource = self.model.with(|model| {
            let row = model.sessions.iter().find(|row| row.key == key)?;
            (model.selected.as_ref() == Some(&key.workspace)).then(|| ResourcePlacementId {
                workspace: key.workspace.clone(),
                identity: ResourceIdentity::Session {
                    key: key.clone(),
                    authority_request: model.request,
                    service: model.service.clone(),
                    incarnation: row.incarnation,
                    generation: row.generation,
                    revision: row.revision,
                },
            })
        })?;
        if !self.placements.with(|p| {
            p.resources
                .iter()
                .any(|(known, leaf)| resource.replaces(known) && *leaf == self.leaf_id())
        }) {
            return None;
        }
        Some(if self.navigation_blocked() {
            MessageId::SessionPreparingComposition
        } else if !self.session_replacement_admitted(&resource, self.leaf_id()) {
            MessageId::SessionPreparingClose
        } else if self.hosts.with(|hosts| hosts.len() >= HOST_LIMIT
            && !hosts.iter().any(|h| h.id.key == key
                && matches!(&resource.identity, ResourceIdentity::Session { incarnation, .. } if *incarnation == h.id.incarnation)
                && !h.retired.get())) {
            MessageId::SessionPreparingCapacity
        } else {
            MessageId::SessionPreparingChanged
        })
    }

    /// Reconcile only already-admitted logical tabs. No focus/Open call, selection
    /// mutation or receipt replay: publication replaces the exact resource in place.
    pub(in crate::nsh::window) fn reconcile_session_hosts(&self) {
        let model = self.model.get_untracked();
        let known = self.placements.with_untracked(|p| p.resources.clone());
        for (old, leaf) in known {
            let ResourceIdentity::Session { key, .. } = &old.identity else {
                continue;
            };
            let Some(row) = model.sessions.iter().find(|row| &row.key == key) else {
                continue;
            };
            if model.selected.as_ref() != Some(&key.workspace) || row.incarnation.is_none() {
                continue;
            }
            let resource = ResourcePlacementId {
                workspace: key.workspace.clone(),
                identity: ResourceIdentity::Session {
                    key: key.clone(),
                    authority_request: model.request,
                    service: model.service.clone(),
                    incarnation: row.incarnation,
                    generation: row.generation,
                    revision: row.revision,
                },
            };
            // Native host identity is key/incarnation, but close admission uses
            // the complete current observation, including revision/generation.
            if resource == old {
                continue;
            }
            // Use the complete logical replacement/capture set, in every close
            // phase, plus duplicate tab/selection reservations from admission.
            if !self.session_replacement_admitted(&resource, leaf) {
                continue;
            }
            let id = HostId {
                key: key.clone(),
                incarnation: row.incarnation,
            };
            // Capacity is a deferred transition, never an eviction or error toast.
            let available = self.hosts.with_untracked(|hosts| {
                hosts.iter().any(|h| h.id == id) || hosts.len() < HOST_LIMIT
            });
            if available && self.ensure_session_host(key) {
                self.placements.update(|p| p.place_resource(resource, leaf));
            }
        }
        self.collect_session_hosts();
    }

    fn session_replacement_admitted(&self, resource: &ResourcePlacementId, leaf: LeafId) -> bool {
        let ResourceIdentity::Session { key, .. } = &resource.identity else {
            return false;
        };
        let item = PaneItem::Session(key.clone());
        self.resource_admitted(resource, leaf)
            && !self.placements.with(|p| {
                p.destinations.iter().any(|((workspace, owner), tabs)| {
                    workspace == &key.workspace
                        && tabs.items.contains(&item)
                        && self.for_leaf(owner.0).leaf_close_locked()
                })
            })
            && !self.leaves.with(|leaves| {
                leaves.iter().enumerate().any(|(index, state)| {
                    state.selected.get().as_ref() == Some(key)
                        && self.for_leaf(index).leaf_close_locked()
                })
            })
    }

    pub(crate) fn composing(&self) -> Memo<bool> {
        let state = self.clone();
        computed(move || {
            state
                .selected_host()
                .is_some_and(|h| h.composer.composing().get())
        })
    }

    pub(crate) fn current(&self) -> Option<octarium_ui_sessions::row::SessionRow> {
        self.selected_host()?.composer.current().get()
    }

    pub(in crate::nsh::window) fn ensure_session_host(&self, key: &SessionKey) -> bool {
        let Some(incarnation) = self.model.with_untracked(|m| {
            m.sessions
                .iter()
                .find(|r| &r.key == key)
                .map(|r| r.incarnation)
        }) else {
            return false;
        };
        let id = HostId {
            key: key.clone(),
            incarnation,
        };
        if let Some(admitted) = self.hosts.with_untracked(|hosts| {
            hosts
                .iter()
                .find(|h| h.id == id)
                .map(|h| !h.retired.get_untracked())
        }) {
            return admitted;
        }
        self.collect_session_hosts();
        if self.hosts.with_untracked(Vec::len) >= HOST_LIMIT {
            self.model.update(|m| {
                m.error = Some(
                    "Retained session limit reached; close settled sessions before opening more"
                        .into(),
                )
            });
            return false;
        }
        let state = self.clone();
        let host = self.leaf_owner.run(|| {
            let alive = Rc::new(Cell::new(true));
            let end_alive = alive.clone();
            let end_id = id.clone();
            let (owner, (model, composer, retired)) = create_root(|| {
                let mut initial = self.model.get_untracked();
                initial.sessions.retain(|row| {
                    row.key == id.key
                        && row.incarnation == id.incarnation
                        && initial.selected.as_ref() == Some(&id.key.workspace)
                });
                let model = signal(initial);
                let retired = signal(false);
                let selected = signal(Some(id.key.clone())); // Immutable for this host.
                let published = self.model;
                let filter_id = id.clone();
                effect(move || {
                    let mut next = published.get();
                    next.sessions.retain(|r| {
                        !retired.get()
                            && r.key == filter_id.key
                            && r.incarnation == filter_id.incarnation
                            && next.selected.as_ref() == Some(&filter_id.key.workspace)
                    });
                    model.set(next);
                });
                let error_model = self.model;
                effect(move || {
                    if let Some(error) = model.with(|m| m.error.clone())
                        && error_model.with_untracked(|m| m.error.as_ref() != Some(&error))
                    {
                        error_model.update(|m| m.error = Some(error));
                    }
                });
                let render = self.render_reading_text();
                let mut composer = Composer::with_sequencer(
                    model,
                    selected,
                    self.file_composing,
                    self.port.clone(),
                    Rc::new(move || {
                        if end_alive.get() {
                            state.host_composition_end(&end_id);
                        }
                    }),
                    self.sequencer.clone(),
                );
                if let Some(render) = render {
                    composer = composer.with_render(render);
                }
                composer.start();
                (model, composer, retired)
            });
            SessionHost {
                id,
                composer,
                model,
                owner,
                alive,
                mounted: Rc::new(Cell::new(false)),
                retired,
            }
        });
        self.host_custody.borrow_mut().push(host.clone());
        self.hosts.update(|hosts| hosts.push(host));
        true
    }

    pub(crate) fn host_leaf(&self, id: &HostId) -> Option<LeafId> {
        // Authoritative replacement withdraws command authority immediately,
        // but an existing marked native transaction must remain on screen
        // until its real end callback releases the pin.
        if !self.hosts.with(|hs| {
            hs.iter().any(|h| {
                &h.id == id
                    && h.live()
                    && ((!h.retired.get() && self.published_host(id))
                        || h.composer.composing().get())
            })
        }) {
            return None;
        }
        self.placed_host_leaf(id)
    }

    fn published_host(&self, id: &HostId) -> bool {
        self.model.with(|model| {
            model.selected.as_ref() == Some(&id.key.workspace)
                && model
                    .sessions
                    .iter()
                    .any(|row| row.key == id.key && row.incarnation == id.incarnation)
        })
    }

    fn placed_host_leaf(&self, id: &HostId) -> Option<LeafId> {
        self.placements.with(|p| p.resources.iter().find_map(|(r, leaf)| {
            matches!(&r.identity, ResourceIdentity::Session { key, incarnation, .. } if key == &id.key && *incarnation == id.incarnation)
                .then_some(*leaf).filter(|leaf| self.topology.with(|t| t.contains(*leaf)))
        }))
    }

    pub(crate) fn can_focus_host(&self, host: &SessionHost) -> bool {
        host.live()
            && !host.retired.get()
            && self.published_host(&host.id)
            && self.host_leaf(&host.id).is_some()
    }

    pub(crate) fn focus_host(&self, host: &SessionHost) {
        if !self.can_focus_host(host) {
            return;
        }
        if let Some(leaf) = self.host_leaf(&host.id) {
            let state = self.for_leaf(leaf.0);
            if state.selected_host().is_some_and(|h| h.id == host.id) {
                state.activate();
            }
        }
    }

    fn host_composition_end(&self, id: &HostId) {
        let Some(leaf) = self.placed_host_leaf(id) else {
            return;
        };
        let state = self.for_leaf(leaf.0);
        self.model
            .with(|model| reconcile_selection(model, state.selected, state.selection_revision));
    }

    pub(crate) fn host_agent_actions(&self, host: &SessionHost) -> AgentActions {
        let gate = self.clone();
        let create = self.clone();
        let gate_host = host.clone();
        let create_host = host.clone();
        AgentActions {
            disabled: Rc::new(move |choice| {
                !gate_host.live()
                    || gate.host_leaf(&gate_host.id).is_none_or(|leaf| {
                        let state = gate.for_leaf(leaf.0);
                        state.selected_host().is_none_or(|h| h.id != gate_host.id)
                            || state.agent_disabled(choice)
                    })
            }),
            create: Rc::new(move |choice| {
                if create_host.live()
                    && let Some(leaf) = create.host_leaf(&create_host.id)
                {
                    let state = create.for_leaf(leaf.0);
                    if state
                        .selected_host()
                        .is_some_and(|h| h.id == create_host.id)
                    {
                        state.new_agent_session(choice);
                    }
                }
            }),
        }
    }

    /// An old close can settle without removing a replacement placement. Native
    /// identity is key/incarnation, so a new authority sharing that body must not
    /// be retired by the old successful operation.
    pub(in crate::nsh::window) fn settle_session_host(&self, closed: &ResourcePlacementId) {
        let ResourceIdentity::Session {
            key, incarnation, ..
        } = &closed.identity
        else {
            return;
        };
        let replacement = self.placements.with_untracked(|placements| {
            placements.resources.keys().any(|known| {
                known.workspace == closed.workspace
                    && matches!(&known.identity,
                        ResourceIdentity::Session { key: current, incarnation: current_incarnation, .. }
                            if current == key && current_incarnation == incarnation)
                    && !known.same_close_owner(closed)
            })
        });
        if !replacement {
            self.close_session_host(key, *incarnation);
        }
    }

    pub(in crate::nsh::window) fn close_session_host(
        &self,
        key: &SessionKey,
        incarnation: Option<u64>,
    ) {
        for host in self.hosts.get_untracked() {
            if &host.id.key == key && host.id.incarnation == incarnation {
                host.retired.set(true);
            }
        }
    }

    fn collect_session_hosts(&self) {
        let model = self.model.get_untracked();
        for host in self.hosts.get_untracked() {
            if model.sessions.iter().any(|row| {
                row.key == host.id.key
                    && row.incarnation.is_some()
                    && row.incarnation != host.id.incarnation
            }) {
                host.retired.set(true);
            }
        }
        let mut removed = Vec::new();
        let retained = self
            .hosts
            .get_untracked()
            .into_iter()
            .filter(|h| {
                // Filtering/sync effects can still be queued inside the frame's
                // batch. Never treat that interval as proof of native revocation.
                let remove = h.retired.get_untracked()
                    && !model
                        .sessions
                        .iter()
                        .any(|row| row.key == h.id.key && row.incarnation == h.id.incarnation)
                    && h.model.with_untracked(|m| m.sessions.is_empty())
                    && !h.composer.editor_request().editable
                    && !h.composer.retention_pending();
                if remove {
                    removed.push(h.clone());
                }
                !remove
            })
            .collect();
        self.hosts.set(retained);
        // Mounted rows dispose custody through their keyed cleanup instead.
        self.host_custody
            .borrow_mut()
            .retain(|host| !removed.iter().any(|old| old.id == host.id));
        for host in removed {
            if !host.mounted.get() {
                host.dispose();
            }
        }
    }

    pub(in crate::nsh::window) fn submit_session_hosts(&self) {
        for host in self.hosts.get_untracked() {
            host.composer.submit_pending();
        }
    }

    pub(in crate::nsh::window) fn observe_session_hosts(&self, watermarks: Watermarks) {
        for host in self.hosts.get_untracked() {
            host.composer.observe_watermarks(watermarks);
        }
    }

    pub(in crate::nsh::window) fn drain_session_acknowledgements(&self) {
        let acks = self
            .port
            .as_ref()
            .map_or_else(Vec::new, |port| port.take_applied_edits());
        self.acknowledge_session_hosts(acks);
    }

    pub(in crate::nsh::window) fn acknowledge_session_hosts(
        &self,
        acks: Vec<octarium_ui_sessions::composer::edits::EditAck>,
    ) {
        for host in self.hosts.get_untracked() {
            host.composer.retire_applied_edits(acks.clone());
        }
        self.collect_session_hosts();
    }

    pub(in crate::nsh::window) fn cleanup_session_hosts(&self) {
        for host in self.host_custody.borrow_mut().drain(..) {
            // Invalidate callbacks before any keyed row or owner is disposed.
            if host.mounted.get() {
                host.alive.set(false);
            } else {
                host.dispose();
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
