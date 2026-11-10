//! Consuming transfer keeps the original writer and absolute deadline.
use std::time::Instant;

use octarium_store::persistence::{
    PersistenceCoordinator, PersistenceEvent, PersistenceFinalization, UiStateV3,
};
use octarium_ui_app::ports::ClientWriterPort;
pub struct LocalClientWriter(pub PersistenceCoordinator);
pub struct LocalPreferenceWriter(pub octarium_store::persistence::ClientPreferenceCoordinator);
pub struct LocalMetadataFinalization(PersistenceFinalization);
/// The remote client has no legacy backend metadata worker to retire.
pub struct OptionalMetadataWriter(pub Option<LocalClientWriter>);
pub struct OptionalMetadataFinalization(Option<LocalMetadataFinalization>);
impl octarium_ui_app::persistence::CloseWriter for OptionalMetadataWriter {
    type Finalization = OptionalMetadataFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        use octarium_ui_app::persistence::CloseWriter;
        OptionalMetadataFinalization(
            self.0
                .map(|writer| CloseWriter::begin_finalization(writer, deadline)),
        )
    }
}
impl octarium_ui_app::persistence::WriterFinalization for OptionalMetadataFinalization {
    fn poll(&mut self) -> Option<octarium_ui_app::persistence::WriterOutcome> {
        match &mut self.0 {
            Some(writer) => writer.poll(),
            None => Some(octarium_ui_app::persistence::WriterOutcome::Persisted { revision: 0 }),
        }
    }
    fn retirement_complete(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|writer| writer.retirement_complete())
    }
}
pub struct LocalPreferenceFinalization(octarium_store::persistence::ClientPreferenceFinalization);

impl octarium_ui_app::persistence::CloseWriter for LocalClientWriter {
    type Finalization = LocalMetadataFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        LocalMetadataFinalization(self.0.begin_finalization(deadline))
    }
}
impl octarium_ui_app::persistence::CloseWriter for LocalPreferenceWriter {
    type Finalization = LocalPreferenceFinalization;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        LocalPreferenceFinalization(self.0.begin_finalization(deadline))
    }
}
impl octarium_ui_app::persistence::WriterFinalization for LocalMetadataFinalization {
    fn poll(&mut self) -> Option<octarium_ui_app::persistence::WriterOutcome> {
        use octarium_store::persistence::PersistenceFinalizeOutcome as Native;
        use octarium_ui_app::persistence::WriterOutcome;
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
impl octarium_ui_app::persistence::WriterFinalization for LocalPreferenceFinalization {
    fn poll(&mut self) -> Option<octarium_ui_app::persistence::WriterOutcome> {
        use octarium_store::persistence::ClientPreferenceFinalizeOutcome as Native;
        use octarium_ui_app::persistence::WriterOutcome;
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
