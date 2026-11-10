//! Retained window/view state. Layouts read this owner; changing width never
//! creates another draft, connection, permission responder or command observer.

#![allow(
    dead_code,
    reason = "view-state helpers consumed once the composer is wired"
)]
use std::{rc::Rc, time::Duration};

use nsh_core::prelude::*;
use octarium_api::SessionKey;
use octarium_domain::session::DraftMode;

use super::{
    super::{
        controller::{
            connection::{Connection, EditAck},
            draft::{attachment_draft::RemoveAttachment, composer::SendIntent},
            queue::control::StopIntent,
        },
        model::{Model, SessionRow},
    },
    sessions::composer::{
        binding::{Binding, Effects, Proposal, Source},
        completion::{
            Completion,
            menu::{Insertion, Intent, Scope},
        },
        native::{EditorEvent, EditorRequest},
    },
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct LocalEdit {
    key: SessionKey,
    slot: DraftMode,
    binding: u64,
    restoration: u64,
    text: String,
    version: u64,
    source: Source,
    pinned_completion: bool,
}

impl LocalEdit {
    pub(super) fn capture(source: Source, text: String) -> Option<Self> {
        Some(Self {
            key: source.key.clone()?,
            slot: source.slot,
            binding: source.binding,
            restoration: source.restoration,
            text,
            version: 0,
            source,
            pinned_completion: false,
        })
    }

    pub(super) fn submit(
        &mut self,
        submit: impl FnOnce(SessionKey, DraftMode, u64, u64, String) -> Result<u64, String>,
    ) -> Result<(), String> {
        self.version = submit(
            self.key.clone(),
            self.slot,
            self.binding,
            self.restoration,
            self.text.clone(),
        )?;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Workspaces,
    Sessions,
    Conversation,
    Editor,
}

#[derive(Clone)]
pub(crate) struct ViewState {
    pub(crate) model: Signal<Model>,
    pub(crate) selected: Signal<Option<SessionKey>>,
    pub(crate) page: Signal<Page>,
    pub(crate) composing: Signal<bool>,
    pub(crate) file_composing: Signal<bool>,
    pub(crate) file_browser_open: Signal<bool>,
    pub(crate) current: Memo<Option<SessionRow>>,
    pub(crate) editor_value: Memo<String>,
    pub(crate) connection: Option<Rc<Connection>>,
    edits: Signal<Vec<LocalEdit>>,
    applied_edits: Signal<Vec<EditAck>>,
    composition_target: Signal<Option<(SessionKey, DraftMode)>>,
    composition_text: Signal<String>,
    composition_row: Signal<Option<SessionRow>>,
    awaiting_submission: Signal<Option<(SessionKey, u64)>>,
    submission_sequence: Signal<u64>,
    awaiting_stop: Signal<Option<u64>>,
    stop_sequence: Signal<u64>,
    binding: Signal<Binding>,
    native_request: Signal<EditorRequest>,
    binding_acks: Signal<Vec<Proposal>>,
    adopted_row: Signal<Option<SessionRow>>,
    editor_rows: Signal<Vec<(u64, SessionRow)>>,
    completion: Signal<Completion>,
    agent_selection: Signal<crate::nsh::ui::agent_picker::Selection>,
    selection_revision: Signal<u64>,
    agent_sequence: Signal<u64>,
    settings_sequence: Signal<u64>,
    settings_awaiting: Signal<Option<u64>>,
    agent_awaiting: Signal<Option<u64>>,
}

impl ViewState {
    pub(crate) fn new() -> Self {
        Self::with_connection(|| Connection::start(crate::nsh::ui::profile()))
    }

    fn with_connection(start: impl FnOnce() -> std::io::Result<Connection>) -> Self {
        let model = signal(Model::connecting(1));
        let selected = signal(None::<SessionKey>);
        let page = signal(Page::Workspaces);
        let edits = signal(Vec::<LocalEdit>::new());
        let composing = signal(false);
        let file_composing = signal(false);
        let file_browser_open = signal(false);
        let composition_target = signal(None::<(SessionKey, DraftMode)>);
        let composition_text = signal(String::new());
        let composition_row = signal(None::<SessionRow>);
        let awaiting_submission = signal(None::<(SessionKey, u64)>);
        let submission_sequence = signal(0_u64);
        let awaiting_stop = signal(None::<u64>);
        let stop_sequence = signal(0_u64);
        let protocol = Binding::new();
        let native_request = signal(protocol.output.clone());
        let binding = signal(protocol);
        let binding_acks = signal(Vec::<Proposal>::new());
        let adopted_row = signal(None::<SessionRow>);
        let editor_rows = signal(Vec::<(u64, SessionRow)>::new());
        let applied_edits = signal(Vec::<EditAck>::new());
        let completion = signal(Completion::default());
        let agent_selection = signal(crate::nsh::ui::agent_picker::Selection::default());
        let selection_revision = signal(0_u64);
        let agent_sequence = signal(0_u64);
        let agent_awaiting = signal(None::<u64>);
        let connection = match start() {
            Ok(connection) => Some(Rc::new(connection)),
            Err(error) => {
                model.update(|model| {
                    model.status = "Connection worker could not start".into();
                    model.error = Some(error.to_string());
                });
                None
            }
        };
        let current = computed(move || {
            if composing.get() {
                return composition_row.get();
            }
            model.with(|model| {
                model
                    .sessions
                    .iter()
                    .find(|row| Some(&row.key) == selected.get().as_ref())
                    .cloned()
            })
        });
        let editor_value = computed(move || {
            if composing.get() {
                return composition_text.get();
            }
            let Some((key, slot, binding)) = current
                .get()
                .map(|row| (row.key, row.composer.slot, row.composer.binding))
            else {
                return String::new();
            };
            edits
                .with(|edits| {
                    edits
                        .iter()
                        .rev()
                        .find(|edit| {
                            edit.key == key && edit.slot == slot && edit.binding == binding
                        })
                        .map(|edit| edit.text.clone())
                })
                .or_else(|| {
                    current
                        .get()
                        .filter(|row| row.key == key && row.composer.slot == slot)
                        .map(|row| row.composer.text)
                })
                .unwrap_or_default()
        });
        let state = Self {
            model,
            selected,
            page,
            composing,
            file_composing,
            file_browser_open,
            current,
            editor_value,
            connection,
            edits,
            applied_edits,
            composition_target,
            composition_text,
            composition_row,
            awaiting_submission,
            submission_sequence,
            awaiting_stop,
            stop_sequence,
            binding,
            native_request,
            binding_acks,
            adopted_row,
            editor_rows,
            completion,
            agent_selection,
            selection_revision,
            settings_sequence: signal(0),
            settings_awaiting: signal(None),
            agent_sequence,
            agent_awaiting,
        };
        if let Some(connection) = &state.connection {
            let poller = state.clone();
            set_interval(Duration::from_millis(16), move || poller.poll_connection());
            let stopping = connection.clone();
            cleanup(move || stopping.stop());
        }
        let previous_navigation = signal((page.get_untracked(), selected.get_untracked()));
        effect(move || {
            let navigation = (page.get(), selected.get());
            if previous_navigation.get_untracked() != navigation {
                previous_navigation.set(navigation);
                selection_revision.update(|revision| *revision += 1);
            }
        });
        let syncing = state.clone();
        effect(move || syncing.sync_editor());
        let completing = state.clone();
        effect(move || completing.sync_completion());
        state
    }

    #[cfg(test)]
    pub(super) fn fixture(connection: Connection) -> Self {
        Self::with_connection(|| Ok(connection))
    }

    #[cfg(test)]
    pub(super) fn fixture_selection(&self) -> crate::nsh::ui::agent_picker::Selection {
        self.agent_selection.get()
    }

    #[cfg(test)]
    pub(super) fn fixture_composition(&self, active: bool) {
        let source = self.desired_source().expect("fixture selected source");
        self.composition_from_source(source, self.editor_value.get(), active);
    }

    pub(super) fn poll_connection(&self) {
        let Some(poller) = &self.connection else {
            return;
        };
        let Self {
            model,
            selected,
            page,
            composing,
            edits,
            completion,
            binding_acks,
            applied_edits,
            awaiting_submission,
            awaiting_stop,
            agent_awaiting,
            agent_selection,
            selection_revision,
            ..
        } = self;
        let (
            model,
            selected,
            page,
            composing,
            edits,
            completion,
            binding_acks,
            applied_edits,
            awaiting_submission,
            awaiting_stop,
            agent_awaiting,
            agent_selection,
            selection_revision,
        ) = (
            *model,
            *selected,
            *page,
            *composing,
            *edits,
            *completion,
            *binding_acks,
            *applied_edits,
            *awaiting_submission,
            *awaiting_stop,
            *agent_awaiting,
            *agent_selection,
            *selection_revision,
        );
        // Local version zero means mailbox contention, not rejected text.
        edits.update(|edits| {
            completion.update(|completion| {
                if let Err(error) = submit_first_edit(
                    edits,
                    completion,
                    |key, slot, binding, restoration, text| {
                        poller.edit(key, slot, binding, restoration, text)
                    },
                ) {
                    model.update(|model| model.error = Some(error));
                }
            });
        });
        retry_binding_acks(poller, binding_acks, edits, model);
        if let Some(next) = poller
            .take()
            .filter(|next| next.request >= model.with_untracked(|model| model.request))
        {
            // Publish the rebased worker bytes before releasing overlays.
            // Old observation models may be discarded, but their local
            // edit success proofs travel independently of observation.
            model.set(next.clone());
            if self
                .settings_awaiting
                .get()
                .is_some_and(|submission| next.settings_submission >= submission)
            {
                self.settings_awaiting.set(None);
            }
            if agent_awaiting
                .get()
                .is_some_and(|submission| next.agent_submission >= submission)
            {
                agent_awaiting.set(None);
            }
            if awaiting_submission.with(|pending| {
                pending
                    .as_ref()
                    .is_some_and(|(_, submission)| next.submission >= *submission)
            }) {
                awaiting_submission.set(None);
            }
            if awaiting_stop
                .get()
                .is_some_and(|submission| next.stop_submission >= submission)
            {
                awaiting_stop.set(None);
            }
            if !composing.get() && !self.file_composing.get() {
                reconcile_selection(&next, selected, page, selection_revision);
            }
        }
        agent_selection.update(|selection| {
            selection.observe(poller.take_created_sessions());
            if page.get_untracked() != Page::Conversation {
                selection.pending = None;
                selection.created = None;
            }
        });
        let destination = agent_selection.with_untracked(|selection| {
            let mut next = selection.clone();
            let destination = model.with_untracked(|model| {
                next.destination(
                    model,
                    selected.get_untracked().as_ref(),
                    selection_revision.get_untracked(),
                    composing.get_untracked()
                        || self.file_composing.get_untracked()
                        || page.get_untracked() != Page::Conversation
                        || self.permission_source().is_none(),
                )
            });
            (next, destination)
        });
        agent_selection.set(destination.0);
        if let Some(destination) = destination.1 {
            select_session_with(
                selected,
                page,
                composing,
                selection_revision,
                destination.clone(),
                |key| poller.focus(model.with_untracked(|model| model.request), key),
            )
            .map(|()| agent_selection.update(|selection| selection.commit(&destination)))
            .unwrap_or_else(|error| model.update(|model| model.error = Some(error)));
        }
        let acknowledged = poller.take_applied_edits();
        applied_edits.update(|pending| pending.extend(acknowledged));
        model.with_untracked(|current| {
            applied_edits.update(|pending| {
                edits.update(|edits| {
                    completion.update(|completion| {
                        confirm_local_edits(edits, pending, current, completion);
                    })
                });
            });
        });
    }

    pub(crate) fn reconnect(&self) {
        if self.composing.get() || self.file_composing.get() {
            return;
        }
        if let Some(connection) = &self.connection {
            match connection.reconnect() {
                Ok(request) => {
                    self.selection_revision.update(|revision| *revision += 1);
                    self.selected.set(None);
                    self.page.set(Page::Workspaces);
                    self.model.set(Model::connecting(request));
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }

    pub(crate) fn select_workspace(&self, key: octarium_api::WorkspaceKey) {
        if self.composing.get() || self.file_composing.get() {
            return;
        }
        if let Some(connection) = &self.connection {
            match connection.select(key.clone()) {
                Ok(request) => {
                    self.selection_revision.update(|revision| *revision += 1);
                    self.selected.set(None);
                    self.page.set(Page::Sessions);
                    self.model.update(|model| {
                        model.request = request;
                        model.selected = Some(key);
                        model.sessions.clear();
                        model.error = None;
                        model.status = "Opening workspace observation…".into();
                    });
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }

    pub(crate) fn select_session(&self, key: SessionKey) {
        if self.file_composing.get() {
            return;
        }
        if let Err(error) = select_session_with(
            self.selected,
            self.page,
            self.composing,
            self.selection_revision,
            key,
            |key| {
                self.connection
                    .as_ref()
                    .map(|connection| connection.focus(self.model.with(|model| model.request), key))
                    .unwrap_or(Ok(()))
            },
        ) {
            self.model.update(|model| model.error = Some(error));
        }
    }

    pub(super) fn agent_disabled(&self, choice: &octarium_api::snapshots::SettingChoice) -> bool {
        self.permission_source().is_none()
            || self.agent_awaiting.get().is_some()
            || self
                .current
                .get()
                .is_none_or(|row| !crate::nsh::ui::agent_picker::choice_enabled(&row.agent, choice))
    }

    pub(super) fn new_agent_session(&self, choice: octarium_api::snapshots::SettingChoice) {
        if self.agent_disabled(&choice) {
            return;
        }
        let Some(target) = self.current.get().and_then(|row| row.agent.target) else {
            return;
        };
        let Some(submission) = self.agent_sequence.get().checked_add(1) else {
            return;
        };
        let intent = crate::nsh::controller::agent::picker::AgentIntent {
            target,
            choice,
            submission,
        };
        if let Some(connection) = &self.connection {
            match connection.new_agent_session(intent.target.connection, intent.clone()) {
                Ok(()) => {
                    self.agent_sequence.set(submission);
                    self.agent_awaiting.set(Some(submission));
                    self.agent_selection.update(|selection| {
                        selection.created = None;
                        selection.pending = Some((intent, self.selection_revision.get()))
                    });
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }

    pub(crate) fn session_settings_disabled(
        &self,
        intent: &crate::nsh::controller::agent::settings::SettingsSubmission,
    ) -> bool {
        self.permission_source().is_none()
            || self.settings_awaiting.get().is_some()
            || self.current.get().is_none_or(|row| {
                row.session_settings.target.as_ref() != Some(&intent.target)
                    || !row.session_settings.advertised(intent.slot, &intent.choice)
            })
    }

    pub(crate) fn session_settings(
        &self,
        mut intent: crate::nsh::controller::agent::settings::SettingsSubmission,
    ) {
        if self.session_settings_disabled(&intent) {
            return;
        }
        let Some(submission) = self.settings_sequence.get().checked_add(1) else {
            return;
        };
        intent.submission = submission;
        if let Some(connection) = &self.connection {
            match connection.session_settings(intent) {
                Ok(()) => {
                    self.settings_sequence.set(submission);
                    self.settings_awaiting.set(Some(submission));
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }

    fn desired_source(&self) -> Option<Source> {
        self.current.get().map(|row| {
            self.binding.with(|binding| {
                binding.source(
                    row.key,
                    row.composer.slot,
                    row.composer.binding,
                    row.composer.restoration,
                )
            })
        })
    }

    fn sync_editor(&self) {
        let completion = self.completion.get();
        let edits = self.edits.get();
        let acks = self.binding_acks.get();
        let Some(row) = self.current.get() else {
            // Withdraw editability without inventing a source or erasing bytes.
            // Old committed callbacks still carry their original adopted owner.
            let mut next = self.binding.get_untracked();
            if let Some(proposal) = next.revocation()
                && next
                    .propose(proposal, coordination_pending(&completion, &edits, &acks))
                    .is_ok()
            {
                self.native_request.set(next.output.clone());
                self.binding.set(next);
            }
            return;
        };
        let source = self.binding.with_untracked(|binding| {
            binding.source(
                row.key.clone(),
                row.composer.slot,
                row.composer.binding,
                row.composer.restoration,
            )
        });
        let mut request = self.native_request.get_untracked();
        request.text = self.editor_value.get();
        // Requested caret is one-shot and cannot inherit from the prior request.
        request.selection = None;
        request.completion_precondition = None;
        request.editable = row.composer.editable;
        request.status = row.composer.status.clone();
        request.accessibility_label = match row.composer.slot {
            DraftMode::Prompt => "Message draft",
            DraftMode::Steer => "Steering draft",
            DraftMode::FollowUp => "Follow-up draft",
        }
        .into();
        let proposal = Proposal {
            request,
            source,
            authority_request: self.model.with(|model| model.request),
            observed_context: Some((row.generation, row.incarnation)),
            predecessor: None,
        };
        // Track native protocol transitions without subscribing this effect to its
        // own writes. The request signal changes only for an admitted proposal.
        let result = self.binding.with_untracked(|binding| {
            let mut next = binding.clone();
            let result = propose_ordinary(&mut next, proposal, &completion, &edits, &acks);
            (next, result)
        });
        let (next, admission) = result;
        if let Err(error) = admission {
            if self
                .model
                .with_untracked(|model| model.error.as_ref() != Some(&error))
            {
                self.model.update(|model| model.error = Some(error));
            }
            return;
        }
        if next.output != self.native_request.get_untracked() {
            self.editor_rows.update(|rows| {
                rows.push((next.output.request_id, row));
                if rows.len() > 32 {
                    rows.remove(0);
                }
            });
            self.native_request.set(next.output.clone());
        }
        self.binding.set(next);
    }

    pub(crate) fn editor_request(&self) -> EditorRequest {
        self.native_request.get()
    }

    pub(crate) fn editor_proposal(&self) -> Option<Proposal> {
        self.binding.with(Binding::proposal)
    }

    pub(crate) fn editor_failure(&self) -> Option<String> {
        self.binding.with(Binding::failure)
    }

    /// Permission controls may act only from the real, currently adopted editor source.
    pub(crate) fn permission_source(&self) -> Option<Proposal> {
        if self.composing.get() || self.file_composing.get() || self.handoff_pending() {
            return None;
        }
        let proposal = self.editor_proposal()?;
        let current = self.current.get()?;
        let adopted = self.adopted_row.get()?;
        let valid = self.model.with(|model| {
            model.connected
                && proposal.authority_request == model.request
                && model.selected.as_ref() == Some(&current.key.workspace)
                && self.selected.get().as_ref() == Some(&current.key)
        }) && proposal.source.key.as_ref() == Some(&current.key)
            && proposal.source.slot == current.composer.slot
            && proposal.source.binding == current.composer.binding
            && proposal.source.restoration == current.composer.restoration
            && adopted.key == current.key
            && adopted.generation == current.generation
            && adopted.incarnation == current.incarnation
            && proposal.observed_context == Some((adopted.generation, adopted.incarnation))
            && self.binding.with(|binding| binding.ready(&proposal.source));
        valid.then_some(proposal)
    }

    pub(crate) fn editor_event(&self, event: &EditorEvent) {
        batch(|| self.receive_editor_event(event));
    }

    fn receive_editor_event(&self, event: &EditorEvent) {
        let mut received = None;
        let mut completion = self.completion.get_untracked();
        self.binding.update(|binding| {
            self.edits.update(|edits| {
                self.binding_acks.update(|acks| {
                    received = Some(coordinate_native_event(
                        binding,
                        event,
                        &mut completion,
                        edits,
                        acks,
                    ));
                });
            });
        });
        let effects = received.expect("native event processed synchronously");
        self.completion.set(completion);
        if let Some(error) = effects.error {
            self.model.update(|model| model.error = Some(error));
        }
        if let Some((source, text, active)) = effects.composition {
            self.composition_from_source(source, text, active);
        }
        if let Some(proposal) = effects.adopted {
            self.adopted_row.set(self.editor_rows.with(|rows| {
                rows.iter()
                    .find(|(id, _)| *id == proposal.request.request_id)
                    .map(|(_, row)| row.clone())
            }));
        }
        if let Some(connection) = &self.connection {
            retry_binding_acks(connection, self.binding_acks, self.edits, self.model);
        }
        self.sync_editor();
    }

    fn composition_from_source(&self, source: Source, text: String, active: bool) {
        if let Some(connection) = &self.connection {
            connection.composing(active);
        }
        if active && !self.composing.get() {
            let row = self
                .model
                .with(|model| {
                    model
                        .sessions
                        .iter()
                        .find(|row| {
                            Some(&row.key) == source.key.as_ref()
                                && row.composer.slot == source.slot
                                && row.composer.binding == source.binding
                                && row.composer.restoration == source.restoration
                        })
                        .cloned()
                })
                .or_else(|| self.adopted_row.get());
            // Pin the actual adopted row, never a newer model's binding.
            self.composition_row.set(row);
            self.composition_target
                .set(source.key.clone().map(|key| (key, source.slot)));
        }
        self.composition_text.set(text);
        self.composing.set(active);
        if !active {
            self.composition_target.set(None);
            self.composition_row.set(None);
            self.model.with(|model| {
                reconcile_selection(model, self.selected, self.page, self.selection_revision)
            });
        }
    }

    fn completion_scope(&self) -> Option<Scope> {
        let row = self.current.get()?;
        let (source, mut snapshot, adopted) =
            self.binding.with(Binding::latest_adopted_snapshot)?;
        if Some(&row.key) != source.key.as_ref()
            || row.composer.slot != source.slot
            || row.composer.binding != source.binding
            || row.composer.restoration != source.restoration
            || self.composing.get()
            || self.file_composing.get()
            || !self.binding.with(|binding| binding.ready(&source))
        {
            return None;
        }
        snapshot.editable &= row.composer.editable;
        Some(Scope {
            request: self.model.with(|model| model.request),
            source,
            snapshot,
            adopted,
            target: row.completion.target,
        })
    }

    fn sync_completion(&self) {
        let scope = self.completion_scope();
        let view = self
            .current
            .get()
            .map(|row| row.completion)
            .unwrap_or_default();
        let mut completion = self.completion.get_untracked();
        completion.set_blocked(
            self.edits.with(|edits| !edits.is_empty())
                || self.binding_acks.with(|acks| !acks.is_empty()),
        );
        self.model.with_untracked(|model| {
            for row in &model.sessions {
                completion.acknowledge_discovery(
                    model.request,
                    &row.key,
                    row.completion.submission,
                );
            }
        });
        let discover = completion.sync(scope, &view);
        if discover
            && let Some((request, intent)) = completion.discovery()
            && let Some(connection) = &self.connection
            && let Err(error) = connection.discover_commands(request, intent)
        {
            completion.refuse_admission(error);
        }
        if completion != self.completion.get_untracked() {
            self.completion.set(completion);
        }
    }

    pub(super) fn completion_policy(
        &self,
    ) -> Option<crate::nsh::ui::native_editor::CompletionPolicy> {
        self.binding.with(|binding| {
            self.completion
                .with(|completion| completion.policy(binding))
        })
    }

    pub(super) fn completion_reveal_policy(
        &self,
        intent: &Intent,
    ) -> Option<crate::nsh::ui::native_editor::CompletionPolicy> {
        let scope = self.completion_scope()?;
        let inventory = self.current.get()?.completion.inventory;
        self.binding.with(|binding| {
            self.completion
                .with(|completion| completion.reveal_policy(binding, &scope, &inventory, intent))
        })
    }

    pub(super) fn completion_rows(&self) -> Vec<Intent> {
        self.completion.with(Completion::rows)
    }

    pub(super) fn completion_selected(&self, intent: &Intent) -> bool {
        self.completion
            .with(|completion| completion.selected(intent))
    }

    pub(super) fn completion_accept_disabled(&self) -> bool {
        self.completion.with(Completion::is_blocked)
    }

    pub(super) fn completion_status(&self) -> String {
        self.completion.with(|completion| completion.status.clone())
    }

    pub(super) fn completion_retry_scope(&self) -> Option<Scope> {
        self.completion.with(Completion::retry_scope)
    }

    pub(super) fn retry_command_discovery(&self, scope: &Scope) {
        self.sync_completion();
        let mut completion = self.completion.get_untracked();
        if !completion.retry_matches(scope) {
            return;
        }
        if let Some((request, intent)) = completion.discovery()
            && let Some(connection) = &self.connection
        {
            completion.retry = false;
            completion.refusal = None;
            if let Err(error) = connection.discover_commands(request, intent) {
                completion.refuse_admission(error);
            }
        }
        self.completion.set(completion);
    }

    pub(super) fn completion_key(&self, event: &crate::nsh::ui::native_editor::CompletionEvent) {
        batch(|| {
            self.sync_completion();
            let mut completion = self.completion.get_untracked();
            let insertion = if self.completion_policy().as_ref() == Some(&event.policy) {
                completion.key(event)
            } else {
                None
            };
            self.completion.set(completion);
            if let Some(insertion) = insertion {
                self.insert_completion(insertion);
            }
        });
    }

    pub(super) fn accept_completion(&self, intent: &Intent) {
        batch(|| {
            self.sync_completion();
            let mut completion = self.completion.get_untracked();
            let insertion = completion.accept(intent);
            self.completion.set(completion);
            if let Some(insertion) = insertion {
                self.insert_completion(insertion);
            }
        });
    }

    fn insert_completion(&self, insertion: Insertion) {
        let result = self.binding.with_untracked(|binding| {
            let mut next = binding.clone();
            let result = propose_insertion(
                &mut next,
                &insertion,
                &self.edits.get_untracked(),
                &self.binding_acks.get_untracked(),
            );
            (next, result)
        });
        let (next, result) = result;
        match result {
            Ok(Some(id)) => {
                self.completion.update(|completion| {
                    if let Some(insert) = &mut completion.insertion {
                        insert.proposal = Some(id);
                    }
                });
                if let Some(row) = self.current.get_untracked() {
                    self.editor_rows.update(|rows| {
                        rows.push((id, row));
                        if rows.len() > 32 {
                            rows.remove(0);
                        }
                    });
                }
                self.native_request.set(next.output.clone());
                self.binding.set(next);
            }
            result => {
                self.completion
                    .update(|completion| completion.insertion = None);
                if let Err(error) = result {
                    self.model.update(|model| model.error = Some(error));
                }
            }
        }
    }

    fn handoff_pending(&self) -> bool {
        handoff_pending(
            &self.binding.get(),
            self.desired_source().as_ref(),
            &self.completion.get(),
            &self.edits.get(),
            &self.binding_acks.get(),
        )
    }

    pub(crate) fn stop_disabled(&self) -> bool {
        self.composing.get()
            || self.handoff_pending()
            || self.awaiting_stop.get().is_some()
            || self.current.get().is_none_or(|row| !row.stop.enabled)
    }

    pub(crate) fn stop_active_work(&self) {
        if self.stop_disabled() {
            return;
        }
        let Some(connection) = &self.connection else {
            return;
        };
        let Some(target) = self.current.get().and_then(|row| row.stop.target) else {
            return;
        };
        let submission = self.stop_sequence.get_untracked() + 1;
        match connection.stop_work(
            self.model.with(|model| model.request),
            StopIntent { submission, target },
        ) {
            Ok(()) => {
                self.stop_sequence.set(submission);
                self.awaiting_stop.set(Some(submission));
            }
            Err(error) => self.model.update(|model| model.error = Some(error)),
        }
    }

    pub(crate) fn attachment_remove_disabled(&self) -> bool {
        self.permission_source()
            .is_none_or(|proposal| !proposal.request.editable)
            || self
                .current
                .get()
                .is_none_or(|row| !row.composer.removable || !row.composer.editable)
    }

    pub(crate) fn remove_attachment(
        &self,
        source: &Proposal,
        intent: RemoveAttachment,
    ) -> Result<(), String> {
        if self.attachment_remove_disabled()
            || self.permission_source().as_ref() != Some(source)
            || source.source.key.as_ref() != Some(&intent.key)
            || source.source.slot != intent.slot
            || source.source.binding != intent.binding
            || source.source.restoration != intent.restoration
            || self.current.get().is_none_or(|row| {
                !row.composer
                    .attachments
                    .iter()
                    .any(|attachment| attachment.occurrence == intent.occurrence)
            })
        {
            return Err(
                "Attachment source changed or is not editable. Review the current draft.".into(),
            );
        }
        self.connection
            .as_ref()
            .ok_or_else(|| "Attachment removal is unavailable while disconnected.".to_owned())?
            .remove_attachment(intent)
    }

    pub(crate) fn send_disabled(&self) -> bool {
        send_gate(
            self.handoff_pending(),
            self.composing.get(),
            self.awaiting_submission.get().is_some(),
            self.current.get().is_some_and(|row| row.composer.sendable),
        )
    }

    pub(crate) fn send(&self) {
        if self.send_disabled() {
            return;
        }
        let (Some(connection), Some(row), Some(service)) = (
            &self.connection,
            self.current.get(),
            self.model.with(|model| model.service.clone()),
        ) else {
            return;
        };
        let Some(mode) = row.composer.mode else {
            return;
        };
        let submission = self.submission_sequence.get_untracked() + 1;
        let key = row.key.clone();
        let intent = SendIntent {
            submission,
            key: key.clone(),
            service,
            generation: row.generation,
            incarnation: row.incarnation,
            slot: row.composer.slot,
            mode,
            text: row.composer.text,
            images: row.composer.images,
            occurrences: row
                .composer
                .attachments
                .iter()
                .map(|image| image.occurrence)
                .collect(),
            binding: row.composer.binding,
            restoration: row.composer.restoration,
            durable_revision: row
                .composer
                .durable_revision
                .expect("sendable durable draft"),
        };
        match connection.send(self.model.with(|model| model.request), intent) {
            Ok(()) => {
                self.submission_sequence.set(submission);
                self.awaiting_submission.set(Some((key, submission)));
            }
            Err(error) => self.model.update(|model| model.error = Some(error)),
        }
    }
}

/// Submit just the FIFO head. A version is admission, never application proof.
pub(super) fn submit_first_edit(
    edits: &mut [LocalEdit],
    completion: &mut Completion,
    submit: impl FnOnce(SessionKey, DraftMode, u64, u64, String) -> Result<u64, String>,
) -> Result<(), String> {
    if let Some(edit) = edits.first_mut().filter(|edit| edit.version == 0) {
        edit.submit(submit)?;
    }
    if let Some(insert) = &mut completion.insertion
        && let Some(edit) = edits
            .iter()
            .find(|edit| edit.pinned_completion && edit.source == insert.scope.source)
    {
        insert.version = edit.version;
    }
    Ok(())
}

pub(super) fn confirm_local_edits(
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<EditAck>,
    model: &Model,
    completion: &mut Completion,
) {
    retire_applied_edits(edits, acks, model);
    settle_completion(completion, edits);
}

pub(super) fn admit_binding_acks(
    acks: &mut Vec<Proposal>,
    edits: &[LocalEdit],
    mut admit: impl FnMut(&Proposal) -> Result<(), String>,
) -> Result<(), String> {
    if !edits.is_empty() {
        return Ok(());
    }
    while let Some(proof) = acks.first() {
        admit(proof)?;
        acks.remove(0);
    }
    Ok(())
}

pub(super) fn send_gate(handoff: bool, composing: bool, awaiting: bool, sendable: bool) -> bool {
    handoff || composing || awaiting || !sendable
}

pub(super) fn coordination_pending(
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> bool {
    completion.insertion.is_some() || !edits.is_empty() || !acks.is_empty()
}

pub(super) fn handoff_pending(
    binding: &Binding,
    desired: Option<&Source>,
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> bool {
    coordination_pending(completion, edits, acks)
        || desired.is_none_or(|source| !binding.ready(source))
}

pub(super) fn propose_ordinary(
    binding: &mut Binding,
    mut proposal: Proposal,
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> Result<(), String> {
    proposal.request.selection = None;
    proposal.request.completion_precondition = None;
    binding.propose(proposal, coordination_pending(completion, edits, acks))
}

pub(super) fn propose_insertion(
    binding: &mut Binding,
    insertion: &Insertion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> Result<Option<u64>, String> {
    let mut request = binding.output.clone();
    request.text = insertion.text.clone();
    request.selection = Some(insertion.selection);
    binding.propose_completion(
        Proposal {
            request,
            source: insertion.scope.source.clone(),
            authority_request: insertion.scope.request,
            observed_context: None,
            predecessor: None,
        },
        &(
            insertion.scope.source.clone(),
            insertion.scope.snapshot.clone(),
            insertion.scope.adopted,
        ),
        !edits.is_empty() || !acks.is_empty(),
    )
}

/// The event coordinator used by the mounted callback; captures real edits and
/// exact Adopted proofs before any worker admission can retire their custody.
pub(super) fn coordinate_native_event(
    binding: &mut Binding,
    event: &EditorEvent,
    completion: &mut Completion,
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<Proposal>,
) -> Effects {
    let (effects, edit) = capture_native_event(binding, event);
    if let Some(completed) = completion_adoption(completion, &effects) {
        completion.adopted_scope(
            completed.source.clone(),
            event.current.clone(),
            event.request_id.expect("correlated adoption"),
        );
        enqueue_local_edit(edits, completed);
    }
    if event.kind == crate::nsh::ui::native_editor::EventKind::Rejected
        && completion
            .insertion
            .as_ref()
            .is_some_and(|insert| insert.proposal == event.request_id)
    {
        if let Some(id) = event.request_id {
            binding.retire_completion(id);
        }
        completion.insertion = None;
    }
    if let Some(edit) = edit {
        enqueue_local_edit(edits, edit);
    }
    if let Some(proposal) = &effects.adopted
        && proposal.source.key.is_some()
    {
        acks.push(proposal.clone());
    }
    effects
}

/// The pinned edit can leave the queue only through exact EditAck/model proof.
/// Inactive A needs no selected/current A row to release the accepted handoff.
pub(super) fn settle_completion(completion: &mut Completion, edits: &[LocalEdit]) {
    if completion.insertion.as_ref().is_some_and(|insert| {
        insert.confirmed
            && insert.version != 0
            && !edits
                .iter()
                .any(|edit| edit.pinned_completion && edit.source == insert.scope.source)
    }) {
        completion.insertion = None;
    }
}

pub(super) fn enqueue_local_edit(edits: &mut Vec<LocalEdit>, captured: LocalEdit) {
    if !captured.pinned_completion
        && let Some(last) = edits.last_mut().filter(|edit| {
            !edit.pinned_completion && edit.version == 0 && edit.source == captured.source
        })
    {
        *last = captured;
    } else {
        edits.push(captured);
    }
}

/// Actual correlated adoption is the sole input-to-worker transition. Binding
/// already validates the entire proposal before exposing Effects::adopted.
pub(super) fn completion_adoption(
    completion: &mut Completion,
    effects: &Effects,
) -> Option<LocalEdit> {
    let insertion = completion.insertion.as_mut()?;
    let proposal = effects.adopted.as_ref()?;
    if insertion.confirmed
        || insertion.proposal != Some(proposal.request.request_id)
        || insertion.scope.source != proposal.source
    {
        return None;
    }
    insertion.confirmed = true;
    let mut edit = LocalEdit::capture(proposal.source.clone(), proposal.request.text.clone())?;
    edit.pinned_completion = true;
    Some(edit)
}

/// Retire only the exact edit the worker actually applied. An inactive owner
/// needs no current session row; a visible owner additionally waits for the
/// rebased model before removing the overlay. Unmatched/obsolete ACKs grant
/// nothing, and failed/mailbox-only edits have no success proof to consume.
pub(super) fn retire_applied_edits(
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<EditAck>,
    model: &Model,
) {
    acks.retain(|ack| {
        let Some(index) = edits.iter().position(|edit| {
            edit.version != 0
                && edit.version == ack.version
                && edit.key == ack.key
                && edit.slot == ack.slot
                && edit.binding == ack.binding
                && edit.restoration == ack.restoration
        }) else {
            return false;
        };
        if model
            .sessions
            .iter()
            .find(|row| row.key == ack.key)
            .is_some_and(|row| row.composer.edit_version < ack.version)
        {
            return true;
        }
        edits.remove(index);
        false
    });
}

/// Shared bridge-to-ViewState intent seam. Neither model selection nor service
/// observation participates in identifying a locally captured native edit.
pub(super) fn capture_native_event(
    binding: &mut Binding,
    event: &EditorEvent,
) -> (Effects, Option<LocalEdit>) {
    let mut effects = binding.receive(event);
    let edit = effects
        .edit
        .take()
        .and_then(|(source, text)| LocalEdit::capture(source, text));
    (effects, edit)
}

/// Retry only immutable Adopted proofs, after all captured edits have reached
/// the worker. Its business handler drains edits before applying Bound.
fn retry_binding_acks(
    connection: &Connection,
    acks: Signal<Vec<Proposal>>,
    edits: Signal<Vec<LocalEdit>>,
    model: Signal<Model>,
) {
    acks.update(|acks| {
        if let Err(error) = admit_binding_acks(acks, &edits.get_untracked(), |proof| {
            let Some(key) = proof.source.key.clone() else {
                return Ok(());
            };
            connection.acknowledge_binding(
                proof.authority_request,
                key,
                proof.source.binding,
                proof.source.restoration,
            )
        }) {
            model.update(|model| model.error = Some(error));
        }
    });
}

fn reconcile_selection(
    model: &Model,
    selected: Signal<Option<SessionKey>>,
    page: Signal<Page>,
    revision: Signal<u64>,
) {
    if selected.with(|key| {
        key.as_ref()
            .is_some_and(|key| !model.sessions.iter().any(|session| &session.key == key))
    }) {
        revision.update(|revision| *revision += 1);
        selected.set(None);
        if page.get_untracked() != Page::Editor {
            page.set(if model.selected.is_some() {
                Page::Sessions
            } else {
                Page::Workspaces
            });
        }
    }
}

// Both explicit navigation and receipt selection use the same hydration/focus
// entrance. A creation receipt never opens a runtime or sends editor contents.
fn select_session_with(
    selected: Signal<Option<SessionKey>>,
    page: Signal<Page>,
    composing: Signal<bool>,
    revision: Signal<u64>,
    key: SessionKey,
    focus: impl FnOnce(SessionKey) -> Result<(), String>,
) -> Result<(), String> {
    if composing.get() {
        return Ok(());
    }
    focus(key.clone())?;
    revision.update(|revision| *revision += 1);
    selected.set(Some(key));
    page.set(Page::Conversation);
    Ok(())
}
