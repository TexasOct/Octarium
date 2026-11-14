//! Retained per-session transcript projection for parent sessions.
//!
//! One projector per observed session keeps the presentation and grouping
//! owners across snapshots; a changed service or opening incarnation gets a
//! fresh namespace, so its rows never inherit the old source's disclosures.
use std::{collections::HashMap, sync::Arc};

use octarium_api::{ServiceId, SessionKey, WorkspaceKey, snapshots::SessionSnapshot};

use crate::{
    domain::settings::locale::SupportedLocale,
    groups::ActivityGroups,
    input::TranscriptRead,
    locale::SessionLocale,
    presentation::Presentation,
    rows::{self, TranscriptRow},
};

struct Projector {
    scope: (ServiceId, Option<u64>),
    namespace: u64,
    presentation: Presentation,
    groups: ActivityGroups,
    locale: SessionLocale,
    rows: Arc<Vec<TranscriptRow>>,
    /// The retained rows were projected in a locale that has since changed.
    dirty: bool,
}

impl Projector {
    fn new(scope: (ServiceId, Option<u64>), locale: &SessionLocale) -> Self {
        Self {
            scope,
            namespace: rows::next_namespace(),
            presentation: Presentation::default(),
            groups: ActivityGroups::default(),
            locale: locale.clone(),
            rows: Arc::new(Vec::new()),
            dirty: false,
        }
    }
}

pub struct Transcripts {
    projectors: HashMap<SessionKey, Projector>,
    locale: SessionLocale,
}

impl Default for Transcripts {
    fn default() -> Self {
        Self {
            projectors: HashMap::new(),
            locale: SessionLocale::new(SupportedLocale::default()),
        }
    }
}

impl Transcripts {
    pub fn clear(&mut self) {
        self.projectors.clear();
    }

    pub fn remove(&mut self, key: &SessionKey) {
        self.projectors.remove(key);
    }

    /// Retained rows are projected strings, so a locale switch reprojects every
    /// reading instead of waiting for the next observation to rebuild it.
    pub fn set_locale(&mut self, locale: SupportedLocale) -> bool {
        if self.locale.locale() == locale {
            return false;
        }
        self.locale = SessionLocale::new(locale);
        for projector in self.projectors.values_mut() {
            projector.locale = SessionLocale::new(locale);
            projector.dirty = true;
        }
        true
    }

    /// An observation only proves absence inside its own workspace. Keep
    /// inactive workspaces' reading identities across ordinary navigation.
    pub fn retain_workspace(
        &mut self,
        workspace: &WorkspaceKey,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
    ) {
        self.projectors
            .retain(|key, _| &key.workspace != workspace || snapshots.contains_key(key));
    }

    pub fn project(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
    ) -> Arc<Vec<TranscriptRow>> {
        let scope = (
            service.clone(),
            snapshot.opening.as_ref().map(|opening| opening.incarnation),
        );
        let locale = self.locale.clone();
        let projector = self
            .projectors
            .entry(snapshot.key.clone())
            .or_insert_with(|| Projector::new(scope.clone(), &locale));
        if projector.scope != scope {
            *projector = Projector::new(scope, &locale);
        }
        let read = TranscriptRead::from_snapshot(snapshot);
        let observed = projector.presentation.update_read(read, |_, _| true);
        if observed || projector.dirty {
            // Use the original action-chain owner, not native-side adjacency
            // heuristics. The UI alone owns open state and measured geometry.
            projector.dirty = false;
            projector
                .groups
                .rebuild(&projector.presentation.rows, |_| false);
            projector.rows = Arc::new(rows::project(
                projector.namespace,
                &projector.groups,
                &projector.locale,
                snapshot.conversation.work_started_at,
            ));
        }
        projector.rows.clone()
    }
}
