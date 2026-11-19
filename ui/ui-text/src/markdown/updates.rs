//! Retained cumulative source and exact document-definition freshness.
use nsh_core::element::SharedString;
use octarium_sync::PoisonExt;

use super::{Definitions, document_plan};

pub struct DocumentUpdates {
    source: SharedString,
    pub(super) definitions: Definitions,
    pub definition_revision: u64,
    /// Contiguous top-level source ranges; native NSH owns mounted layout.
    pub chunks: Vec<std::ops::Range<usize>>,
    #[cfg(test)]
    pub definition_parses: usize,
    #[cfg(test)]
    pub source_updates: usize,
}

pub struct Update {
    pub compared: bool,
    pub changed: bool,
}

impl DocumentUpdates {
    /// Prepare a source fragment with this document's complete definitions.
    pub fn fragment_with_definitions(&self, source: &str) -> String {
        super::fragment_with_definitions(source, &self.definitions)
    }

    pub fn source(&self) -> &SharedString {
        &self.source
    }

    pub fn new(source: SharedString) -> Self {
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

    pub fn update(&mut self, source: SharedString) -> Update {
        let compared = self.source.as_ptr() != source.as_ptr() || self.source.len() != source.len();
        let changed = compared && self.source != source;
        if changed {
            let (next, chunks) = document_plan(&source);
            self.chunks = chunks;
            let mut current = self.definitions.lock_or_recover();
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
