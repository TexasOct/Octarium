use std::{
    collections::HashMap,
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

use gpui_kit::base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope,
};
use gpui_kit::{
    Context, FontStyle, FontWeight, HighlightStyle, SharedString, UnderlineStyle, Window, px, rgba,
};
use syntect::{
    highlighting::{FontStyle as SyntaxFontStyle, Highlighter},
    parsing::Scope,
};

use minipi_syntax::{
    parsing::{ParsedDocument, ScopeDocument, parse},
    registry::{ResourceRegistry, Snapshot},
};

#[cfg(test)]
mod test_gate;
#[cfg(test)]
pub(crate) use test_gate::ReplyGate;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyntaxAppearance {
    pub dark: bool,
    pub light_theme: Option<String>,
    pub dark_theme: Option<String>,
}

/// Production scheduling hook. Called on the parser thread before delivery;
/// Retain the reply to defer delivery, complete it to deliver, or drop it to cancel.
/// Implementations must not access GPUI entities.
pub trait SyntaxDispatch: Send + Sync {
    fn deliver(&self, reply: SyntaxReply);
}

/// Owns one correlated parser completion. Dropping it cancels delivery.
pub struct SyntaxReply {
    owner: PathBuf,
    revision: u64,
    state: Arc<Mutex<State>>,
    incarnation: u64,
    sender: mpsc::Sender<Result<Option<Arc<ScopeDocument>>, String>>,
    result: Result<Option<Arc<ScopeDocument>>, String>,
}

impl SyntaxReply {
    pub fn owner(&self) -> &std::path::Path {
        &self.owner
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn complete(self) {
        let state = self.state.lock().expect("syntax adapter lock");
        let valid = state.alive
            && state.owner == self.owner
            && state.incarnation == self.incarnation
            && state.revision == self.revision;
        let _ = self.sender.send(if valid { self.result } else { Ok(None) });
    }
}

struct ImmediateDispatch;
impl SyntaxDispatch for ImmediateDispatch {
    fn deliver(&self, reply: SyntaxReply) {
        reply.complete();
    }
}

impl SyntaxAppearance {
    fn selected(&self) -> Option<&str> {
        if self.dark {
            self.dark_theme.as_deref()
        } else {
            self.light_theme.as_deref()
        }
    }
}

struct State {
    #[cfg(test)]
    reply_gate: Option<test_gate::PendingGate>,
    owner: PathBuf,
    incarnation: u64,
    alive: bool,
    revision: u64,
    language: String,
    appearance: SyntaxAppearance,
    source: Option<Rope>,
    cache: Option<Arc<ScopeDocument>>,
    running: bool,
    error: Option<String>,
    failed_revision: Option<(u64, u64)>,
    palette_key: Option<(u64, SyntaxAppearance)>,
    styles: HashMap<Vec<Scope>, HighlightStyle>,
}

/// Per canonical retained file buffer. Keep this handle beside EditorState.
/// Install its factory once after selecting code-editor mode. Refresh this
/// handle for resource/theme changes; it never modifies editor text or history.
#[derive(Clone)]
pub struct EditorSyntax {
    dispatch: Arc<dyn SyntaxDispatch>,
    registry: ResourceRegistry,
    state: Arc<Mutex<State>>,
    worker: Option<mpsc::Sender<ParserCommand>>,
}

enum ParserCommand {
    Parse(ParseJob),
    Close,
}
struct ParseJob {
    dispatch: Arc<dyn SyntaxDispatch>,
    #[cfg(test)]
    reply_gate: Option<Box<test_gate::PendingGate>>,
    source: Rope,
    language: String,
    resources: Arc<Snapshot>,
    registry: ResourceRegistry,
    state: Arc<Mutex<State>>,
    owner: PathBuf,
    incarnation: u64,
    revision: u64,
    reply: mpsc::Sender<Result<Option<Arc<ScopeDocument>>, String>>,
}

fn parser_worker() -> Result<mpsc::Sender<ParserCommand>, String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("minipi-syntect".into())
        .spawn(move || {
            // Oniguruma capture regions are neither Send nor Sync. Construct,
            // reuse and drop all parser states on this one owned thread.
            let mut checkpoint: Option<Rc<ParsedDocument>> = None;
            while let Ok(command) = receiver.recv() {
                let ParserCommand::Parse(job) = command else {
                    break;
                };
                let syntax_revision = job.resources.syntax_revision;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    parse(
                        job.source,
                        job.language,
                        job.resources,
                        checkpoint.clone(),
                        || {
                            let state = job.state.lock().expect("syntax adapter lock");
                            state.alive
                                && state.incarnation == job.incarnation
                                && state.owner == job.owner
                                && state.revision == job.revision
                                && job.registry.snapshot().syntax_revision == syntax_revision
                        },
                    )
                }))
                .unwrap_or_else(|_| Err("Syntax parser worker panicked".into()));
                let result = result.map(|parsed| {
                    parsed.map(|parsed| {
                        let display = parsed.display.clone();
                        checkpoint = Some(parsed);
                        display
                    })
                });
                #[cfg(test)]
                if let Some(gate) = &job.reply_gate {
                    gate.hold_success(&result);
                }
                job.dispatch.deliver(SyntaxReply {
                    owner: job.owner,
                    revision: job.revision,
                    state: job.state,
                    incarnation: job.incarnation,
                    sender: job.reply,
                    result,
                });
                #[cfg(test)]
                if let Some(gate) = &job.reply_gate {
                    gate.mark_posted();
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(sender)
}

impl EditorSyntax {
    pub fn new(
        registry: ResourceRegistry,
        canonical_owner: PathBuf,
        language: String,
        appearance: SyntaxAppearance,
    ) -> Self {
        Self::with_dispatch(
            registry,
            canonical_owner,
            language,
            appearance,
            Arc::new(ImmediateDispatch),
        )
    }

