//! Bounded, pseudonymous subscription observability.
//!
//! Subscription records describe lifecycle and delivery outcomes only. Event
//! bodies, paths, raw errors, cursors and payloads never enter this vocabulary.
//! Updates are sampled by the poller so a busy subscription keeps one debug
//! record per second with a cumulative count.

use std::time::{Duration, Instant};

use octarium_api::{ServiceId, WorkspaceKey};
use octarium_logging::{
    EventFields, EventSpec, FieldKind, FieldSpec, IdentityKind, Level, LogContext, Logger,
};
use octarium_wire::lifecycle::{WireSubscriptionEventBody, WireSubscriptionMode};

const TARGET: &str = "octarium::daemon::subscription";
const UPDATE_LOG_INTERVAL: Duration = Duration::from_secs(1);
const MODE_LABELS: &[&str] = &["metadata", "windowed", "full"];
const UPDATE_KIND_LABELS: &[&str] = &[
    "session_changed",
    "session_updated",
    "session_metadata",
    "session_removed",
    "session_released",
    "registry",
    "terminal_agents",
    "queue_recoveries",
    "other",
];
const RESYNC_REASON_LABELS: &[&str] = &[
    "poll_failed",
    "window_unrepresentable",
    "update_unrepresentable",
    "delivery_lost",
    "hub_lagged",
];

static OPENED: EventSpec = EventSpec::new(
    TARGET,
    Level::Info,
    "daemon.subscription.opened",
    "Subscription opened",
    &[
        FieldSpec::new("mode", FieldKind::Label(MODE_LABELS)),
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("sessions", FieldKind::Unsigned),
    ],
);
static SNAPSHOT_FAILED: EventSpec = EventSpec::new(
    TARGET,
    Level::Warn,
    "daemon.subscription.snapshot_failed",
    "Subscription snapshot was not delivered",
    &[FieldSpec::new("reason", FieldKind::Label(&["delivery"]))],
);
static UPDATE_DELIVERED: EventSpec = EventSpec::new(
    TARGET,
    Level::Debug,
    "daemon.subscription.update.delivered",
    "Subscription update delivered",
    &[
        FieldSpec::new("updates", FieldKind::Unsigned),
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("kind", FieldKind::Label(UPDATE_KIND_LABELS)),
    ],
);
static RESYNC_REQUESTED: EventSpec = EventSpec::new(
    TARGET,
    Level::Warn,
    "daemon.subscription.resync.requested",
    "Subscription resync requested",
    &[
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("reason", FieldKind::Label(RESYNC_REASON_LABELS)),
    ],
);
static RESYNC_DELIVERED: EventSpec = EventSpec::new(
    TARGET,
    Level::Info,
    "daemon.subscription.resync.delivered",
    "Subscription resync delivered",
    &[
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("reason", FieldKind::Label(RESYNC_REASON_LABELS)),
    ],
);
static RESYNC_CANCELLED: EventSpec = EventSpec::new(
    TARGET,
    Level::Debug,
    "daemon.subscription.resync.cancelled",
    "Subscription resync cancelled",
    &[
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("reason", FieldKind::Label(RESYNC_REASON_LABELS)),
    ],
);
static RESYNC_FAILED: EventSpec = EventSpec::new(
    TARGET,
    Level::Error,
    "daemon.subscription.resync.failed",
    "Subscription resync failed",
    &[
        FieldSpec::new("revision", FieldKind::Unsigned),
        FieldSpec::new("reason", FieldKind::Label(RESYNC_REASON_LABELS)),
    ],
);

pub(crate) static INVENTORY: &[&EventSpec] = &[
    &OPENED,
    &SNAPSHOT_FAILED,
    &UPDATE_DELIVERED,
    &RESYNC_REQUESTED,
    &RESYNC_DELIVERED,
    &RESYNC_CANCELLED,
    &RESYNC_FAILED,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SubscriptionMode {
    Metadata,
    Windowed,
    Full,
}

impl SubscriptionMode {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Metadata => "metadata",
            Self::Windowed => "windowed",
            Self::Full => "full",
        }
    }
}

impl From<WireSubscriptionMode> for SubscriptionMode {
    fn from(mode: WireSubscriptionMode) -> Self {
        match mode {
            WireSubscriptionMode::Metadata => Self::Metadata,
            WireSubscriptionMode::Windowed => Self::Windowed,
            WireSubscriptionMode::Full => Self::Full,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UpdateKind {
    SessionChanged,
    SessionUpdated,
    SessionMetadata,
    SessionRemoved,
    SessionReleased,
    Registry,
    TerminalAgents,
    QueueRecoveries,
    Other,
}

impl UpdateKind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::SessionChanged => "session_changed",
            Self::SessionUpdated => "session_updated",
            Self::SessionMetadata => "session_metadata",
            Self::SessionRemoved => "session_removed",
            Self::SessionReleased => "session_released",
            Self::Registry => "registry",
            Self::TerminalAgents => "terminal_agents",
            Self::QueueRecoveries => "queue_recoveries",
            Self::Other => "other",
        }
    }

