//! Retained cumulative source and exact document-definition freshness.
use gpui_kit::SharedString;

use super::{Definitions, document_plan};

pub(super) struct DocumentUpdates {
    source: SharedString,
    pub(super) definitions: Definitions,
    pub(super) definition_revision: u64,
    /// Contiguous top-level block ranges rendered as separate chunk views.
    pub(super) chunks: Vec<std::ops::Range<usize>>,
    #[cfg(test)]
    pub(super) definition_parses: usize,
    #[cfg(test)]
    pub(super) source_updates: usize,
}

pub(super) struct Update {
    pub(super) compared: bool,
    pub(super) changed: bool,
}

impl DocumentUpdates {
    pub(super) fn new(source: SharedString) -> Self {
        let (definitions, chunks) = document_plan(&source);
        let definitions = std::sync::Arc::new(std::sync::Mutex::new(definitions));
        Self {
            definitions,
            source,
            definition_revision: 0,
            chunks,
            #[cfg(test)]
            definition_parses: 1,
            #[cfg(test)]
            source_updates: 0,
        }
    }

    pub(super) fn update(&mut self, source: SharedString) -> Update {
        let compared = self.source.as_ptr() != source.as_ptr() || self.source.len() != source.len();
        let changed = compared && self.source != source;
        if changed {
            let (next, chunks) = document_plan(&source);
            self.chunks = chunks;
            let mut current = self.definitions.lock().expect("document definitions lock");
            if *current != next {
                *current = next;
                self.definition_revision = self.definition_revision.wrapping_add(1);
            }
            #[cfg(test)]
            {
                self.definition_parses += 1;
                self.source_updates += 1;
            }
        }
        // Adopt equal bytes in a new allocation so later frames skip scanning.
        self.source = source;
        Update { compared, changed }
    }
}

#[cfg(test)]
#[path = "updates/tests.rs"]
mod tests;

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    view: gpui_kit::EntityId,
    source: usize,
    definitions: usize,
    definition_revision: u64,
    definition_parses: usize,
    source_updates: usize,
    parser_visits: usize,
}

#[cfg(test)]
static OBSERVATIONS: std::sync::Mutex<std::collections::BTreeMap<String, Observation>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
static PARSER_VISITS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
pub(super) fn record_parse(id: &str) {
    *PARSER_VISITS
        .lock()
        .unwrap()
        .entry(id.to_owned())
        .or_default() += 1;
}

#[cfg(test)]
pub(super) fn record(id: &str, updates: &DocumentUpdates, view: gpui_kit::EntityId) {
    OBSERVATIONS.lock().unwrap().insert(
        id.to_owned(),
        Observation {
            view,
            source: updates.source.as_ptr() as usize,
            definitions: std::sync::Arc::as_ptr(&updates.definitions) as usize,
            definition_revision: updates.definition_revision,
            definition_parses: updates.definition_parses,
            source_updates: updates.source_updates,
            parser_visits: PARSER_VISITS
                .lock()
                .unwrap()
                .get(id)
                .copied()
                .unwrap_or_default(),
        },
    );
}