    pub fn with_dispatch(
        registry: ResourceRegistry,
        canonical_owner: PathBuf,
        language: String,
        appearance: SyntaxAppearance,
        dispatch: Arc<dyn SyntaxDispatch>,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let worker = parser_worker();
        let error = worker.as_ref().err().cloned();
        Self {
            dispatch,
            registry,
            worker: worker.ok(),
            state: Arc::new(Mutex::new(State {
                #[cfg(test)]
                reply_gate: None,
                owner: canonical_owner,
                incarnation: NEXT.fetch_add(1, Ordering::Relaxed),
                alive: true,
                revision: 0,
                language,
                appearance,
                source: None,
                cache: None,
                running: false,
                error,
                failed_revision: None,
                palette_key: None,
                styles: HashMap::new(),
            })),
        }
    }

    pub fn factory(&self) -> InputHighlighterFactory {
        let control = self.clone();
        Rc::new(move |language| {
            // Unknown manual IDs have exactly the plain-text parser fallback.
            Some(Box::new(SyntectHighlighter {
                control: control.clone(),
                language: language.to_owned(),
            }))
        })
    }

    pub fn set_language(
        &self,
        language: String,
        editor: &mut EditorState,
        cx: &mut Context<EditorState>,
    ) {
        let mut state = self.state.lock().expect("syntax adapter lock");
        if state.language == language {
            return;
        }
        state.language = language.clone();
        state.revision += 1;
        drop(state);
        editor.set_highlighter(language, cx);
    }

    /// On ResourceChanged or appearance preference change, call within the
    /// *existing* editor entity's update closure, using its supplied Window.
    pub fn refresh(
        &self,
        appearance: SyntaxAppearance,
        editor: &mut EditorState,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.state.lock().expect("syntax adapter lock").appearance = appearance;
        self.request(editor.text(), window, cx);
        // Public API invalidates token presentation without replacing input.
        // The same factory creates an adapter sharing this retained parse cache.
        editor.set_highlighter_factory(self.factory(), cx);
    }

    pub fn diagnostic(&self) -> Option<String> {
        let state = self.state.lock().expect("syntax adapter lock");
        state.error.clone().or_else(|| {
            self.registry
                .snapshot()
                .theme(state.appearance.dark, state.appearance.selected())
                .1
        })
    }

    /// Call before dropping a closed file's binding. A reopened same-path file
    /// gets a distinct incarnation and cannot receive these completions.
    pub fn close(&self) {
        let mut state = self.state.lock().expect("syntax adapter lock");
        state.alive = false;
        state.revision += 1;
        if let Some(worker) = &self.worker {
            let _ = worker.send(ParserCommand::Close);
        }
    }

    fn request(&self, source: &Rope, window: &mut Window, cx: &mut Context<EditorState>) {
        let snapshot = self.registry.snapshot();
        let mut state = self.state.lock().expect("syntax adapter lock");
        if !state.alive {
            return;
        }
        let same_source = state.source.as_ref().is_some_and(|old| old.eq(source));
        let valid_cache = state.cache.as_ref().is_some_and(|cache| {
            cache.syntax_revision == snapshot.syntax_revision
                && cache.language == state.language
                && cache.source.eq(source)
        });
        if valid_cache {
            return;
        }
        if same_source && state.failed_revision == Some((state.revision, snapshot.syntax_revision))
        {
            return;
        }
        if !same_source || !state.running {
            state.revision += 1;
            state.source = Some(source.clone());
        }
        if state.running {
            return;
        }
        drop(state);
        self.start(window, cx);
    }

