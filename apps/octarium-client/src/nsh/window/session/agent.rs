//! Created-session navigation for an agent change: the App half of the
//! composer's agent selector. The selector and its submission live in
//! `octarium_ui_sessions::composer::view`; this keeps only the pending intent
//! and the receipt that tells the App which new session to open.

use octarium_api::SessionKey;
use octarium_ui_sessions::controller::{AgentIntent, CreatedSession};

use crate::nsh::window::model::Model;

/// A submitted agent change, with the selection revision it was built from,
/// and the created session once its receipt arrived.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) created: Option<CreatedSession>,
    pub(crate) pending: Option<(AgentIntent, u64)>,
}

impl Selection {
    /// Fold the worker's freshly created sessions into the pending change.
    pub(crate) fn observe(&mut self, created: Vec<CreatedSession>) {
        let Some((intent, _)) = self.pending.as_ref() else {
            return;
        };
        if let Some(receipt) = created.into_iter().find(|receipt| {
            receipt.intent == *intent
                && receipt.request.service == intent.target.service
                && receipt.request.sequence != 0
                && receipt.session.workspace == intent.target.session.workspace
                && receipt.session != intent.target.session
        }) {
            self.created = Some(receipt);
        }
    }

    /// The session to select once a pending agent change was applied.
    pub(crate) fn destination(
        &mut self,
        model: &Model,
        selected: Option<&SessionKey>,
        revision: u64,
        composing: bool,
    ) -> Option<SessionKey> {
        let (intent, pending_revision) = self.pending.as_ref()?;
        if *pending_revision != revision
            || selected != Some(&intent.target.session)
            || model.request != intent.target.connection
            || model.service.as_ref() != Some(&intent.target.service)
            || !model.connected
            || model.selected.as_ref() != Some(&intent.target.session.workspace)
        {
            self.pending = None;
            self.created = None;
            return None;
        }
        let source = model
            .sessions
            .iter()
            .find(|row| row.key == intent.target.session)?;
        if source.revision != intent.target.revision
            || source.generation != intent.target.generation
            || source.incarnation != Some(intent.target.incarnation)
            || source.agent.target.as_ref() != Some(&intent.target)
            || !model.workspaces.iter().any(|row| {
                row.key == intent.target.session.workspace
                    && row.project_id == intent.target.project
            })
        {
            self.pending = None;
            self.created = None;
            return None;
        }
        if composing {
            return None;
        }
        let receipt = self.created.as_ref()?;
        model
            .sessions
            .iter()
            .find(|row| {
                row.key == receipt.session && row.incarnation.is_some_and(|opening| opening != 0)
            })
            .map(|row| row.key.clone())
    }

    /// Record that the counted session was opened for this selection.
    pub(crate) fn commit(&mut self, key: &SessionKey) {
        if self
            .created
            .as_ref()
            .is_none_or(|receipt| &receipt.session != key)
        {
            return;
        }
        self.created = None;
        self.pending = None;
    }
}
