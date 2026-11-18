//! Conservative default evidence for the optional bounded port.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use octarium_domain::SessionId;

use crate::{AgentEnvelope, AgentEvent, AgentObservation, BoundedPoll};

struct LegacyPoll {
    calls: Arc<AtomicUsize>,
    output: Vec<AgentEnvelope>,
}

impl BoundedPoll for LegacyPoll {
    fn max_envelopes_per_record(&self) -> usize {
        1
    }

    fn poll(&mut self, max_records: usize) -> Vec<AgentEnvelope> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.output.iter().take(max_records).cloned().collect()
    }
}

fn assert_legacy_default(output: Vec<AgentEnvelope>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = LegacyPoll {
        calls: Arc::clone(&calls),
        output,
    };

    let zero = port.poll_with_status(0);
    assert!(zero.envelopes.is_empty());
    assert!(!zero.drained);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "zero is a strict no-op");

    let batch = port.poll_with_status(4);
    assert_eq!(batch.envelopes, port.output);
    assert!(
        !batch.drained,
        "the old-only implementation cannot supply exhaustion evidence"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn default_status_never_infers_drain_proof_from_output() {
    assert_legacy_default(Vec::new());
    let session = SessionId::new("legacy");
    assert_legacy_default(vec![AgentEnvelope {
        session_id: session,
        generation: 1,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::Stderr("legacy".into()),
    }]);
}
