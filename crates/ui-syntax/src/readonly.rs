//! Owner-scoped readonly highlighting. No resource discovery, source rewriting,
//! font changes or I/O: the application publishes its existing accepted registry.
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use gpui_kit::{App, Context, Global, HighlightStyle, SharedString, Task, rgba};
use syntect::{highlighting::Highlighter, parsing::SyntaxSet};

use crate::{
    ResourceRegistry,
    parsing::{self, ScopeDocument},
    registry::Snapshot,
};

/// Foreground-only UTF-8 byte ranges. An empty slice means literal foreground.
pub type ForegroundHighlights = Arc<[(Range<usize>, HighlightStyle)]>;

struct Resources {
    registry: ResourceRegistry,
    light: Option<String>,
    dark: Option<String>,
}
impl Global for Resources {}

/// Publish the existing application resource service, never create another one.
/// Call when startup resources or syntax-theme preferences are adopted. The
/// caller owns refreshing windows after resource/preference changes.
pub fn set_readonly_resources(
    registry: ResourceRegistry,
    light: Option<String>,
    dark: Option<String>,
    cx: &mut App,
) {
    if let Some(previous) = cx.try_global::<Resources>()
        && Arc::ptr_eq(&previous.registry.snapshot(), &registry.snapshot())
        && previous.light == light
        && previous.dark == dark
    {
        return;
    }
    cx.set_global(Resources {
        registry,
        light,
        dark,
    });
}

fn language(snapshot: &Snapshot, hint: Option<&str>) -> Option<String> {
    let hint = hint?.trim().to_ascii_lowercase();
    if hint.is_empty()
        || matches!(
            hint.as_str(),
            "text" | "txt" | "plain" | "plaintext" | "text.plain"
        )
    {
        return None;
    }
    let token = match hint.as_str() {
        "rs" => "rust",
        "js" => "javascript",
        "ts" => "typescript",
        "jsx" => return Some("source.jsx".into()),
        "sh" | "shell" | "shellscript" | "zsh" => "bash",
        "py" => "python",
        "yml" => "yaml",
        "md" => "markdown",
        "c" => "source.c",
        "c++" | "cpp" => "source.c++",
        "c#" | "csharp" => "source.cs",
        "objc" | "objectivec" => "source.objc",
        "objcpp" | "objectivec++" => "source.objc++",
        "docker" => "dockerfile",
        // Fenced snippets commonly omit <?php; files still use embedding.php.
        "php" => "source.php",
        _ => &hint,
    };
    snapshot
        .syntaxes
        .syntaxes()
        .iter()
        .rev()
        .find(|syntax| {
            syntax.scope.to_string().eq_ignore_ascii_case(token)
                || syntax.file_extensions.iter().any(|ext| ext == token)
        })
        .or_else(|| snapshot.syntaxes.find_syntax_by_token(token))
        .filter(|syntax| syntax.scope.to_string() != "text.plain")
        .map(|syntax| syntax.scope.to_string())
}

#[derive(Clone)]
struct ParseKey {
    source: SharedString,
    language: String,
    syntaxes: Arc<SyntaxSet>,
    revision: u64,
}
impl PartialEq for ParseKey {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
            && Arc::ptr_eq(&self.syntaxes, &other.syntaxes)
            && self.language == other.language
            && self.source == other.source
    }
}

// The parser owns no entity or Window. Only transferable scopes cross this
// channel; the foreground uses the existing editor adapter's nonblocking await.
type Reply = Result<Option<Arc<ScopeDocument>>, String>;
struct Job {
    key: ParseKey,
    snapshot: Arc<Snapshot>,
    generation: u64,
    current: Arc<AtomicU64>,
    reply: mpsc::Sender<Reply>,
}
fn worker() -> Option<mpsc::Sender<Job>> {
    let (sender, receiver) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("octarium-readonly-syntax".into())
        .spawn(move || {
            let mut previous = None;
            let mut syntaxes = None;
            while let Ok(job) = receiver.recv() {
                if syntaxes
                    .as_ref()
                    .is_none_or(|old| !Arc::ptr_eq(old, &job.key.syntaxes))
                {
                    previous = None;
                }
                syntaxes = Some(job.key.syntaxes.clone());
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    parsing::parse(
                        job.key.source.as_ref().into(),
                        job.key.language,
                        job.snapshot,
                        previous.clone(),
                        || job.current.load(Ordering::Acquire) == job.generation,
                    )
                }))
                .unwrap_or_else(|_| Err("Readonly syntax parser panicked".into()))
                .map(|parsed| {
                    parsed.map(|parsed| {
                        let display = parsed.display.clone();
                        previous = Some(parsed);
                        display
                    })
                });
                let _ = job.reply.send(result);
            }
        })
        .ok()?;
    Some(sender)
}

