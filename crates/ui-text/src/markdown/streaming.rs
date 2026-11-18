//! Section-owned retained preparation for one cumulative Markdown source.
//!
//! The Markdown AST and NSH document are still prepared from the full source on
//! every step. What is retained is the native conversion of closed top-level
//! blocks whose source prefix and AST are proven unchanged.
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
    sync::Arc,
};

use nsh_core::element::SharedString;

use super::{PreparedMarkdown, native};

/// Cumulative diagnostics for one section's retained preparation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamingStats {
    /// Full-source preparations performed lazily for rendered requests.
    pub preparations: u64,
    /// Closed top-level blocks whose native conversion was reused.
    pub reused_blocks: u64,
    /// Top-level native blocks that were prepared afresh for this source.
    pub prepared_blocks: u64,
    /// Retained payloads dropped because append stability could not be proven.
    pub invalidations: u64,
}

/// One immutable preparation request for an exact cumulative source. The
/// section owner keeps the latest request; old requests retain their own exact
/// source and prepared document.
pub struct StreamingMarkdown {
    source: SharedString,
    previous: Option<Arc<native::RetainedMarkdown>>,
    prepared: OnceCell<Arc<PreparedMarkdown>>,
    retained: OnceCell<Option<Arc<native::RetainedMarkdown>>>,
    stats: Rc<Cell<StreamingStats>>,
}

impl StreamingMarkdown {
    pub fn new(source: SharedString) -> Rc<Self> {
        Rc::new(Self {
            source,
            previous: None,
            prepared: OnceCell::new(),
            retained: OnceCell::new(),
            stats: Rc::new(Cell::new(StreamingStats::default())),
        })
    }

    /// Derive the next cumulative request. A non-append source is always
    /// invalidated; append sources still re-prove grammar, definitions and
    /// footnotes during preparation before any block is reused.
    pub fn update(&self, source: SharedString) -> Rc<Self> {
        let appended =
            source.len() >= self.source.len() && source.as_str().starts_with(self.source.as_str());
        let retained = self.retained.get().and_then(Option::as_ref).cloned();
        let previous = match (&retained, appended) {
            (Some(retained), true) => Some(retained.clone()),
            (Some(_), false) => {
                let mut stats = self.stats.get();
                stats.invalidations += 1;
                self.stats.set(stats);
                None
            }
            (None, _) => None,
        };
        Rc::new(Self {
            source,
            previous,
            prepared: OnceCell::new(),
            retained: OnceCell::new(),
            stats: self.stats.clone(),
        })
    }

    pub fn source(&self) -> &SharedString {
        &self.source
    }

    /// Prepare lazily so plain/code sections never pay for a Markdown parse.
    pub fn prepared_markdown(&self) -> &PreparedMarkdown {
        self.prepared
            .get_or_init(|| {
                let (prepared, retained, report) =
                    native::prepare_streaming(self.source.clone(), self.previous.as_deref());
                let mut stats = self.stats.get();
                stats.preparations += 1;
                stats.reused_blocks += report.reused_blocks as u64;
                stats.prepared_blocks += report.prepared_blocks as u64;
                if report.invalidated {
                    stats.invalidations += 1;
                }
                self.stats.set(stats);
                // Store outside `debug_assert!`: release builds must retain too.
                let retained = self.retained.set(retained.map(Arc::new));
                debug_assert!(
                    retained.is_ok(),
                    "streaming preparation stores its retention once"
                );
                Arc::new(prepared)
            })
            .as_ref()
    }

    pub fn stats(&self) -> StreamingStats {
        self.stats.get()
    }
}

#[cfg(test)]
mod tests;
