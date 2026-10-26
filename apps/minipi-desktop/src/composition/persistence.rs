//! Consuming transfer keeps the original writer and absolute deadline.
use std::time::Instant;

use minipi_backend::persistence::{
    PersistenceCoordinator, PersistenceEvent, PersistenceFinalization, UiStateV3,
};
use minipi_ui_app::ports::ClientWriterPort;
pub struct LocalClientWriter(pub PersistenceCoordinator);
pub struct LocalPreferenceWriter(pub minipi_backend::persistence::ClientPreferenceCoordinator);
pub struct LocalMetadataFinalization(PersistenceFinalization);
pub struct LocalPreferenceFinalization(minipi_backend::persistence::ClientPreferenceFinalization);

impl minipi_ui_app::persistence::CloseWriter for LocalClientWriter {
    type Finalization = LocalMetadataFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        LocalMetadataFinalization(self.0.begin_finalization(deadline))
    }
}
impl minipi_ui_app::persistence::CloseWriter for LocalPreferenceWriter {
    type Finalization = LocalPreferenceFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        LocalPreferenceFinalization(self.0.begin_finalization(deadline))
    }
}
impl minipi_ui_app::persistence::WriterFinalization for LocalMetadataFinalization {
    fn poll(&mut self) -> Option<minipi_ui_app::persistence::WriterOutcome> {
        use minipi_backend::persistence::PersistenceFinalizeOutcome as Native;
        use minipi_ui_app::persistence::WriterOutcome;
        self.0.poll().map(|outcome| match outcome {
            Native::Persisted { revision } => WriterOutcome::Persisted { revision },
            Native::Failed { error } => WriterOutcome::Failed { error },
            Native::TimedOut => WriterOutcome::TimedOut,
        })
    }
    fn retirement_complete(&self) -> bool {
        self.0.retirement_complete()
    }
}
impl minipi_ui_app::persistence::WriterFinalization for LocalPreferenceFinalization {
    fn poll(&mut self) -> Option<minipi_ui_app::persistence::WriterOutcome> {
        use minipi_backend::persistence::ClientPreferenceFinalizeOutcome as Native;
        use minipi_ui_app::persistence::WriterOutcome;
        self.0.poll().map(|outcome| match outcome {
            Native::Persisted { revision } => WriterOutcome::Persisted { revision },
            Native::Failed { error } => WriterOutcome::Failed { error },
            Native::TimedOut => WriterOutcome::TimedOut,
        })
    }
    fn retirement_complete(&self) -> bool {
        self.0.retirement_complete()
    }
}
impl ClientWriterPort for LocalClientWriter {
    type Snapshot = UiStateV3;
    type Event = PersistenceEvent;
    type Finalization = PersistenceFinalization;
    fn schedule(&mut self, state: Self::Snapshot) -> Result<u64, String> {
        self.0.schedule(state)
    }
    fn drain_events(&mut self) -> Vec<Self::Event> {
        let mut events = Vec::new();
        while let Some(event) = self.0.try_recv() {
            events.push(event);
        }
        events
    }
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        self.0.begin_finalization(deadline)
    }
}
