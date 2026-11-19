//! Source, grammar and revision identity, the fences that reject stale results,
//! the accepted values a binding returns, and the one retained-update slot.
use std::{
    fmt,
    ops::Range,
    sync::{Arc, Condvar, Mutex},
};

use super::admission::SourceTicket;
use crate::parsing::{ScopeDocument, ScopeRun};

/// Canonical identity of the source a binding parses. Files owns admission and
/// supplies it; the adapter only fences publications with it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceKey(Arc<str>);

impl SourceKey {
    pub fn new(key: impl Into<Arc<str>>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The accepted grammar allocation and its revision. The address is an
/// observation of the live `Arc<SyntaxSet>`, never a persisted ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxGeneration {
    pub revision: u64,
    pub allocation: usize,
}

/// Exactly what an accepted or failed parse was produced for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptanceContext {
    /// Binding incarnation; never reused.
    pub binding: u64,
    pub key: SourceKey,
    pub language: String,
    pub edit_revision: u64,
    pub syntax: SyntaxGeneration,
}

/// Why a retained update may not be adopted or painted now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaleAcceptance {
    Closed,
    ForeignBinding {
        expected: u64,
        found: u64,
    },
    ForeignSource {
        expected: SourceKey,
        found: SourceKey,
    },
    ForeignLanguage {
        expected: String,
        found: String,
    },
    Superseded {
        accepted: u64,
        current: u64,
    },
    ReplacedSyntax {
        accepted: SyntaxGeneration,
        current: SyntaxGeneration,
    },
    /// A real scopes/failure update was offered without a real accepted catalog.
    NoCatalog,
    /// A `WorkerLost` terminal named a revision this binding never admitted.
    NotAdmitted {
        revision: u64,
    },
}

impl fmt::Display for StaleAcceptance {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "syntax binding is closed"),
            Self::ForeignBinding { expected, found } => {
                write!(
                    formatter,
                    "accepted update belongs to binding {found}, not {expected}"
                )
            }
            Self::ForeignSource { expected, found } => write!(
                formatter,
                "accepted update is for source '{}', not '{}'",
                found.as_str(),
                expected.as_str()
            ),
            Self::ForeignLanguage { expected, found } => write!(
                formatter,
                "accepted update is for language '{found}', not '{expected}'"
            ),
            Self::Superseded { accepted, current } => write!(
                formatter,
                "accepted update is for edit revision {accepted}; the newest attempted revision is {current}"
            ),
            Self::ReplacedSyntax { accepted, current } => write!(
                formatter,
                "accepted update is for grammar revision {} (allocation {}); the accepted revision is {} (allocation {})",
                accepted.revision, accepted.allocation, current.revision, current.allocation
            ),
            Self::NoCatalog => write!(
                formatter,
                "a real parse result cannot be validated without an accepted catalog"
            ),
            Self::NotAdmitted { revision } => write!(
                formatter,
                "worker-lost terminal names edit revision {revision}, which this binding never admitted"
            ),
        }
    }
}

/// The accepted parse result for exactly one submitted edit revision. The
/// source lease keeps that generation counted for as long as any consumer holds
/// this value or the worker keeps the update.
#[derive(Clone)]
pub struct AcceptedHighlight {
    pub(super) context: AcceptanceContext,
    pub(super) document: Arc<ScopeDocument>,
    #[expect(
        dead_code,
        reason = "held for its Drop: keeps the source generation counted"
    )]
    pub(super) source: SourceTicket,
}

impl AcceptedHighlight {
    pub fn context(&self) -> &AcceptanceContext {
        &self.context
    }

    pub fn key(&self) -> &SourceKey {
        &self.context.key
    }

    pub fn language(&self) -> &str {
        &self.context.language
    }

    pub fn edit_revision(&self) -> u64 {
        self.context.edit_revision
    }

