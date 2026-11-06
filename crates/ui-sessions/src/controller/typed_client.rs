//! Workspace-scoped observations and retained Backend command requests.
use std::sync::Arc;

use octarium_api::{
    BackendError, BackendHandle, BackendSnapshot, ErrorCode, Query, QueryResult, RequestHandle,
    RequestId, RequestPoll, ServiceId, Subscription, SubscriptionPoll, Wake, WorkspaceKey,
    events::{BackendEvent, Event},
    identity::{EventCursor, ResourceKey},
    snapshots::SessionRecord,
};

mod commands;
pub(super) use commands::CommandOutcome;
#[cfg(test)]
pub(super) use commands::CommandOwner;

pub(super) enum ClientObservation {
    Empty,
    Ignored,
    Snapshot(BackendSnapshot),
    Event(Event<BackendEvent>),
    Closed,
}

pub struct TypedCatalogOutcome {
    pub workspace: WorkspaceKey,
    pub service: ServiceId,
    pub generation: u64,
    pub request: RequestId,
    pub result: Result<Vec<SessionRecord>, BackendError>,
}

struct Discovery {
    generation: u64,
    handle: RequestHandle<QueryResult>,
    notified: bool,
}

pub(super) struct TypedSessionClient {
    backend: BackendHandle,
    permission_consumer: Option<octarium_domain::session::permission::PermissionConsumerGuard>,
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
    discovered: Vec<SessionRecord>,
    catalog_generation: Option<u64>,
    catalog_active: bool,
    buffered: Option<ClientObservation>,
    commands: commands::CommandRequests,
}

impl TypedSessionClient {
    pub(super) fn cancel_close_request(
        &self,
        request: &RequestId,
    ) -> Result<octarium_api::Cancellation, BackendError> {
        self.service.validate_request(request)?;
        self.backend.cancel(request)
    }

