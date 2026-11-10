//! Agent selection for one session composer and for the settings page.
//!
//! Rebuild status: selection identity and the picker surface are in place; model
//! and thinking pickers hang off the same selection in a later slice.

use nsh_core::prelude::*;
use octarium_api::SessionKey;

use super::super::shell::style::{self, ColorRole, ModernStyled, dimension, space};

/// The agent choice a composer or the settings page currently shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    /// Selected agent id, when the catalog advertised one.
    pub(crate) agent: Option<String>,
    /// Whether the picker is open (a menu, never a modal).
    pub(crate) open: bool,
    /// A submitted agent change, with the selection revision it was built from.
    pub(crate) created: Option<crate::nsh::controller::agent::picker::CreatedSession>,
    pub(crate) pending: Option<(crate::nsh::controller::agent::picker::AgentIntent, u64)>,
}

impl Selection {
    /// Fold the worker's freshly created sessions into the picker.
    pub(crate) fn observe(
        &mut self,
        created: Vec<crate::nsh::controller::agent::picker::CreatedSession>,
    ) {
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
        model: &crate::nsh::model::Model,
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

    pub(crate) fn label(&self) -> String {
        self.agent.clone().unwrap_or_else(|| "Agent".to_owned())
    }
}

/// The picker trigger. The menu itself is owned by the caller's overlay layer.
pub(crate) fn agent_picker(selection: &Selection, disabled: bool) -> impl IntoElement {
    let label = selection.label();
    style::row()
        .h(px(dimension::CONTROL))
        .px(px(space::SM))
        .gap(px(space::XS))
        .bg(style::color(ColorRole::Inset))
        .disabled(disabled)
        .child(text(label).modern_type(style::typography::UI))
}

/// Whether the advertised agent may take this control choice.
///
/// Rebuild status: the real catalog lookup lives in the controller; this keeps the
/// same decision seam so the settings page and the composer agree.
pub(crate) fn choice_enabled(
    agent: &crate::nsh::controller::agent::picker::AgentView,
    choice: &octarium_api::snapshots::SettingChoice,
) -> bool {
    crate::nsh::controller::agent::picker::advertised(agent, choice)
}
