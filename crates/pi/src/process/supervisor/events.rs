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
        self.poll_with_budget(None).0
    }

    /// Examine at most `max_events` queued records and return at most that many
    /// events. Stale or otherwise rejected records consume the examined budget
    /// even though they are not returned. Completion delivery waits for an
    /// actual empty receive so a bounded poll cannot retire a finished live
    /// runtime while later records for it remain queued. A budget exhausted
    /// exactly at the queue end is not treated as proof of exhaustion.
    pub fn poll_bounded(&mut self, max_events: usize) -> Vec<RuntimeEvent> {
        self.poll_bounded_with_status(max_events).0
    }

    /// Bounded drain returning the conservative exhaustion observation as well
    /// as its events. The zero quota is a strict no-op before any reaping.
    pub(crate) fn poll_bounded_with_status(
        &mut self,
        max_events: usize,
    ) -> (Vec<RuntimeEvent>, bool) {
        if max_events == 0 {
            return (Vec::new(), false);
        }
        self.poll_with_budget(Some(max_events))
    }

    fn poll_with_budget(&mut self, max_events: Option<usize>) -> (Vec<RuntimeEvent>, bool) {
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
        let mut remaining = max_events;
        let mut receive_exhausted = false;
        loop {
            if remaining == Some(0) {
                break;
            }
            // A budget check guards every deferred pop and nonblocking receive.
            // There is no extra receive to peek past the caller's limit.
            let event = self
                .deferred_events
                .pop_front()
                .or_else(|| self.event_rx.try_recv().ok());
            let Some(event) = event else {
                receive_exhausted = true;
                break;
            };
            if let Some(remaining) = &mut remaining {
                *remaining -= 1;
            }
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

        // Retiring a finished live generation before later queued records are
        // examined would make those records stale. Completion delivery and the
        // custody drain proof therefore wait for an actual empty receive.
        if receive_exhausted {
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
            if let Some(remaining) = remaining.as_mut() {
                events.extend(self.take_completion_prefix(remaining));
            } else {
                events.extend(self.completions.drain().flat_map(|(_, events)| events));
            }
            // The receive loop above is the barrier. Generations joined by the
            // following reap must wait for a later poll; their last buffered record
            // may have been enqueued after the receive loop ended. A partial
            // completion drain leaves the proof unavailable to a later call.
            if self.completions.is_empty() {
                for key in joined_before_drain {
                    if let Some(drained) = self.queue_response_custody.get_mut(&key) {
                        *drained = true;
                    }
                }
            }
        }

        let stopping_before_final_reap = self.stopping.len();
        self.reap_stopping();
        if receive_exhausted {
            if let Some(remaining) = remaining.as_mut() {
                events.extend(self.take_completion_prefix(remaining));
            } else {
                events.extend(self.completions.drain().flat_map(|(_, events)| events));
            }
        }
        // A stopping generation removed by this final reap may have queued its
        // last protected record after the receive loop observed empty. Its
        // completion can be drained above without making this call an
        // exhaustion observation.
        let drained = receive_exhausted
            && self.completions.is_empty()
            && stopping_before_final_reap == self.stopping.len();
        (events, drained)
    }

    /// Remove a bounded prefix from each session's completion vector in
    /// existing per-session order. Untouched suffixes stay owned in place, and
    /// an entry is removed only once its vector is empty. Cross-session order is
    /// the existing unspecified HashMap order.
    fn take_completion_prefix(&mut self, remaining: &mut usize) -> Vec<RuntimeEvent> {
        let mut drained = Vec::new();
        let keys: Vec<_> = self.completions.keys().cloned().collect();
        for key in keys {
            if *remaining == 0 {
                break;
            }
            let Some(completions) = self.completions.get_mut(&key) else {
                continue;
            };
            let take = (*remaining).min(completions.len());
            drained.extend(completions.drain(..take));
            *remaining -= take;
            let empty = completions.is_empty();
            if empty {
                self.completions.remove(&key);
            }
        }
        drained
    }

    pub fn pending_command(&self, session_id: &SessionId, id: &str) -> Option<&str> {
        self.pending
            .get(&(session_id.clone(), id.to_owned()))
            .map(String::as_str)
    }
}
