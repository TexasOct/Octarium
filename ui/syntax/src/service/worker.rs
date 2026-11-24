//! The one worker: registry bootstrap, accepted-catalog publication, resource
//! reload/import receipts and the parse scheduler over every live binding.
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    },
    time::Duration,
};

use super::{
    COMMAND_QUEUE,
    acceptance::{
        AcceptanceContext, AcceptedHighlight, ParseFailure, ParseUpdate, Slot, SourceKey, publish,
    },
    admission::{BindingTicket, SourceTicket},
    catalog::{CatalogSnapshot, generation},
    mailbox::{Mailbox, ResourceOutcome, SyntaxDiagnostic},
};
use crate::{
    parsing::{self, ParsedDocument, SourceText},
    registry::{self, ResourceRegistry},
};

/// Commands serviced per scheduling turn; at most one full queue, so a
/// continuous producer cannot starve ready parse work.
const COMMANDS_PER_TURN: usize = COMMAND_QUEUE;
/// Idle wake-up so a closed binding whose `Close` was refused is reclaimed.
const IDLE_POLL: Duration = Duration::from_millis(250);

pub(super) enum Command {
    Open {
        id: u64,
        key: SourceKey,
        language: String,
        latest: Arc<AtomicU64>,
        accepted: Slot,
        cancelled: Arc<AtomicBool>,
        lease: BindingTicket,
    },
    Parse {
        id: u64,
        revision: u64,
        source: SourceText,
        source_lease: SourceTicket,
    },
    Close {
        id: u64,
    },
    Reload {
        request: u64,
    },
    Import {
        request: u64,
        source: PathBuf,
    },
}

struct BindingState {
    key: SourceKey,
    language: String,
    latest: Arc<AtomicU64>,
    accepted: Slot,
    cancelled: Arc<AtomicBool>,
    pending: Option<(u64, SourceText, SourceTicket)>,
    /// The newest published attempt: what a grammar adoption must re-parse. It
    /// keeps that generation's source lease alive.
    last: Option<(u64, SourceText, SourceTicket)>,
    checkpoint: Option<(Rc<ParsedDocument>, SourceTicket)>,
    queued: bool,
    /// Holds the binding slot until this worker state is dropped.
    #[expect(dead_code, reason = "held for its Drop")]
    lease: BindingTicket,
}

/// One parse step: idle, progressed (including a skipped/cancelled entry) or a
/// failure that must also become observable on the service mailbox.
enum ParseStep {
    Idle,
    Progressed,
    Failed(ParseFailure),
}

/// The worker: accepted registry, all parser checkpoints and bounded intakes.
pub(super) struct Worker {
    directory: PathBuf,
    registry: Option<ResourceRegistry>,
    commands: Receiver<Command>,
    output: Arc<Mutex<Mailbox>>,
    alive: Arc<AtomicBool>,
    bindings: BTreeMap<u64, BindingState>,
    ready: VecDeque<u64>,
}

impl Worker {
    pub(super) fn new(
        directory: PathBuf,
        commands: Receiver<Command>,
        output: Arc<Mutex<Mailbox>>,
        alive: Arc<AtomicBool>,
    ) -> Self {
        Self {
            directory,
            registry: None,
            commands,
            output,
            alive,
            bindings: BTreeMap::new(),
            ready: VecDeque::new(),
        }
    }