    fn start(&self, window: &mut Window, cx: &mut Context<EditorState>) {
        let resources = self.registry.snapshot();
        let mut state = self.state.lock().expect("syntax adapter lock");
        if !state.alive || state.running {
            return;
        }
        let Some(source) = state.source.clone() else {
            return;
        };
        let revision = state.revision;
        let incarnation = state.incarnation;
        let owner = state.owner.clone();
        let language = state.language.clone();
        let syntax_revision = resources.syntax_revision;
        let Some(worker) = &self.worker else {
            return;
        };
        state.running = true;
        #[cfg(test)]
        let job_identity = state.reply_gate.as_ref().map(|_| test_gate::ReplyJob {
            owner: owner.clone(),
            incarnation,
            revision,
            syntax_revision,
            source: source.to_string(),
        });
        #[cfg(test)]
        let reply_gate = if state
            .reply_gate
            .as_ref()
            .zip(job_identity.as_ref())
            .is_some_and(|(gate, identity)| gate.matches(identity))
        {
            state.reply_gate.take()
        } else {
            None
        };
        drop(state);
        let (reply, receiver) = mpsc::channel();
        #[cfg(test)]
        let mut test_receiver = Some(receiver);
        #[cfg(test)]
        let gated_work = reply_gate
            .as_ref()
            .map(|gate| gate.await_reply(job_identity.unwrap(), test_receiver.take().unwrap()));
        let command = ParserCommand::Parse(ParseJob {
            dispatch: self.dispatch.clone(),
            #[cfg(test)]
            reply_gate: reply_gate.map(Box::new),
            source,
            language,
            resources,
            registry: self.registry.clone(),
            state: self.state.clone(),
            owner,
            incarnation,
            revision,
            reply,
        });
        if worker.send(command).is_err() {
            let mut state = self.state.lock().expect("syntax adapter lock");
            state.running = false;
            state.error = Some("Syntax parser worker is unavailable".into());
            state.failed_revision = Some((revision, syntax_revision));
            return;
        }
        let executor = cx.background_executor().clone();
        let receive = move |receiver: mpsc::Receiver<
            Result<Option<Arc<ScopeDocument>>, String>,
        >| async move {
            loop {
                match receiver.try_recv() {
                    Ok(result) => break result,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        break Err("Syntax parser worker disconnected".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        executor.timer(std::time::Duration::from_millis(1)).await
                    }
                }
            }
        };
        #[cfg(test)]
        let work: test_gate::ReplyFuture = if let Some(work) = gated_work {
            Box::pin(work)
        } else {
            Box::pin(receive(test_receiver.take().unwrap()))
        };
        #[cfg(not(test))]
        let work = receive(receiver);
        let control = self.clone();
        cx.spawn_in(window, async move |editor, cx| {
            let result = work.await;
            let _ = editor.update_in(cx, |editor, window, cx| {
                let mut state = control.state.lock().expect("syntax adapter lock");
                state.running = false;
                if !state.alive {
                    return;
                }
                let matches = state.revision == revision
                    && control.registry.snapshot().syntax_revision == syntax_revision;
                if matches {
                    match result {
                        Ok(Some(cache)) => {
                            state.cache = Some(cache);
                            state.error = None;
                            state.failed_revision = None;
                        }
                        Err(error) => {
                            state.error = Some(error);
                            state.failed_revision = Some((revision, syntax_revision));
                        }
                        Ok(None) => {}
                    }
                }
                drop(state);
                // Invalidate the pinned Base token-layout cache through its
                // public factory seam; notification alone caches stale colors.
                editor.set_highlighter_factory(control.factory(), cx);
                if !matches {
                    control.start(window, cx);
                }
            });
        })
        .detach();
    }

