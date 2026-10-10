//! Scoped observation and one original catalog request. No session authority.
use minipi_api::{
    BackendError, BackendHandle, BackendSnapshot, ErrorCode, Query, QueryResult, RequestHandle,
    RequestId, RequestPoll, ServiceId, Subscription, SubscriptionPoll, Wake, WorkspaceKey,
    events::{BackendEvent, Event},
    identity::{EventCursor, ResourceKey},
    snapshots::SessionRecord,
};
use std::sync::Arc;

pub(super) enum ClientObservation {
    Empty,
    Ignored,
    Snapshot(BackendSnapshot),
    Event(Event<BackendEvent>),
    Closed,
}

pub(in crate::ui) struct TypedCatalogOutcome {
    pub workspace: WorkspaceKey,
    pub service: ServiceId,
    pub generation: u64,
    pub request: RequestId,
    pub result: Result<Vec<SessionRecord>, BackendError>,
}

struct Discovery {
    generation: u64,
    handle: RequestHandle<QueryResult>,
}

pub(super) struct TypedSessionClient {
    backend: BackendHandle,
    workspace: WorkspaceKey,
    service: ServiceId,
    cursor: Option<EventCursor>,
    subscription: Option<Subscription<BackendEvent>>,
    resync: bool,
    closed: bool,
    wake: Option<Wake>,
    // Stored callbacks retain only a weak interest, even after subscription drop.
    _interest: Arc<()>,
    discovery: Option<Discovery>,
    outcome: Option<TypedCatalogOutcome>,
    buffered: Option<ClientObservation>,
}

impl TypedSessionClient {
    pub(super) fn new(
        backend: BackendHandle,
        workspace: WorkspaceKey,
        wake: Option<Wake>,
    ) -> Result<Self, BackendError> {
        let service = backend.identity();
        service.validate_workspace(&workspace)?;
        if service.epoch == 0 {
            return Err(BackendError::new(
                ErrorCode::StaleService,
                "zero service epoch",
            ));
        }
        let interest = Arc::new(());
        let weak = Arc::downgrade(&interest);
        let wake = wake.map(|wake| {
            Arc::new(move || {
                if let Some(_interest) = weak.upgrade() {
                    wake();
                }
            }) as Wake
        });
        Ok(Self {
            backend,
            workspace,
            service,
            cursor: None,
            subscription: None,
            resync: true,
            closed: false,
            wake,
            _interest: interest,
            discovery: None,
            outcome: None,
            buffered: None,
        })
    }

    pub(super) fn service(&self) -> &ServiceId {
        &self.service
    }