    pub(super) fn run(&mut self) {
        self.bootstrap();
        loop {
            // Ready work must advance without another command: a multi-buffer
            // grammar adoption completes even when the channel stays empty.
            let progressed = match self.parse_one() {
                ParseStep::Idle => false,
                ParseStep::Progressed => true,
                ParseStep::Failed(failure) => {
                    self.push_diagnostic(SyntaxDiagnostic::Parse(failure));
                    true
                }
            };
            // Service a bounded number of already-admitted commands between
            // parse units, so a continuous producer cannot starve ready work.
            let mut handled = 0;
            while handled < COMMANDS_PER_TURN {
                match self.commands.try_recv() {
                    Ok(command) => {
                        self.handle(command);
                        handled += 1;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            // Cancellation sweep: closes whose command was refused are reclaimed
            // here, independent of any later command.
            self.bindings
                .retain(|_, binding| !binding.cancelled.load(Ordering::Acquire));
            if progressed || handled > 0 {
                continue;
            }
            if self.bindings.is_empty() {
                match self.commands.recv() {
                    Ok(command) => self.handle(command),
                    Err(_) => break,
                }
            } else {
                match self.commands.recv_timeout(IDLE_POLL) {
                    Ok(command) => self.handle(command),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        }
    }

    /// The only registry construction. It runs on this worker so the foreground
    /// never builds a grammar set or scans the resource directory.
    fn bootstrap(&mut self) {
        match ResourceRegistry::bundled() {
            Ok(registry) => {
                let candidate = registry.prepare_reload(&self.directory, false);
                registry.accept(candidate);
                self.registry = Some(registry);
                self.publish_catalog(None);
            }
            Err(error) => {
                self.output
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .set_bootstrap(format!("Bundled syntax resources are unavailable: {error}"));
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open {
                id,
                key,
                language,
                latest,
                accepted,
                cancelled,
                lease,
            } => {
                self.bindings.insert(
                    id,
                    BindingState {
                        key,
                        language,
                        latest,
                        accepted,
                        cancelled,
                        pending: None,
                        last: None,
                        checkpoint: None,
                        queued: false,
                        lease,
                    },
                );
            }
            Command::Parse {
                id,
                revision,
                source,
                source_lease,
            } => {
                let Self {
                    bindings, ready, ..
                } = self;
                let Some(binding) = bindings.get_mut(&id) else {
                    return;
                };
                if binding.cancelled.load(Ordering::Acquire)
                    || binding.latest.load(Ordering::Acquire) > revision
                {
                    return;
                }
                binding.pending = Some((revision, source, source_lease));
                queue_work(ready, binding, id);
            }
            Command::Close { id } => {
                self.bindings.remove(&id);
            }
            Command::Reload { request } => self.reload(request, true),
            Command::Import { request, source } => self.import(request, source),
        }
    }

    /// Parses at most one queued buffer snapshot, so resource actions and other
    /// buffers are not starved. A newer submission or a close stops the parse
    /// between lines through the binding fence.
    fn parse_one(&mut self) -> ParseStep {
        let Some(id) = self.ready.pop_front() else {
            return ParseStep::Idle;
        };
        let Self {
            bindings, registry, ..
        } = self;
        let Some(binding) = bindings.get_mut(&id) else {
            return ParseStep::Progressed;
        };
        binding.queued = false;
        if binding.cancelled.load(Ordering::Acquire) {
            binding.pending = None;
            return ParseStep::Progressed;
        }
        let Some((revision, source, source_lease)) = binding.pending.take() else {
            return ParseStep::Progressed;
        };
        let Some(registry) = registry.as_ref() else {
            return ParseStep::Progressed;
        };
        let resources = registry.snapshot();
        let generation = generation(&resources);
        let latest = binding.latest.clone();
        let cancelled = binding.cancelled.clone();
        let current =
            || !cancelled.load(Ordering::Acquire) && latest.load(Ordering::Acquire) == revision;
        let language = binding.language.clone();
        let key = binding.key.clone();
        let accepted = binding.accepted.clone();
        // Clone the checkpoint instead of moving it: a superseded or failed
        // parse must not discard reuse for the accepted source.
        let previous = binding
            .checkpoint
            .as_ref()
            .map(|(document, _)| Rc::clone(document));
        let retained = source.clone();
        let result = parsing::parse(source, language.clone(), resources, previous, current);
        match result {
            Ok(Some(document)) => {
                if !current() {
                    // Superseded while the last line parsed: the foreground
                    // fence, not this worker, decides what may publish.
                    return ParseStep::Progressed;
                }
                binding.checkpoint = Some((document.clone(), source_lease.clone()));
                binding.last = Some((revision, retained, source_lease.clone()));
                publish(
                    &accepted,
                    ParseUpdate::Accepted(AcceptedHighlight {
                        context: AcceptanceContext {
                            binding: id,
                            key,
                            language,
                            edit_revision: revision,
                            syntax: generation,
                        },
                        document: document.display.clone(),
                        source: source_lease,
                    }),
                );
                ParseStep::Progressed
            }
            Ok(None) => ParseStep::Progressed,
            Err(error) => {
                if !current() {
                    return ParseStep::Progressed;
                }
                binding.last = Some((revision, retained, source_lease));
                let failure = ParseFailure {
                    context: AcceptanceContext {
                        binding: id,
                        key,
                        language,
                        edit_revision: revision,
                        syntax: generation,
                    },
                    error,
                };
                publish(&accepted, ParseUpdate::Failed(failure.clone()));
                ParseStep::Failed(failure)
            }
        }
    }

    fn reload(&mut self, request: u64, force: bool) {
        let Some(registry) = self.registry.as_ref() else {
            self.reject(request, "syntax resources are unavailable");
            return;
        };
        let candidate = registry.prepare_reload(&self.directory, force);
        registry.accept(candidate);
        self.publish_catalog(Some(ResourceOutcome::Completed {
            request,
            status: registry.status(),
        }));
        self.reparse_adopted_syntax();
    }

    fn import(&mut self, request: u64, source: PathBuf) {
        if self.registry.is_none() {
            self.reject(request, "syntax resources are unavailable");
            return;
        }
        match registry::import_file(&source, &self.directory) {
            Ok(_) => self.reload(request, true),
            Err(error) => self.reject(request, error),
        }
    }

    /// A replaced syntax allocation changes scopes, so every live buffer
    /// re-parses the source it last submitted under the same edit revision. A
    /// theme-only adoption keeps the generation and queues nothing.
    fn reparse_adopted_syntax(&mut self) {
        let Some(registry) = self.registry.as_ref() else {
            return;
        };
        let snapshot = registry.snapshot();
        let generation = generation(&snapshot);
        let Self {
            bindings, ready, ..
        } = self;
        for (id, binding) in bindings.iter_mut() {
            if binding.cancelled.load(Ordering::Acquire) || binding.pending.is_some() {
                continue;
            }
            let Some((revision, source, source_lease)) = binding.last.clone() else {
                continue;
            };
            // A newer submission already supersedes the retained source.
            if revision != binding.latest.load(Ordering::Acquire) {
                continue;
            }
            let stale = {
                let slot = binding
                    .accepted
                    .0
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                slot.as_ref().is_some_and(
                    |update| matches!(update.syntax(), Some(syntax) if syntax != generation),
                )
            };
            if stale {
                binding.pending = Some((revision, source, source_lease));
                queue_work(ready, binding, *id);
            }
        }
    }

    fn publish_catalog(&self, outcome: Option<ResourceOutcome>) {
        let Some(registry) = self.registry.as_ref() else {
            return;
        };
        let snapshot = registry.snapshot();
        let catalog = CatalogSnapshot::new(
            snapshot,
            registry.languages().into(),
            registry.themes().into(),
            registry.status(),
        );
        let mut mailbox = self
            .output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        mailbox.publish_catalog(catalog);
        if let Some(outcome) = outcome {
            // Capacity was reserved at admission, so this never evicts.
            mailbox.complete(outcome);
        }
    }

    fn reject(&self, request: u64, error: impl Into<String>) {
        self.output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .reject(request, error);
    }

    fn push_diagnostic(&self, diagnostic: SyntaxDiagnostic) {
        self.output
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push_diagnostic(diagnostic);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // The service observes this and turns unresolved receipts into `Unknown`.
        self.alive.store(false, Ordering::Release);
    }
}

fn queue_work(ready: &mut VecDeque<u64>, binding: &mut BindingState, id: u64) {
    if !binding.queued {
        binding.queued = true;
        ready.push_back(id);
    }
}