    fn styled_ranges(&self, range: &Range<usize>) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.is_empty() {
            return Vec::new();
        }
        let snapshot = self.registry.snapshot();
        let mut state = self.state.lock().expect("syntax adapter lock");
        let key = (snapshot.theme_revision, state.appearance.clone());
        if state.palette_key.as_ref() != Some(&key) {
            state.styles.clear();
            state.palette_key = Some(key);
        }
        let Some(cache) = state.cache.clone().filter(|cache| {
            cache.syntax_revision == snapshot.syntax_revision
                && cache.language == state.language
                && state
                    .source
                    .as_ref()
                    .is_some_and(|source| source.eq(&cache.source))
        }) else {
            return vec![(range.clone(), HighlightStyle::default())];
        };
        let (theme, _) = snapshot.theme(state.appearance.dark, state.appearance.selected());
        let highlighter = Highlighter::new(&theme);
        let runs = cache.runs(range);
        let mut output = Vec::new();
        let mut cursor = range.start;
        for run in runs {
            if cursor < run.range.start {
                output.push((cursor..run.range.start, HighlightStyle::default()));
            }
            let style = *state.styles.entry(run.scopes.clone()).or_insert_with(|| {
                let style = highlighter.style_for_stack(&run.scopes);
                let color = rgba(u32::from_be_bytes([
                    style.foreground.r,
                    style.foreground.g,
                    style.foreground.b,
                    style.foreground.a,
                ]))
                .into();
                HighlightStyle {
                    color: Some(color),
                    font_weight: style
                        .font_style
                        .contains(SyntaxFontStyle::BOLD)
                        .then_some(FontWeight::BOLD),
                    font_style: style
                        .font_style
                        .contains(SyntaxFontStyle::ITALIC)
                        .then_some(FontStyle::Italic),
                    underline: style
                        .font_style
                        .contains(SyntaxFontStyle::UNDERLINE)
                        .then_some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(color),
                            wavy: false,
                        }),
                    ..HighlightStyle::default()
                }
            });
            cursor = run.range.end;
            output.push((run.range, style));
        }
        if cursor < range.end {
            output.push((cursor..range.end, HighlightStyle::default()));
        }
        output
    }

    #[cfg(test)]
    pub(super) fn cache(&self) -> Option<Arc<ScopeDocument>> {
        self.state.lock().unwrap().cache.clone()
    }

    #[cfg(test)]
    pub(crate) fn hold_reply(&self, source: &str) -> ReplyGate {
        let mut state = self.state.lock().unwrap();
        assert!(state.reply_gate.is_none());
        let (control, pending) = ReplyGate::new(test_gate::ReplyJob {
            owner: state.owner.clone(),
            incarnation: state.incarnation,
            revision: state.revision,
            syntax_revision: self.registry.snapshot().syntax_revision,
            source: source.into(),
        });
        state.reply_gate = Some(pending);
        control
    }

    #[cfg(test)]
    pub fn alive(&self) -> bool {
        self.state.lock().unwrap().alive
    }

    #[cfg(test)]
    pub fn scoped_source(&self) -> Option<(String, Vec<String>)> {
        let cache = self.state.lock().unwrap().cache.clone()?;
        let scopes = cache
            .runs(&(0..cache.source.len()))
            .iter()
            .flat_map(|run| run.scopes.iter().map(ToString::to_string))
            .collect();
        Some((cache.source.to_string(), scopes))
    }

    #[cfg(test)]
    pub(super) fn style_runs(&self, range: &Range<usize>) -> Vec<(Range<usize>, HighlightStyle)> {
        self.styled_ranges(range)
    }

    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.state.lock().unwrap().running
    }
}

struct SyntectHighlighter {
    control: EditorSyntax,
    language: String,
}

impl InputHighlighter for SyntectHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone().into()
    }
    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.control.request(text, window, cx);
    }
    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        if let Some((edit, source)) = edits.last() {
            self.update(Some(*edit), source, folding, window, cx);
        }
    }
    fn styles(
        &self,
        range: &Range<usize>,
        _resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.control.styled_ranges(range)
    }
    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

#[cfg(test)]
mod delivery_tests {
    use super::*;
    #[test]
    fn real_reply_cancels_stale_closed_and_replacement_owners_and_disconnects_on_drop() {
        let registry = ResourceRegistry::bundled().unwrap();
        let owner = PathBuf::from("/delivery.rs");
        let old = EditorSyntax::new(
            registry.clone(),
            owner.clone(),
            "source.rust".into(),
            Default::default(),
        );
        let replacement = EditorSyntax::new(
            registry.clone(),
            owner.clone(),
            "source.rust".into(),
            Default::default(),
        );
        let parsed = parse(
            Rope::from("fn main() {}"),
            "source.rust".into(),
            registry.snapshot(),
            None,
            || true,
        )
        .unwrap()
        .unwrap()
        .display
        .clone();
        assert!(!parsed.runs(&(0..12)).is_empty());
        let make = || {
            let (sender, receiver) = mpsc::channel();
            let state = old.state.lock().unwrap();
            (
                SyntaxReply {
                    owner: owner.clone(),
                    revision: state.revision,
                    incarnation: state.incarnation,
                    state: old.state.clone(),
                    sender,
                    result: Ok(Some(parsed.clone())),
                },
                receiver,
            )
        };
        let (stale, receiver) = make();
        old.state.lock().unwrap().revision += 1;
        stale.complete();
        assert!(receiver.recv().unwrap().unwrap().is_none());
        let (closed, receiver) = make();
        old.close();
        closed.complete();
        assert!(receiver.recv().unwrap().unwrap().is_none());
        assert!(replacement.alive());
        assert!(replacement.cache().is_none());
        let (dropped, receiver) = make();
        drop(dropped);
        assert!(receiver.recv().is_err());
        replacement.close();
    }
}
