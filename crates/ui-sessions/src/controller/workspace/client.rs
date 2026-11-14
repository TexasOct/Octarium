//! The workspace subscription and permission-consumer acquisition.
//!
//! One bootstrap/subscribe pair per controller; resync replaces observations
//! without touching original requests. This is not a second Backend API: the
//! feature modules submit their own commands and retain their own handles.
use std::sync::Arc;

use octarium_api::{
    BackendError, BackendHandle, BackendSnapshot, ErrorCode, ServiceId, Subscription,
    SubscriptionPoll, Wake, WorkspaceKey,
    events::{BackendEvent, Event},
    identity::{EventCursor, ResourceKey},
};

pub(crate) enum ClientObservation {
    Empty,
    Ignored,
    Snapshot(BackendSnapshot),
    Event(Event<BackendEvent>),
    Closed,
}

pub(crate) struct WorkspaceClient {
    pub(crate) backend: BackendHandle,
    pub(crate) permission_consumer:
        Option<octarium_domain::session::permission::PermissionConsumerGuard>,
    pub(crate) permission_request: Option<octarium_api::PermissionConsumerRequest>,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) service: ServiceId,
    cursor: Option<EventCursor>,
    pub(crate) subscription: Option<Subscription<BackendEvent>>,
    pub(crate) resync: bool,
    pub(crate) closed: bool,
    // Terminal observation failures withdraw custody without hiding the refusal
    // or retrying bootstrap until an explicit refresh.
    pub(crate) observation_error: Option<BackendError>,
    wake: Option<Wake>,
    // Stored callbacks retain only a weak interest, even after subscription drop.
    _interest: Arc<()>,
    buffered: Option<ClientObservation>,
}

impl WorkspaceClient {
    pub(crate) fn new(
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
            permission_request: None,
            workspace,
            service,
            cursor: None,
            subscription: None,
            resync: true,
            closed: false,
            observation_error: None,
            wake,
            _interest: interest,
            buffered: None,
        })
    }

    pub(crate) fn service(&self) -> &ServiceId {
        &self.service
    }

    pub(crate) fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }

    /// A fresh presentation opening must not consume lookahead from its
    /// predecessor. Replace observations without touching original requests.
    pub(crate) fn refresh_observations(&mut self) {
        self.buffered = None;
        self.subscription = None;
        self.resync = true;
        self.closed = false;
        self.observation_error = None;
    }

    pub(crate) fn bootstrap(&mut self) -> Result<BackendSnapshot, BackendError> {
        if let Some(error) = &self.observation_error {
            return Err(error.clone());
        }
        let result = self.bootstrap_inner();
        if let Err(error) = &result
            && error.code != ErrorCode::Busy
        {
            self.permission_request = None;
            self.permission_consumer = None;
            self.closed = true;
            self.observation_error = Some(error.clone());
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
        let mut seen = std::collections::HashSet::new();
        for session in &snapshot.sessions {
            if !seen.insert(&session.key)
                || session.key.session != session.summary.id
                || session.generation == Some(0)
            {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "snapshot session identity disagrees",
                ));
            }
        }
        // Start only after validation, but do not suspend observation while IO
        // is pending: closure/workspace release must still cancel that interest.
        // Temporary resync retains both pending interest and a granted epoch.
        if self.permission_consumer.is_none() && self.permission_request.is_none() {
            self.permission_request = match self
                .backend
                .request_permission_consumer(&self.workspace, self.wake.clone())
            {
                Ok(request) => Some(request),
                Err(error) if error.code == ErrorCode::Unsupported => None,
                Err(error) => return Err(error),
            };
        }
        self.poll_permission_consumer()?;
        // Adopt the atomic pair only after validation; original requests survive.
        self.cursor = Some(snapshot.cursor.clone());
        self.subscription = Some(bootstrap.subscription);
        self.resync = false;
        self.closed = false;
        Ok(snapshot)
    }

    fn poll_permission_consumer(&mut self) -> Result<(), BackendError> {
        if let Some(request) = &mut self.permission_request {
            match request.try_take() {
                Ok(Some(guard)) => {
                    self.permission_consumer = Some(guard);
                    self.permission_request = None;
                }
                Ok(None) => {}
                Err(error) if error.code == ErrorCode::Busy => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub(crate) fn poll_observation(&mut self) -> Result<ClientObservation, BackendError> {
        if let Some(error) = &self.observation_error {
            return Err(error.clone());
        }
        let result = self.poll_observation_inner().and_then(|observation| {
            if !self.closed && self.subscription.is_some() {
                self.poll_permission_consumer()?;
            }
            Ok(observation)
        });
        if let Err(error) = &result
            && error.code != ErrorCode::Busy
        {
            self.permission_request = None;
            self.permission_consumer = None;
            self.closed = true;
            self.observation_error = Some(error.clone());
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
                self.closed = true;
                self.permission_request = None;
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

    /// Withdraw observation and permission interest. Original requests owned
    /// by feature modules are untouched.
    pub(crate) fn withdraw(&mut self) {
        self.subscription = None;
        self.buffered = None;
        self.permission_request = None;
        self.permission_consumer = None;
        self.closed = true;
        self.resync = false;
    }

    pub(crate) fn retain_observation(&mut self, observation: ClientObservation) {
        self.buffered = Some(observation);
    }

    pub(crate) fn accept_event(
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
            self.permission_request = None;
            self.permission_consumer = None;
            self.closed = true;
            self.subscription = None;
        }
        let matching = match &event.value {
            BackendEvent::TerminalAgentsChanged(_) => false,
            BackendEvent::QueueRecoveriesChanged => true,
            BackendEvent::RegistryChanged(_) => true,
            BackendEvent::SessionChanged(session) => {
                if session.key.session != session.summary.id || session.generation == Some(0) {
                    return Err(BackendError::new(
                        ErrorCode::InvalidInput,
                        "invalid observed session identity",
                    ));
                }
                session.key.workspace == self.workspace
            }
            BackendEvent::SessionReleased(lease) => {
                self.service.validate_service(&lease.service)?;
                lease.session.workspace == self.workspace
            }
            BackendEvent::SessionRemoved(session) => session.workspace == self.workspace,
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
pub mod tests;
