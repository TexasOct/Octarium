//! Client-owned observation and presentation for the retained resource.
//! No reducer, transport, runtime scheduling or authoritative deadline lives here.

use std::{collections::HashSet, sync::Arc};

use octarium_api::{
    BackendError, ErrorCode,
    identity::{EditorTextVersion, EventCursor, RuntimeLease},
    snapshots::SessionSnapshot,
};
use octarium_domain::{ConversationDrafts, SessionSummary, session::DraftMode};

use super::{SessionsViewPolicy, TranscriptRead};

#[derive(Debug)]
struct HistoryPreview {
    request: octarium_api::RequestId,
    value: std::sync::Arc<octarium_api::history_preview::SessionHistoryPreview>,
}

#[derive(Debug)]
pub(crate) struct ClientPresentation {
    initial_summary: SessionSummary,
    snapshot: Option<Arc<SessionSnapshot>>,
    cursor: Option<EventCursor>,
    latest_generation: u64,
    editor_version: Option<EditorTextVersion>,
    // Outer Some means hydration is pending; inner Some is the newest
    // accepted editor intent, including an explicit empty-text clear.
    loading_editor: Option<Option<String>>,
    initial_ready: bool,
    drafts: ConversationDrafts,
    active: bool,
    composer_mode: DraftMode,
    expanded: HashSet<String>,
    view_policy: SessionsViewPolicy,
    preview: Option<Result<HistoryPreview, BackendError>>,
}

impl ClientPresentation {
    pub(crate) fn new(mut summary: SessionSummary, view_policy: SessionsViewPolicy) -> Self {
        summary.name = octarium_domain::session::catalog::explicit_name(summary.name.as_deref());
        summary.name_display = summary.name.as_deref().map(|name| {
            std::sync::Arc::from(octarium_domain::session::catalog::display_title(name))
        });
        Self {
            initial_summary: summary,
            snapshot: None,
            cursor: None,
            latest_generation: 0,
            editor_version: None,
            loading_editor: None,
            initial_ready: false,
            drafts: ConversationDrafts::default(),
            active: false,
            composer_mode: DraftMode::Steer,
            expanded: HashSet::new(),
            view_policy,
            preview: None,
        }
    }

