//! Logical session status from the authenticated member feed. The sidebar must
//! not acquire a workspace, attach a detail driver or read a transcript.
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroUsize,
};

use octarium_api::{
    SessionKey, WorkspaceKey,
    observe::summary::{Coverage, Inventory, Work, WorkspaceActivity, reduce_member_facts},
};
use octarium_sync::PoisonExt;

use super::SessionDirectory;

// This adapter has no detail or command payload. Those endpoint lifetimes are
// independent of a member publication and of membership withdrawal.
#[derive(Default)]
pub(crate) struct ActivityLanes {
    directory: SessionDirectory<(), (), (), ()>,
    observed: HashSet<SessionKey>,
}

impl Default for SessionDirectory<(), (), (), ()> {
    fn default() -> Self {
        Self::new(NonZeroUsize::MIN, NonZeroUsize::MIN)
    }
}

impl ActivityLanes {
    pub(crate) fn replace(
        &mut self,
        inventory: &Inventory,
    ) -> HashMap<WorkspaceKey, WorkspaceActivity> {
        let mut next = HashSet::new();
        let activity = inventory
            .workspaces
            .iter()
            .map(|ws| {
                let facts = ws.members.iter().map(|m| {
                    // Unknown, dormant catalog entries need no lane or background task.
                    if m.work == Work::Unknown && !m.attention.permission && !m.attention.input {
                        return (m.work, m.attention);
                    }
                    next.insert(m.session.clone());
                    let lane = self.directory.lane(m.session.clone());
                    let mut status = lane.member.lock_or_recover();
                    let member = status.get_or_insert_with(|| m.clone());
                    if member != m {
                        member.clone_from(m);
                    }
                    (member.work, member.attention)
                });
                (
                    ws.workspace.clone(),
                    reduce_member_facts(ws.coverage == Coverage::Complete, facts),
                )
            })
            .collect();
        for key in self.observed.difference(&next) {
            if let Some(lane) = self.directory.get(key) {
                *lane.member.lock_or_recover() = None;
            }
            self.directory.evict_idle(key);
        }
        self.observed = next;
        activity
    }
}
