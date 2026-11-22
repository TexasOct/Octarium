//! A logical tab can outlive every native composer attached to it. Layout owns
//! placement; the instance owns the identity of the retained reading subtree.
use nsh_core::prelude::*;
use octarium_api::SessionKey;

use super::{ViewState, hosts::SessionHost};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SessionInstance {
    pub(crate) key: SessionKey,
}

impl SessionInstance {
    pub(crate) fn hosts(&self, state: &ViewState) -> Memo<Vec<SessionHost>> {
        let hosts = state.hosts;
        let key = self.key.clone();
        computed(move || {
            hosts.with(|all| {
                all.iter()
                    .filter(|host| host.id.key == key)
                    .cloned()
                    .collect()
            })
        })
    }
}

impl ViewState {
    pub(crate) fn session_instances(&self) -> Vec<SessionInstance> {
        self.instances.get()
    }

    pub(super) fn ensure_instance(&self, key: &SessionKey) {
        if !self
            .instances
            .with_untracked(|all| all.iter().any(|instance| instance.key == *key))
        {
            self.instances
                .update(|all| all.push(SessionInstance { key: key.clone() }));
        }
    }

    // Confirmed close removes the logical reader. A draining native host still
    // requires its mount for IME/ack custody, and a same-key replacement wins.
    pub(super) fn collect_instances(&self) {
        use crate::nsh::window::pane::item::PaneItem;
        let keep = |instance: &SessionInstance| {
            self.hosts
                .with_untracked(|all| all.iter().any(|h| h.id.key == instance.key))
                || self.placements.with_untracked(|p| {
                    p.destinations.iter().any(|((w, _), tabs)| {
                        w == &instance.key.workspace
                            && tabs
                                .items
                                .contains(&PaneItem::Session(instance.key.clone()))
                    })
                })
        };
        if self
            .instances
            .with_untracked(|all| all.iter().any(|i| !keep(i)))
        {
            self.instances.update(|all| all.retain(keep));
        }
    }
}
