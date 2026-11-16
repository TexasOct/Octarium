use super::{RuntimeEvent, RuntimeEventKind, RuntimeSupervisor};
use crate::{domain::SessionId, pi::protocol::DecodedRecord};

impl RuntimeSupervisor {
    /// Drain queued runtime events, keeping live events and eligible natural exits.
    /// A full queue may keep a reaped generation reserved until its reader
    /// delivers already-read records. Polling makes space; records are not
    /// discarded just to allow a restart. With no poll, start returns Stopping
    /// without blocking or spawning another generation. The supervisor's
    /// MAX_RUNTIME_SLOTS limit caps such reservations across sessions.
    pub fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.reap_stopping();
        let joined_before_drain: Vec<_> = self
            .queue_response_custody
            .keys()
            .filter(|(id, generation)| {
                self.runtimes
                    .get(id)
                    .is_none_or(|h| h.generation != *generation)
                    && self
                        .stopping
                        .get(id)
                        .is_none_or(|h| h.generation != *generation)
            })
            .cloned()
            .collect();
        let mut events = Vec::new();
        while let Some(event) = self
            .deferred_events
            .pop_front()
            .or_else(|| self.event_rx.try_recv().ok())
        {
            let current_generation = self
                .runtimes
                .get(&event.session_id)
                .map(|runtime| runtime.generation);
            let is_exit = matches!(event.kind, RuntimeEventKind::Exited { .. });
            let protected_response = self
                .queue_response_custody
                .contains_key(&(event.session_id.clone(), event.generation))
                && matches!(
                    &event.kind,
                    RuntimeEventKind::Record(DecodedRecord::Response(_))
                );
            if current_generation != Some(event.generation) && !protected_response {
                event.observation.trace(
                    self.event_tx.logger.as_ref(),
                    &event.session_id.0,
                    event.generation,
                    "supervisor",
                    "rejected",
                    ("unknown", "unknown"),
                );
                continue;
            }

            if let RuntimeEventKind::Record(DecodedRecord::Response(response)) = &event.kind
                && let Some(id) = &response.id
            {
                self.pending.remove(&(event.session_id.clone(), id.clone()));
            }
            if is_exit {
                self.pending.retain(|(id, _), _| id != &event.session_id);
            }
            events.push(event);
        }
        let exited: Vec<_> = self
            .runtimes
            .iter()
            .filter(|(_, handle)| {
                handle.worker.finished_without_consuming() && handle.worker.io_finished()
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in exited {
            self.retire_exited(&id);
        }
        events.extend(self.completions.drain().flat_map(|(_, events)| events));
        // The receive loop above is the barrier. Generations joined by the
        // following reap must wait for a later poll; their last buffered record
        // may have been enqueued after the receive loop ended.
        for key in joined_before_drain {
            if let Some(drained) = self.queue_response_custody.get_mut(&key) {
                *drained = true;
            }
        }
        self.reap_stopping();
        events.extend(self.completions.drain().flat_map(|(_, events)| events));
        events
    }

    pub fn pending_command(&self, session_id: &SessionId, id: &str) -> Option<&str> {
        self.pending
            .get(&(session_id.clone(), id.to_owned()))
            .map(String::as_str)
    }
}