    pub(crate) fn of(body: &WireSubscriptionEventBody) -> Self {
        match body {
            WireSubscriptionEventBody::SessionMetadataChanged { .. } => Self::SessionMetadata,
            WireSubscriptionEventBody::RegistryChanged { .. } => Self::Registry,
            WireSubscriptionEventBody::TerminalAgentsChanged { .. } => Self::TerminalAgents,
            WireSubscriptionEventBody::QueueRecoveriesChanged => Self::QueueRecoveries,
            WireSubscriptionEventBody::WorkspaceReleased { .. } => Self::Other,
            WireSubscriptionEventBody::SessionChanged { .. } => Self::SessionChanged,
            WireSubscriptionEventBody::SessionUpdated { .. } => Self::SessionUpdated,
            WireSubscriptionEventBody::SessionReleased { .. } => Self::SessionReleased,
            WireSubscriptionEventBody::SessionRemoved { .. } => Self::SessionRemoved,
            WireSubscriptionEventBody::Diagnostic { .. } => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResyncReason {
    PollFailed,
    WindowUnrepresentable,
    UpdateUnrepresentable,
    DeliveryLost,
    HubLagged,
}

impl ResyncReason {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::PollFailed => "poll_failed",
            Self::WindowUnrepresentable => "window_unrepresentable",
            Self::UpdateUnrepresentable => "update_unrepresentable",
            Self::DeliveryLost => "delivery_lost",
            Self::HubLagged => "hub_lagged",
        }
    }
}

/// One subscription's pseudonymous log context and update sampling state.
pub(crate) struct SubscriptionLog {
    logger: Option<Logger>,
    context: LogContext,
    last_update_log: Option<Instant>,
    updates: u64,
}

impl SubscriptionLog {
    pub(crate) fn new(
        logger: Option<Logger>,
        service: &ServiceId,
        workspace: &WorkspaceKey,
        origin: u64,
        subscription: u64,
    ) -> Self {
        let context = if let Some(logger) = &logger {
            let service_ref = logger.reference(
                IdentityKind::Service,
                None,
                &serde_json::to_string(service)
                    .expect("a backend service identity always serializes"),
            );
            let workspace_ref = if workspace.backend == service.backend {
                service_ref.as_ref().and_then(|parent| {
                    logger.reference(
                        IdentityKind::Workspace,
                        Some(parent),
                        workspace.workspace.as_str(),
                    )
                })
            } else {
                None
            };
            let request_ref = service_ref.as_ref().and_then(|parent| {
                logger.reference(
                    IdentityKind::Request,
                    Some(parent),
                    &serde_json::to_string(&(origin, subscription))
                        .expect("a subscription request identity always serializes"),
                )
            });
            let mut context = LogContext::new();
            if let Some(reference) = service_ref {
                context = context.with_reference(IdentityKind::Service, reference);
            }
            if let Some(reference) = workspace_ref {
                context = context.with_reference(IdentityKind::Workspace, reference);
            }
            if let Some(reference) = request_ref {
                context = context.with_reference(IdentityKind::Request, reference);
            }
            context
        } else {
            LogContext::new()
        };
        Self {
            logger,
            context,
            last_update_log: None,
            updates: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self {
            logger: None,
            context: LogContext::new(),
            last_update_log: None,
            updates: 0,
        }
    }

    pub(crate) fn opened(&self, mode: SubscriptionMode, revision: u64, sessions: usize) {
        self.emit(&OPENED, |fields| {
            fields
                .label("mode", mode.label())
                .unsigned("revision", revision)
                .unsigned("sessions", sessions as u64);
        });
    }

    pub(crate) fn snapshot_failed(&self) {
        self.emit(&SNAPSHOT_FAILED, |fields| {
            fields.label("reason", "delivery");
        });
    }

    pub(crate) fn update_delivered(&mut self, revision: u64, kind: UpdateKind) {
        self.update_delivered_at(revision, kind, Instant::now());
    }

    pub(crate) fn update_delivered_at(&mut self, revision: u64, kind: UpdateKind, at: Instant) {
        self.updates = self.updates.saturating_add(1);
        if self.last_update_log.is_some_and(|last| {
            at.checked_duration_since(last).unwrap_or_default() < UPDATE_LOG_INTERVAL
        }) {
            return;
        }
        self.last_update_log = Some(at);
        let updates = self.updates;
        self.emit(&UPDATE_DELIVERED, |fields| {
            fields
                .unsigned("updates", updates)
                .unsigned("revision", revision)
                .label("kind", kind.label());
        });
    }

    pub(crate) fn resync_requested(&self, revision: u64, reason: ResyncReason) {
        self.emit(&RESYNC_REQUESTED, |fields| {
            fields
                .unsigned("revision", revision)
                .label("reason", reason.label());
        });
    }

    pub(crate) fn resync_delivered(&self, revision: u64, reason: ResyncReason) {
        self.emit(&RESYNC_DELIVERED, |fields| {
            fields
                .unsigned("revision", revision)
                .label("reason", reason.label());
        });
    }

    pub(crate) fn resync_cancelled(&self, revision: u64, reason: ResyncReason) {
        self.emit(&RESYNC_CANCELLED, |fields| {
            fields
                .unsigned("revision", revision)
                .label("reason", reason.label());
        });
    }

    pub(crate) fn resync_failed(&self, revision: u64, reason: ResyncReason) {
        self.emit(&RESYNC_FAILED, |fields| {
            fields
                .unsigned("revision", revision)
                .label("reason", reason.label());
        });
    }

    fn emit(&self, spec: &'static EventSpec, fields: impl FnOnce(&mut EventFields)) {
        if let Some(logger) = &self.logger {
            logger.emit(spec, &self.context, fields);
        }
    }
}

#[cfg(test)]
mod tests;