    pub(super) fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }

    pub(super) fn bootstrap(&mut self) -> Result<BackendSnapshot, BackendError> {
        self.service.validate_service(&self.backend.identity())?;
        let bootstrap = self.backend.snapshot_subscribe(
            vec![ResourceKey::Workspace(self.workspace.clone())],
            self.wake.clone(),
        )?;
        let mut snapshot = bootstrap.snapshot;
        self.service.validate_service(&snapshot.cursor.service)?;
        if self
            .cursor
            .as_ref()
            .is_some_and(|cursor| snapshot.cursor.revision < cursor.revision)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "bootstrap cursor regressed",
            ));
        }
        if !snapshot
            .registry
            .workspaces
            .iter()
            .any(|entry| entry.id == self.workspace.workspace)
        {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "bound workspace is absent from registry",
            ));
        }
        snapshot
            .sessions
            .retain(|session| session.key.workspace == self.workspace);
        for session in &snapshot.sessions {
            if session.key.session != session.summary.id {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "snapshot session identity disagrees",
                ));
            }
        }
        // Adopt the atomic pair only after validation; original requests survive.
        self.cursor = Some(snapshot.cursor.clone());
        self.subscription = Some(bootstrap.subscription);
        self.resync = false;
        self.closed = false;
        Ok(snapshot)
    }

    pub(super) fn discover(&mut self) -> Result<RequestHandle<QueryResult>, BackendError> {
        self.service.validate_service(&self.backend.identity())?;
        self.backend.query(Query::DiscoverSessions {
            workspace: self.workspace.clone(),
        })
    }

    pub(super) fn start_catalog(&mut self, generation: u64) -> Result<(), BackendError> {
        if self.discovery.is_some() || self.outcome.is_some() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "catalog discovery is already retained",
            ));
        }
        let handle = self.discover()?;
        self.discovery = Some(Discovery { generation, handle });
        Ok(())
    }

    /// One poll is reserved independently of event traffic. Pending never wakes.
    pub(super) fn poll_catalog_completion(&mut self) -> bool {
        let Some(discovery) = &self.discovery else {
            return false;
        };
        let result = match self.service.validate_request(discovery.handle.id()) {
            Err(error) => Err(error),
            Ok(()) if discovery.handle.id().sequence == 0 => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "zero discovery request sequence",
            )),
            Ok(()) => match discovery.handle.try_poll() {
                Ok(RequestPoll::Pending) => return false,
                Err(error) if error.code == ErrorCode::Busy => return false,
                Err(error) | Ok(RequestPoll::Ready(Err(error))) => Err(error),
                Ok(RequestPoll::Ready(Ok(QueryResult::Sessions(records)))) => {
                    self.validate_records(&records).map(|()| records)
                }
                Ok(RequestPoll::Ready(Ok(_))) => Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "discovery returned a different query result",
                )),
            },
        };
        let discovery = self.discovery.take().expect("discovery retained above");
        self.outcome = Some(TypedCatalogOutcome {
            workspace: self.workspace.clone(),
            service: self.service.clone(),
            generation: discovery.generation,
            request: discovery.handle.id().clone(),
            result,
        });
        true
    }

    fn validate_records(&self, records: &[SessionRecord]) -> Result<(), BackendError> {
        for record in records {
            self.service.validate_workspace(&record.key.workspace)?;
            if record.key.workspace != self.workspace || record.key.session != record.summary.id {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "discovery record disagrees with query scope",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn take_catalog(&mut self) -> Option<TypedCatalogOutcome> {
        self.outcome.take()
    }

    pub(super) fn poll_observation(&mut self) -> Result<ClientObservation, BackendError> {
        if let Some(observation) = self.buffered.take() {
            return Ok(observation);
        }
        if self.closed {
            return Ok(ClientObservation::Empty);
        }
        if self.resync {
            return self.bootstrap().map(ClientObservation::Snapshot);
        }
        match self
            .subscription
            .as_ref()
            .expect("bootstrapped subscription")
            .try_poll()?
        {
            SubscriptionPoll::Empty => Ok(ClientObservation::Empty),
            SubscriptionPoll::Closed => {
                self.closed = true;
                Ok(ClientObservation::Closed)
            }
            SubscriptionPoll::ResyncRequired { cursor } => {
                self.resync = true;
                self.service.validate_service(&cursor.service)?;
                self.bootstrap().map(ClientObservation::Snapshot)
            }
            SubscriptionPoll::Event(event) => self.accept_event(event),
        }
    }

    pub(super) fn retain_observation(&mut self, observation: ClientObservation) {
        self.buffered = Some(observation);
    }

    pub(super) fn accept_event(
        &mut self,
        event: Event<BackendEvent>,
    ) -> Result<ClientObservation, BackendError> {
        self.service.validate_service(&event.cursor.service)?;
        if self
            .cursor
            .as_ref()
            .is_some_and(|cursor| event.cursor.revision <= cursor.revision)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "event cursor duplicated or regressed",
            ));
        }
        // The hub currently delivers globally. Ignored resources still consume
        // their valid global cursor, so the next matching event remains ordered.
        self.cursor = Some(event.cursor.clone());
        let matching = match &event.value {
            BackendEvent::RegistryChanged(_) => true,
            BackendEvent::SessionChanged(session) => session.key.workspace == self.workspace,
            BackendEvent::SessionReleased(lease) => {
                self.service.validate_service(&lease.service)?;
                lease.session.workspace == self.workspace
            }
            BackendEvent::WorkspaceReleased(workspace) => workspace == &self.workspace,
            BackendEvent::Diagnostic { resource, .. } => match resource {
                ResourceKey::Backend(backend) => backend == &self.service.backend,
                ResourceKey::Workspace(workspace) => workspace == &self.workspace,
                ResourceKey::Session(session) => session.workspace == self.workspace,
                ResourceKey::File(file) => file.workspace == self.workspace,
            },
        };
        Ok(if matching {
            ClientObservation::Event(event)
        } else {
            ClientObservation::Ignored
        })
    }
}
