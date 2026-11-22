//! NSH editor highlighter over the worker-owned syntax binding.
//!
//! NSH's editor asks a registered [`EditorHighlighter`] for line tokens off the
//! engine thread. This adapter submits the editor's exact text to a
//! [`SyntaxBinding`] and reports accepted scopes as NSH token kinds; it never
//! parses, builds resources or paints on the engine thread. NSH colors token
//! kinds itself, so the accepted theme resources drive
//! [`SyntaxBinding::paint`] for previews, not this palette.
//!
//! All "no current scopes" states (no binding, missing resources, permanent
//! admission failure, parse failure) share one clear-token state machine: the
//! adapter replaces exactly the range it claims current with NSH's real
//! `EditorTokens::line(line, [])` protocol, honours one deadline for the whole
//! call with at least one line of progress, and only then reports the range
//! current. A new edit, grammar generation or mode changes the emission identity
//! first, so previously sent tokens are re-sent from the invalidated point
//! instead of being relabelled as current.

use std::{
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use nsh_base::editor::{
    EditorHighlighter, EditorText, EditorTextEdit, EditorToken, EditorTokens, register_highlighter,
};

use crate::{
    parsing::SourceText,
    service::{
        AcceptedUpdate, CatalogRead, CatalogSnapshot, ScopeView, SourceKey, SyntaxAdmissionError,
        SyntaxBinding, SyntaxGeneration, SyntaxService,
    },
};

/// Registers the accepted grammar set as the highlighter of every language NSH
/// already knows by name. Call it in the engine (the UI root's setup) and pass
/// the returned generation back as `registered` next time: only a changed
/// grammar generation re-registers, so a theme/diagnostics-only adoption never
/// resets NSH's live highlighters. A name the engine does not know never applies,
/// and Plain Text keeps the engine's own color.
pub fn register(
    service: &SyntaxService,
    catalog: &CatalogSnapshot,
    registered: Option<SyntaxGeneration>,
) -> SyntaxGeneration {
    let generation = catalog.generation();
    if registered == Some(generation) {
        return generation;
    }
    for language in catalog.languages() {
        if language.id == "text.plain" {
            continue;
        }
        let service = service.clone();
        let language_id = language.id.clone();
        register_highlighter(&language.name, move || {
            Box::new(Highlighter::start(&service, language_id.clone()))
        });
    }
    generation
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenMode {
    Scopes,
    Plain,
}

/// The identity of the tokens (or explicit empty tokens) NSH currently holds:
/// edit revision, grammar generation and mode. Any change invalidates the
/// previously sent range.
type Emission = (u64, Option<SyntaxGeneration>, TokenMode);

/// One editor text's highlighter. Created by the registered factory; the binding
/// is admitted from the engine thread and all parsing happens on the worker.
struct Highlighter {
    service: SyntaxService,
    binding: Option<SyntaxBinding>,
    /// Newest admitted edit revision; 0 while no submission is current.
    revision: u64,
    dirty: bool,
    /// The exact text whose admission was rejected, retried without copying it
    /// again.
    retry: Option<SourceText>,
    /// Lines already sent under `emitted_for`, starting at 0.
    emitted: usize,
    emitted_for: Option<Emission>,
    /// A permanent admission/resource failure: the text stays plain until the
    /// next edit instead of retrying forever.
    plain: bool,
}

impl Highlighter {
    fn start(service: &SyntaxService, language: String) -> Self {
        // The editor highlighter has no file identity: Files owns canonical
        // identity, so this key only names the leaf in worker diagnostics.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let key = SourceKey::new(format!(
            "nsh-editor:{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self {
            service: service.clone(),
            binding: service.open(key, language).ok(),
            revision: 0,
            dirty: true,
            retry: None,
            emitted: 0,
            emitted_for: None,
            plain: false,
        }
    }

    fn binding_id(&self) -> u64 {
        self.binding.as_ref().map_or(0, SyntaxBinding::id)
    }

    /// Identity change first: resend from the invalidated point, never relabel
    /// already sent tokens as the new edit/grammar/mode.
    fn adopt(&mut self, identity: Emission) {
        if self.emitted_for != Some(identity) {
            self.emitted = 0;
            self.emitted_for = Some(identity);
        }
    }

    /// Replaces the requested range with explicit empty tokens, one line per
    /// iteration, at least one step per call, bounded by `deadline`.
    fn clear(
        &mut self,
        text: &EditorText,
        last_line: usize,
        tokens: &mut EditorTokens,
        deadline: Instant,
    ) -> bool {
        let lines = text.rope().len_lines();
        if lines == 0 {
            return true;
        }
        let last = last_line.min(lines - 1);
        loop {
            if self.emitted > last {
                return true;
            }
            tokens.line(self.emitted, []);
            self.emitted += 1;
            if self.emitted > last {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
        }
    }

    /// Sends accepted scope tokens for the requested range, one line per
    /// iteration, at least one step per call, bounded by `deadline`.
    fn emit(
        &mut self,
        document: &ScopeView<'_>,
        last_line: usize,
        tokens: &mut EditorTokens,
        deadline: Instant,
    ) -> bool {
        let lines = document.line_count();
        if lines == 0 {
            return true;
        }
        let last = last_line.min(lines - 1);
        loop {
            if self.emitted > last {
                return true;
            }
            tokens.line(self.emitted, line_tokens(document, self.emitted));
            self.emitted += 1;
            if self.emitted > last {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
        }
    }

    /// The single plain/current path used by every non-scope fallback.
    fn plain_range(
        &mut self,
        text: &EditorText,
        last_line: usize,
        tokens: &mut EditorTokens,
        deadline: Instant,
    ) -> bool {
        let identity = (self.revision, None, TokenMode::Plain);
        self.adopt(identity);
        self.clear(text, last_line, tokens, deadline)
    }

    fn unavailable(
        &mut self,
        text: &EditorText,
        last_line: usize,
        tokens: &mut EditorTokens,
        deadline: Instant,
        error: String,
    ) -> bool {
        if !self.plain {
            self.plain = true;
            self.dirty = false;
            self.retry = None;
            self.service
                .note_admission_failure(self.binding_id(), error);
        }
        self.plain_range(text, last_line, tokens, deadline)
    }
}

impl EditorHighlighter for Highlighter {
    fn edited(&mut self, _edit: &EditorTextEdit) {
        // The adapter reads the whole text snapshot when it next highlights, so
        // it needs no line arithmetic from the edit. Revoke the previous intent
        // immediately: no accepted result for the old text may survive an edit,
        // even if the next submission is rejected.
        self.dirty = true;
        self.revision = 0;
        self.retry = None;
        self.emitted = 0;
        self.emitted_for = None;
        self.plain = false;
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        // One deadline for the whole call: wait, emission and clearing share it.
        let deadline = Instant::now() + budget;

        if self.binding.is_none() {
            return self.unavailable(
                text,
                last_line,
                tokens,
                deadline,
                "the syntax worker did not admit this editor binding".into(),
            );
        }
        if self.plain {
            return self.plain_range(text, last_line, tokens, deadline);
        }
        if self.dirty {
            let binding_id = self.binding_id();
            let source = self
                .retry
                .take()
                .unwrap_or_else(|| SourceText::from(text.rope().to_string()));
            let Some(binding) = self.binding.as_mut() else {
                return true;
            };
            match binding.submit(source.clone()) {
                Ok(revision) => {
                    self.revision = revision;
                    self.dirty = false;
                    self.emitted = 0;
                    self.emitted_for = None;
                }
                Err(SyntaxAdmissionError::Backpressured(error)) => {
                    // Transient: keep the exact text and retry with the next
                    // revision. The old tokens are left as stale, never claimed
                    // current for the new text.
                    self.service.note_admission_failure(binding_id, error);
                    self.retry = Some(source);
                    return false;
                }
                Err(error) => {
                    // Permanent: only the shared clear state may claim current.
                    self.plain = true;
                    self.dirty = false;
                    self.retry = None;
                    self.revision = 0;
                    self.service
                        .note_admission_failure(binding_id, error.to_string());
                    return self.plain_range(text, last_line, tokens, deadline);
                }
            }
        }
        if self.revision == 0 {
            return self.plain_range(text, last_line, tokens, deadline);
        }
        let catalog = match self.service.catalog_state() {
            CatalogRead::Ready(catalog) => catalog,
            // A busy or not-yet-published catalog is transient: keep the request
            // pending and do not claim the range current, so NSH keeps asking.
            CatalogRead::Pending => return false,
            CatalogRead::Unavailable => {
                if !self.plain {
                    self.plain = true;
                    self.dirty = false;
                    self.retry = None;
                    let reason = if self.service.worker_alive() {
                        "syntax resources are unavailable".to_owned()
                    } else {
                        "syntax worker stopped before resources were published".to_owned()
                    };
                    self.service
                        .note_admission_failure(self.binding_id(), reason);
                }
                return self.plain_range(text, last_line, tokens, deadline);
            }
        };
        let expected = Some(catalog.generation());
        let remaining = deadline.saturating_duration_since(Instant::now());
        let Some(binding) = self.binding.as_ref() else {
            return true;
        };
        // Generation-aware terminal: a real old-generation result is never
        // returned as current, and a dead worker ends the wait for the generation
        // the caller actually needs.
        let Some(update) = binding.wait_current(self.revision, expected, remaining) else {
            // Not ready within this call's budget: keep the old tokens as stale
            // (not current) and let the pipeline ask again.
            return false;
        };
        // Edit, replacement, language and grammar-adoption fences live in the
        // owner: NSH never receives scopes that are not current.
        match binding.accept(update, Some(&catalog)) {
            Ok(AcceptedUpdate::Scopes(accepted)) => {
                let identity = (
                    accepted.edit_revision(),
                    Some(accepted.context().syntax),
                    TokenMode::Scopes,
                );
                self.adopt(identity);
                self.emit(&accepted.scopes(), last_line, tokens, deadline)
            }
            Ok(AcceptedUpdate::Failed(failure)) => {
                let identity = (
                    failure.context.edit_revision,
                    Some(failure.context.syntax),
                    TokenMode::Plain,
                );
                self.adopt(identity);
                self.clear(text, last_line, tokens, deadline)
            }
            Ok(AcceptedUpdate::WorkerLost(lost)) => {
                // Terminal: the worker stopped after this revision was admitted
                // and no result for it was published. Never reported as success.
                if !self.plain {
                    self.plain = true;
                    self.service.note_admission_failure(
                        lost.binding,
                        format!(
                            "syntax worker stopped before edit revision {} was parsed",
                            lost.edit_revision
                        ),
                    );
                }
                self.revision = lost.edit_revision;
                self.dirty = false;
                self.retry = None;
                self.plain_range(text, last_line, tokens, deadline)
            }
            Err(_stale) => {
                // A stale expected/absent catalog is not a terminal: the slot keeps
                // its real result, so the next call re-reads the published catalog
                // and re-evaluates the required generation instead of going plain.
                false
            }
        }
    }

    fn frontier(&self) -> usize {
        if self.dirty {
            return 0;
        }
        let Some((revision, syntax, _mode)) = self.emitted_for else {
            return 0;
        };
        if revision != self.revision {
            return 0;
        }
        if let Some(generation) = syntax {
            match self.service.catalog_state() {
                CatalogRead::Ready(catalog) if catalog.generation() == generation => {}
                _ => return 0,
            }
        }
        self.emitted
    }
}

/// NSH token ranges within `line`, without its line break. The innermost scope
/// that names a token kind wins; runs that keep the text's own color are
/// omitted, as the trait expects.
fn line_tokens(document: &ScopeView<'_>, line: usize) -> Vec<(Range<usize>, EditorToken)> {
    let starts = document.line_starts();
    let start = starts[line];
    let end = starts.get(line + 1).copied().unwrap_or(document.len());
    let mut width = end - start;
    if width > 0 && document.source_str().as_bytes()[end - 1] == b'\n' {
        width -= 1;
    }
    document
        .runs(start..end)
        .into_iter()
        .filter_map(|run| {
            let token = run
                .scopes
                .iter()
                .rev()
                .find_map(|scope| EditorToken::from_scope(&scope.to_string()))?;
            let range = run.range.start.saturating_sub(start)..(run.range.end - start).min(width);
            (range.start < range.end).then_some((range, token))
        })
        .collect()
}
