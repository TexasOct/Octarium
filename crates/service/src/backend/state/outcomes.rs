use super::*;

/// Bounded retained request outcomes. Eviction replaces the evicted outcome
/// with `Expired`; the order deque is the eviction ledger.
pub(in crate::backend) struct OutcomesState {
    pub(in crate::backend) outcomes: HashMap<RequestId, RetainedOutcome>,
    pub(in crate::backend) order: VecDeque<RequestId>,
}

impl OutcomesState {
    pub(in crate::backend) fn retain(&mut self, id: RequestId, outcome: RetainedOutcome) {
        if self.outcomes.insert(id.clone(), outcome).is_none() {
            self.order.push_back(id);
        }
        while self.order.len() > OUTCOME_CAPACITY {
            if let Some(evicted) = self.order.pop_front() {
                self.outcomes.insert(evicted, RetainedOutcome::Expired);
            }
        }
    }

    pub(in crate::backend) fn get(&self, id: &RequestId) -> Option<&RetainedOutcome> {
        self.outcomes.get(id)
    }
}
