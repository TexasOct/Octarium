//! Client-neutral demand lifetime. Construct a manager per authorization and
//! connection scope; equal interests share only within that manager. No IO is
//! done under the lock, and a released handle never cancels application work.
use std::{
    collections::HashMap,
    num::NonZeroU64,
    sync::{Arc, Mutex},
};

use super::{Interest, InterestGeneration, ObservationError};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Demand {
    pub interest: Interest,
    pub generation: InterestGeneration,
}

#[derive(Default)]
struct State {
    sequence: u64,
    entries: HashMap<Interest, Entry>,
}

struct Entry {
    generation: InterestGeneration,
    consumers: usize,
}

#[derive(Default)]
pub struct DemandManager {
    state: Arc<Mutex<State>>,
}

impl DemandManager {
    /// Register before scheduling Open. The generation changes when the last
    /// consumer drops and the same interest is later requested again.
    pub fn observe(&self, interest: Interest) -> Result<ConsumerHandle, ObservationError> {
        interest.validate()?;
        let mut state = self.state.lock().expect("demand lock poisoned");
        let generation = if let Some(entry) = state.entries.get_mut(&interest) {
            entry.consumers = entry
                .consumers
                .checked_add(1)
                .ok_or(ObservationError::InvalidTransition)?;
            entry.generation
        } else {
            let next = state
                .sequence
                .checked_add(1)
                .and_then(NonZeroU64::new)
                .ok_or(ObservationError::InvalidTransition)?;
            state.sequence = next.get();
            let generation = InterestGeneration(next);
            state.entries.insert(
                interest.clone(),
                Entry {
                    generation,
                    consumers: 1,
                },
            );
            generation
        };
        Ok(ConsumerHandle {
            state: self.state.clone(),
            demand: Demand {
                interest,
                generation,
            },
        })
    }

    /// A driver reconciles its open streams with this snapshot: register a
    /// receive slot before opening new demands, invalidate before closing old
    /// demands, and check `is_current` at delivery. No unbounded event queue.
    pub fn current(&self) -> Vec<Demand> {
        self.state
            .lock()
            .expect("demand lock poisoned")
            .entries
            .iter()
            .map(|(interest, entry)| Demand {
                interest: interest.clone(),
                generation: entry.generation,
            })
            .collect()
    }

    pub fn is_current(&self, demand: &Demand) -> bool {
        self.state
            .lock()
            .expect("demand lock poisoned")
            .entries
            .get(&demand.interest)
            .is_some_and(|entry| entry.generation == demand.generation)
    }
}

/// Owns exactly one consumer reference. Call `observe` for each pane; dropping
/// one handle never closes the stream while another consumer remains.
#[must_use = "dropping the handle withdraws this consumer's interest"]
pub struct ConsumerHandle {
    state: Arc<Mutex<State>>,
    demand: Demand,
}

impl ConsumerHandle {
    pub fn demand(&self) -> &Demand {
        &self.demand
    }
}

impl Drop for ConsumerHandle {
    fn drop(&mut self) {
        let mut state = self.state.lock().expect("demand lock poisoned");
        if let std::collections::hash_map::Entry::Occupied(mut entry) =
            state.entries.entry(self.demand.interest.clone())
        {
            let value = entry.get_mut();
            if value.generation == self.demand.generation {
                value.consumers -= 1;
                if value.consumers == 0 {
                    entry.remove();
                }
            }
        }
    }
}