    pub(super) fn close_request_outcome(
        &self,
        request: &RequestId,
    ) -> Result<octarium_api::RequestHandle<QueryResult>, BackendError> {
        self.service.validate_request(request)?;
        self.backend.query(Query::RequestOutcome {
            request: request.clone(),
        })
    }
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
        // Do not claim to respond until an atomic bootstrap has been validated.
        let permission_consumer = None;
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
            permission_consumer,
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
            discovered: Vec::new(),
            catalog_generation: None,
            catalog_active: false,
            buffered: None,
            commands: commands::CommandRequests::default(),
        })
    }

    pub(super) fn service(&self) -> &ServiceId {
        &self.service
    }

    pub(super) fn backend(&self) -> octarium_api::BackendHandle {
        self.backend.clone()
    }

    pub(super) fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }

    /// Admission retains the original request until its terminal result is read.
    /// Subscription replacement and workspace presentation changes do not replay it.
    pub(super) fn command(
        &mut self,
        command: octarium_api::Command,
    ) -> Result<RequestId, BackendError> {
        self.service.validate_service(&self.backend.identity())?;
        self.commands.admit(
            &self.backend,
            &self.service,
            &self.workspace,
            command,
            self.wake.as_ref(),
        )
    }

    pub(super) fn poll_commands(&mut self, quota: usize) -> bool {
        self.commands.poll(&self.service, quota, self.wake.as_ref())
    }

    pub(super) fn take_command(&mut self) -> Option<CommandOutcome> {
        self.commands.take_outcome()
    }

    /// A fresh presentation opening must not consume lookahead from its
    /// predecessor. Replace observations without touching original requests.
    pub(super) fn refresh_observations(&mut self) {
        self.buffered = None;
        self.subscription = None;
        self.resync = true;
        self.closed = false;
    }

    pub(super) fn bootstrap(&mut self) -> Result<BackendSnapshot, BackendError> {
        let result = self.bootstrap_inner();
        if result
            .as_ref()
            .is_err_and(|error| error.code != ErrorCode::Busy)
        {
            self.permission_consumer = None;
        }
        result
    }

    fn bootstrap_inner(&mut self) -> Result<BackendSnapshot, BackendError> {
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
        // Only a validated, usable observation channel may respond to tools.
        // A temporary resync keeps its guard; recovery from closure gets a new
        // epoch and can never revive requests from the withdrawn consumer.
        if self.permission_consumer.is_none() {
            self.permission_consumer = match self.backend.permission_consumer(&self.workspace) {
                Ok(consumer) => Some(consumer),
                Err(error) if error.code == ErrorCode::Unsupported => None,
                Err(error) => return Err(error),
            };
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
        if self
            .catalog_generation
            .is_some_and(|previous| generation <= previous)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "catalog generation did not advance",
            ));
        }
        let handle = self.discover()?;
        self.discovered.clear();
        self.catalog_generation = Some(generation);
        self.catalog_active = true;
        let notified = self
            .wake
            .as_ref()
            .is_none_or(|wake| handle.notify_when_complete(wake.clone()).is_ok());
        self.discovery = Some(Discovery {
            generation,
            handle,
            notified,
        });
        Ok(())
    }

    /// One poll is reserved independently of event traffic. Pending never wakes.
    pub(super) fn poll_catalog_completion(&mut self) -> bool {
        let Some(discovery) = &mut self.discovery else {
            return false;
        };
        if !discovery.notified
            && let Some(wake) = &self.wake
        {
            discovery.notified = discovery.handle.notify_when_complete(wake.clone()).is_ok();
        }
        let result = match self
            .service
            .validate_service(&self.backend.identity())
            .and_then(|()| self.service.validate_request(discovery.handle.id()))
        {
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
        self.discovered = if self.catalog_active {
            result.as_ref().ok().cloned().unwrap_or_default()
        } else {
            Vec::new()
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

    pub(super) fn discovered_source(
        &self,
        summary: &octarium_domain::SessionSummary,
    ) -> Result<Option<octarium_api::commands::SessionOpenSource>, BackendError> {
        self.service.validate_service(&self.backend.identity())?;
        if !self.catalog_active {
            return Ok(None);
        }
        let Some(record) = self
            .discovered
            .iter()
            .find(|record| record.key.session == summary.id)
        else {
            return Ok(None);
        };
        if record.summary != *summary {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "discovered Session summary changed",
            ));
        }
        Ok(Some(octarium_api::commands::SessionOpenSource::Discovered(
            summary.clone(),
        )))
    }

    #[cfg(test)]
    pub(super) fn is_discovered(&self, summary: &octarium_domain::SessionSummary) -> bool {
        self.discovered_source(summary)
            .is_ok_and(|source| source.is_some())
    }

    fn validate_records(&self, records: &[SessionRecord]) -> Result<(), BackendError> {
        let mut seen = std::collections::HashSet::new();
        for record in records {
            if !seen.insert(&record.key) {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "duplicate discovery record",
                ));
            }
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
        let result = self.poll_observation_inner();
        if result
            .as_ref()
            .is_err_and(|error| error.code != ErrorCode::Busy)
        {
            self.permission_consumer = None;
        }
        result
    }

    fn poll_observation_inner(&mut self) -> Result<ClientObservation, BackendError> {
        self.service.validate_service(&self.backend.identity())?;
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
                self.discovered.clear();
                self.catalog_active = false;
                self.closed = true;
                self.permission_consumer = None;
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
        if matches!(&event.value, BackendEvent::WorkspaceReleased(workspace) if workspace == &self.workspace)
        {
            self.discovered.clear();
            self.catalog_active = false;
            self.permission_consumer = None;
            self.closed = true;
            self.subscription = None;
        }
        let matching = match &event.value {
            BackendEvent::TerminalAgentsChanged(_) => false,
            BackendEvent::QueueRecoveriesChanged => true,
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

#[cfg(test)]
pub(crate) mod tests;
