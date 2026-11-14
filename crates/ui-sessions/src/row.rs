//! The Sessions feature's immutable read model for one observed session.
//!
//! The worker projects one `SessionRow` per observed snapshot and fills each
//! feature view from the owner that holds its originals; views and the app only
//! read it. It carries no handle, request or execution authority.
use std::sync::Arc;

use octarium_api::{SessionKey, snapshots::SessionSnapshot};
use octarium_domain::RuntimeState;
use octarium_ui_message::rows::TranscriptRow;
use octarium_ui_subagents::view_model::{self, SubagentsView};

use crate::controller::{
    AgentView, CompletionView, ComposerView, PermissionView, QueueView, SettingsView, StopView,
};

#[derive(Clone, PartialEq)]
pub struct SessionRow {
    pub key: SessionKey,
    pub title: String,
    pub state: RuntimeState,
    pub revision: u64,
    pub generation: Option<u64>,
    pub incarnation: Option<u64>,
    pub transcript: Arc<Vec<TranscriptRow>>,
    pub composer: ComposerView,
    pub completion: CompletionView,
    pub agent: AgentView,
    pub session_settings: SettingsView,
    pub subagents: SubagentsView,
    pub stop: StopView,
    pub queue: QueueView,
    pub recovery_status: String,
    pub permissions: Vec<PermissionView>,
    pub permission_timeout: Option<String>,
    /// Typed opening failure; only SourceMissing proves exact native absence.
    pub history_error: Option<octarium_api::BackendError>,
}

impl SessionRow {
    /// Observed facts only. Feature views start empty and are filled by the
    /// owner of their originals; a fresh row never implies an editable draft.
    pub fn from_snapshot(snapshot: &SessionSnapshot, transcript: Arc<Vec<TranscriptRow>>) -> Self {
        Self {
            key: snapshot.key.clone(),
            title: snapshot
                .summary
                .display_name_or("Untitled session")
                .to_owned(),
            state: snapshot.runtime.clone(),
            revision: snapshot.revision,
            generation: snapshot.generation,
            incarnation: snapshot.opening.as_ref().map(|opening| opening.incarnation),
            transcript,
            history_error: snapshot
                .opening
                .as_ref()
                .and_then(|opening| opening.history_error.clone()),
            composer: ComposerView::default(),
            completion: CompletionView::default(),
            agent: AgentView::default(),
            session_settings: Default::default(),
            subagents: view_model::project(snapshot),
            stop: StopView::default(),
            queue: super::controller::queue_view_from_snapshot(snapshot),
            recovery_status: String::new(),
            permissions: Vec::new(),
            permission_timeout: snapshot.permission_timeout.as_ref().map(
                |(generation, request)| {
                    format!("Permission request {request} expired in generation {generation}.")
                },
            ),
        }
    }

    /// The responding observation was withdrawn: the row stays readable, but
    /// nothing on it may act until a fresh observation projects it again.
    pub fn withdraw(&mut self) {
        self.composer.sendable = false;
        self.stop.enabled = false;
        self.queue.target = None;
        for card in &mut self.queue.cards {
            card.mutable = false;
            card.resume = false;
            card.priority = false;
        }
        self.completion = Default::default();
        self.subagents.inspection.enabled = false;
        self.agent = Default::default();
        self.session_settings = Default::default();
        for permission in &mut self.permissions {
            permission.enabled = false;
            permission.status =
                "Responding connection was withdrawn. Reconnect or select the workspace again."
                    .into();
        }
    }
}
