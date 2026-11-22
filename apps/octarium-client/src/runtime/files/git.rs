//! Coalesced, visibility-scoped demand for the Git overview replica.
use octarium_sync::PoisonExt;

use super::*;
use crate::ipc::remote::git_overview::Overview;

#[derive(Clone, Default)]
pub(in crate::runtime) struct DemandSlot(Arc<Mutex<Demand>>);

#[derive(Default)]
struct Demand {
    wanted: Option<(u64, ServiceId)>,
    generation: u64,
}

#[derive(Default)]
pub(in crate::runtime) struct Observation {
    generation: Option<u64>,
    stream: Option<Overview>,
}

impl Connection {
    pub(crate) fn set_git_demand(&self, request: u64, service: Option<ServiceId>) {
        if self.stop.load(Ordering::Acquire) || self.request.load(Ordering::Acquire) != request {
            return;
        }
        let next = service.map(|service| (request, service));
        let mut slot = self.git_demand.0.lock_or_recover();
        if slot.wanted == next {
            return;
        }
        slot.wanted = next;
        slot.generation = slot.generation.wrapping_add(1);
        drop(slot);
        if let Some(worker) = &self.worker_thread {
            worker.unpark();
        }
    }
}

impl Worker {
    pub(super) fn git_is_wanted(&self, request: u64) -> bool {
        let slot = self.git_demand.0.lock_or_recover();
        self.observation.as_ref().is_some_and(|observation| {
            observation.git_overview.generation == Some(slot.generation)
                && slot.wanted.as_ref().is_some_and(|(wanted, service)| {
                    *wanted == request && *service == observation.service
                })
        })
    }

    pub(in crate::runtime) fn poll_git_overview(&mut self) {
        let Some(observation) = &mut self.observation else {
            return;
        };
        let wanted = {
            let slot = self.git_demand.0.lock_or_recover();
            slot.wanted.as_ref().and_then(|(request, service)| {
                (*request == self.model.request
                    && *request == self.request.load(Ordering::Acquire)
                    && *service == observation.service)
                    .then_some(slot.generation)
            })
        };
        let tracked = &mut observation.git_overview;
        if tracked.generation != wanted {
            tracked.stream = None;
            tracked.generation = wanted;
            self.git.hide();
            if wanted.is_some() {
                match observation.workspace.observe_git_overview() {
                    Ok(stream) => {
                        tracked.stream = Some(stream);
                        self.git.view.overview_pending = true;
                    }
                    Err(error) => self.git.view.overview_error = Some(error.to_string()),
                }
            }
        }
        let Some(stream) = &mut tracked.stream else {
            return;
        };
        let next = stream.poll().map(|next| next.cloned());
        // A result polled while the user switched, hid, or reopened the pane
        // belongs to the old demand, even if the service and request match.
        let slot = self.git_demand.0.lock_or_recover();
        if wanted != Some(slot.generation)
            || self.request.load(Ordering::Acquire) != self.model.request
        {
            return;
        }
        match next {
            Ok(Some(overview))
                if overview.repository.workspace_root == observation.workspace.workspace_root() =>
            {
                self.git.view.overview = Some(Arc::new(overview));
                self.git.view.overview_pending = false;
            }
            Ok(None) => {}
            result => {
                let reason = result.err().map_or_else(
                    || "Foreign Git workspace authority refused".into(),
                    |e| e.to_string(),
                );
                tracked.stream = None;
                self.git.view.overview = None;
                self.git.view.overview_pending = false;
                self.git.view.overview_error = Some(reason);
            }
        }
    }
}