    /// The accepted grammar revision that produced these scopes.
    pub fn syntax_revision(&self) -> u64 {
        self.context.syntax.revision
    }

    /// A borrowed view of the accepted scopes for exactly the submitted source.
    /// The view cannot outlive this highlight, so the source lease travels with
    /// every accepted clone; only the values [`ScopeView::runs`] returns are the
    /// caller's own output allocation.
    pub fn scopes(&self) -> ScopeView<'_> {
        ScopeView {
            document: &self.document,
        }
    }

    /// Why the last parse reused or re-parsed lines, for bounded diagnostics.
    pub fn parsed_lines(&self) -> usize {
        self.document.parsed_lines
    }

    pub fn reused_lines(&self) -> usize {
        self.document.reused_lines
    }
}

/// Borrowed access to accepted scopes. It never exposes the internal
/// `ScopeDocument`/`SourceText`, so no caller can keep document storage after the
/// accepted highlight (and its source lease) is dropped; the derived vector from
/// [`Self::runs`] is the caller's own output.
pub struct ScopeView<'a> {
    document: &'a ScopeDocument,
}

impl ScopeView<'_> {
    pub fn source_str(&self) -> &str {
        self.document.source.as_str()
    }

    pub fn len(&self) -> usize {
        self.document.source.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn line_count(&self) -> usize {
        self.document.starts.len()
    }

    /// LF-based UTF-8 line starts of the accepted source, borrowed for the life
    /// of this view.
    pub fn line_starts(&self) -> &[usize] {
        &self.document.starts
    }

    /// Scope runs clipped to `range`; the returned vector is the caller's own
    /// output, not additional retained service state.
    pub fn runs(&self, range: Range<usize>) -> Vec<ScopeRun> {
        self.document.runs(&range)
    }
}

/// A parse failure for exactly one attempted revision. The binding stays usable
/// and the next submission is a fresh revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseFailure {
    pub context: AcceptanceContext,
    pub error: String,
}

/// What a binding holds for its owner.
#[derive(Clone)]
pub enum ParseUpdate {
    Accepted(AcceptedHighlight),
    Failed(ParseFailure),
    /// The worker stopped after this revision was admitted and before any result
    /// for it was published. Retained once; not a fabricated parse result and
    /// never carrying an accepted grammar generation.
    WorkerLost(WorkerLost),
}

impl ParseUpdate {
    pub fn edit_revision(&self) -> u64 {
        match self {
            Self::Accepted(accepted) => accepted.context.edit_revision,
            Self::Failed(failure) => failure.context.edit_revision,
            Self::WorkerLost(lost) => lost.edit_revision,
        }
    }

    /// The accepted grammar generation of a real parse result; `None` for the
    /// worker-lost terminal state.
    pub fn syntax(&self) -> Option<SyntaxGeneration> {
        match self {
            Self::Accepted(accepted) => Some(accepted.context.syntax),
            Self::Failed(failure) => Some(failure.context.syntax),
            Self::WorkerLost(_) => None,
        }
    }
}

/// The terminal state of an admitted revision whose worker disappeared before
/// publishing any result. It names the exact binding/source/revision but carries
/// no grammar acceptance: the text has no current scopes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerLost {
    pub binding: u64,
    pub key: SourceKey,
    pub language: String,
    pub edit_revision: u64,
}

/// A validated update: adopting the scopes or clearing them is this consumer's
/// choice, but the fences above already held.
#[derive(Clone)]
pub enum AcceptedUpdate {
    Scopes(AcceptedHighlight),
    Failed(ParseFailure),
    WorkerLost(WorkerLost),
}

pub(super) type Slot = Arc<(Mutex<Option<ParseUpdate>>, Condvar)>;

/// The worker's one retained update, shared with the foreground binding.
pub(super) fn publish(slot: &Slot, update: ParseUpdate) {
    let (lock, ready) = &**slot;
    *lock.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(update);
    ready.notify_all();
}