    /// Validate every fallible fence before changing either observations or drafts.
    /// Retain the shared immutable version; local summary state never mutates it.
    pub(crate) fn adopt_typed_observation(
        &mut self,
        cursor: EventCursor,
        snapshot: impl Into<Arc<SessionSnapshot>>,
    ) -> Result<bool, BackendError> {
        let snapshot = snapshot.into();
        if self.is_read_only_history() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "history preview cannot adopt canonical observations",
            ));
        }
        cursor.service.validate_workspace(&snapshot.key.workspace)?;
        if let Some(previous) = &self.cursor {
            previous.service.validate_service(&cursor.service)?;
            if self
                .snapshot
                .as_ref()
                .is_some_and(|old| old.key != snapshot.key)
            {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "session observation scope changed",
                ));
            }
            if cursor.revision <= previous.revision {
                return Ok(false);
            }
        }
        let lease = snapshot.generation.map(|generation| RuntimeLease {
            service: cursor.service.clone(),
            session: snapshot.key.clone(),
            generation,
        });
        if let Some(confirmed) = &snapshot.settings.confirmed_lease {
            let current = lease.as_ref().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::StaleGeneration,
                    "confirmed selection has no observed runtime",
                )
            })?;
            confirmed.validate_current(current)?;
        }
        if let Some(editor) = &snapshot.editor_text {
            let current = lease.as_ref().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::StaleGeneration,
                    "editor observation has no observed runtime",
                )
            })?;
            editor.lease.validate_current(current)?;
        }
        if snapshot.key.session != self.initial_summary.id
            || snapshot.summary.id != self.initial_summary.id
            || snapshot.summary.workspace_root != self.initial_summary.workspace_root
        {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "observation changed retained session identity",
            ));
        }
        if snapshot
            .generation
            .is_some_and(|generation| generation == 0 || generation < self.latest_generation)
        {
            return Err(BackendError::new(
                ErrorCode::StaleGeneration,
                "observed generation regressed",
            ));
        }

        // A repeated observation cannot replace a later local edit. None does
        // not clear a draft or erase the consumed watermark; Some(empty) does.
        if let Some(editor) = snapshot.editor_text.as_ref().filter(|editor| {
            self.editor_version
                .is_none_or(|previous| editor.version.get() > previous.get())
        }) {
            self.drafts
                .set_draft(DraftMode::Prompt, editor.text.clone());
            if let Some(loading) = &mut self.loading_editor {
                *loading = Some(editor.text.clone());
            }
            self.editor_version = Some(editor.version);
        }
        self.initial_ready |= snapshot
            .opening
            .as_ref()
            .is_some_and(|opening| !opening.history_loading)
            && !snapshot.settings.catalog_loading;
        self.latest_generation = snapshot
            .generation
            .unwrap_or(self.latest_generation)
            .max(self.latest_generation);
        self.initial_summary = snapshot.summary.clone();
        self.initial_summary.runtime_state = snapshot.runtime.clone();
        if self.active {
            self.initial_summary.unread_activity = false;
        }
        self.snapshot = Some(snapshot);
        self.cursor = Some(cursor);
        Ok(true)
    }

    pub(crate) fn summary(&self) -> &SessionSummary {
        &self.initial_summary
    }

    pub(crate) fn snapshot(&self) -> Option<&SessionSnapshot> {
        self.snapshot.as_deref()
    }

    pub(crate) fn cursor(&self) -> Option<&EventCursor> {
        self.cursor.as_ref()
    }

    pub(crate) fn initial_ready(&self) -> bool {
        self.initial_ready
    }

    pub(crate) fn transcript_read(&self) -> Option<TranscriptRead<'_>> {
        if let Some(Ok(preview)) = &self.preview {
            return Some(TranscriptRead::from_preview(
                &preview.request,
                &preview.value,
            ));
        }
        self.snapshot.as_deref().map(TranscriptRead::from_snapshot)
    }

    /// Split immutable observations from the actual mutable disclosure owner.
    pub(crate) fn transcript_parts_mut(
        &mut self,
    ) -> Option<(TranscriptRead<'_>, &mut HashSet<String>)> {
        let read = if let Some(Ok(preview)) = &self.preview {
            TranscriptRead::from_preview(&preview.request, &preview.value)
        } else {
            TranscriptRead::from_snapshot(self.snapshot.as_ref()?)
        };
        Some((read, &mut self.expanded))
    }

    pub(crate) fn conversation(&self) -> Option<&octarium_domain::ConversationSnapshot> {
        if let Some(Ok(preview)) = &self.preview {
            return Some(&preview.value.conversation);
        }
        self.snapshot
            .as_ref()
            .map(|snapshot| &snapshot.conversation)
    }

    pub(crate) fn is_read_only_history(&self) -> bool {
        self.view_policy == SessionsViewPolicy::ReadOnlySavedHistory
    }

    pub(crate) fn drafts(&self) -> &ConversationDrafts {
        &self.drafts
    }

    pub(crate) fn drafts_mut(&mut self) -> &mut ConversationDrafts {
        &mut self.drafts
    }

    pub(crate) fn begin_draft_loading(&mut self) {
        self.loading_editor = Some(None);
    }

    pub(crate) fn hydrate_drafts(&mut self, drafts: ConversationDrafts) {
        self.drafts = drafts;
        if let Some(Some(text)) = self.loading_editor.take() {
            self.drafts.set_draft(DraftMode::Prompt, text);
        }
    }

    pub(crate) fn set_active(&mut self, active: bool) {
        self.active = active;
        if active {
            self.initial_summary.unread_activity = false;
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn set_composer_mode(&mut self, mode: DraftMode) {
        self.composer_mode = mode;
    }

    pub(crate) fn composer_mode(&self) -> DraftMode {
        self.composer_mode
    }

    pub(crate) fn set_expanded(&mut self, item: impl Into<String>, expanded: bool) {
        let item = item.into();
        if expanded {
            self.expanded.insert(item);
        } else {
            self.expanded.remove(&item);
        }
    }

    pub(crate) fn is_expanded(&self, item: &str) -> bool {
        self.expanded.contains(item)
    }
}