/// Retain per code leaf. The worker owns all non-Send parser checkpoints;
/// dropping this owner cancels parsing and the weak completion cannot revive it.
pub struct ReadonlySyntax {
    key: Option<ParseKey>,
    scopes: Option<Arc<ScopeDocument>>,
    palette: Option<Arc<syntect::highlighting::Theme>>,
    colors: ForegroundHighlights,
    generation: Arc<AtomicU64>,
    worker: Option<mpsc::Sender<Job>>,
    task: Option<Task<()>>,
    #[cfg(test)]
    requests: usize,
}
impl Default for ReadonlySyntax {
    fn default() -> Self {
        Self {
            key: None,
            scopes: None,
            palette: None,
            colors: Arc::from([]),
            generation: Arc::new(AtomicU64::new(0)),
            worker: None,
            task: None,
            #[cfg(test)]
            requests: 0,
        }
    }
}
impl Drop for ReadonlySyntax {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Release);
    }
}
impl ReadonlySyntax {
    /// Detect a readonly file's language from its lexical path and first line,
    /// using the application's accepted resources. The path grants no file I/O.
    pub fn highlight_file(
        &mut self,
        source: SharedString,
        path: &std::path::Path,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> ForegroundHighlights {
        let language = cx.try_global::<Resources>().map(|resources| {
            resources
                .registry
                .detect(path, source.lines().next().unwrap_or_default())
        });
        self.highlight(source, language.as_deref(), dark, cx)
    }

    /// Schedule only changed code/language/assets. Pending, unsupported or failed
    /// parses remain literal. Theme-only refresh reuses color-independent scopes.
    pub fn highlight(
        &mut self,
        source: SharedString,
        hint: Option<&str>,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> ForegroundHighlights {
        let Some(resources) = cx.try_global::<Resources>() else {
            return Arc::from([]);
        };
        let snapshot = resources.registry.snapshot();
        let Some(language) = language(&snapshot, hint) else {
            // Plain/unknown output owns no parse state. Releasing the sender ends
            // the worker thread and drops its per-line ParseState checkpoints; a
            // later language starts a fresh worker instead of retaining a dormant
            // parse for the lifetime of the leaf.
            let cleared = self.key.take().is_some();
            if cleared {
                self.generation.fetch_add(1, Ordering::Release);
                self.task = None;
                self.scopes = None;
                self.colors = Arc::from([]);
                self.palette = None;
            }
            self.worker = None;
            return Arc::from([]);
        };
        let selected = if dark {
            resources.dark.as_deref()
        } else {
            resources.light.as_deref()
        };
        let palette = snapshot.theme(dark, selected).0;
        let key = ParseKey {
            source,
            language,
            syntaxes: snapshot.syntaxes.clone(),
            revision: snapshot.syntax_revision,
        };
        if self.key.as_ref() != Some(&key) {
            self.generation.fetch_add(1, Ordering::Release);
            self.task = None;
            self.scopes = None;
            self.colors = Arc::from([]);
            self.palette = None;
            self.key = Some(key.clone());
            let sender = self.worker.get_or_insert_with(|| {
                worker().unwrap_or_else(|| {
                    // Disconnected channel caches the failure until inputs change.
                    mpsc::channel().0
                })
            });
            let (reply, receiver) = mpsc::channel();
            let generation = self.generation.load(Ordering::Acquire);
            if sender
                .send(Job {
                    key: key.clone(),
                    snapshot,
                    generation,
                    current: self.generation.clone(),
                    reply,
                })
                .is_ok()
            {
                #[cfg(test)]
                {
                    self.requests += 1;
                }
                let executor = cx.background_executor().clone();
                self.task = Some(cx.spawn(async move |owner, cx| {
                    let result = loop {
                        match receiver.try_recv() {
                            Ok(result) => break result,
                            Err(mpsc::TryRecvError::Disconnected) => break Ok(None),
                            Err(mpsc::TryRecvError::Empty) => {
                                executor.timer(Duration::from_millis(1)).await
                            }
                        }
                    };
                    let _ = owner.update(cx, |this, cx| {
                        if this.generation.load(Ordering::Acquire) != generation
                            || this.key.as_ref() != Some(&key)
                        {
                            return;
                        }
                        let valid = cx.try_global::<Resources>().is_some_and(|resources| {
                            let current = resources.registry.snapshot();
                            current.syntax_revision == key.revision
                                && Arc::ptr_eq(&current.syntaxes, &key.syntaxes)
                        });
                        if valid {
                            this.scopes = result.ok().flatten();
                            this.palette = None;
                            cx.notify();
                        }
                    });
                }));
            }
        }
        if self
            .palette
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &palette))
        {
            self.colors = self
                .scopes
                .as_ref()
                .map_or_else(|| Arc::from([]), |scopes| foreground(scopes, &palette));
            self.palette = Some(palette);
        }
        self.colors.clone()
    }
}

fn foreground(
    scopes: &ScopeDocument,
    theme: &syntect::highlighting::Theme,
) -> ForegroundHighlights {
    let highlighter = Highlighter::new(theme);
    let mut output: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for run in scopes.runs(&(0..scopes.source.len())) {
        let color = highlighter.style_for_stack(&run.scopes).foreground;
        let style = HighlightStyle {
            color: Some(rgba(u32::from_be_bytes([color.r, color.g, color.b, color.a])).into()),
            ..Default::default()
        };
        if let Some((previous, previous_style)) = output.last_mut()
            && previous.end == run.range.start
            && *previous_style == style
        {
            previous.end = run.range.end;
        } else {
            output.push((run.range, style));
        }
    }
    output.into()
}

#[cfg(test)]
mod tests;
