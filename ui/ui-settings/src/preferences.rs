//! Background preference hydration and persistence. Frontend selection lives in
//! [`crate::selection`]; the worker exchanges bounded values, never signals.
//!
//! The worker opens nothing itself: the client injects the opener of the real
//! `ClientPreferenceStore` (profile, namespace, import and remote registry are
//! its bootstrap), and this worker wraps that store in the one
//! `ClientPreferenceCoordinator`, the only physical preference writer.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_domain::settings::{
    fonts::FontPreferences, material::MaterialPreferences, syntax::SyntaxThemePatch,
};
use octarium_store::persistence::{
    ClientFlushReceipt, ClientPreferenceCoordinator, ClientPreferenceStore, ClientPreferences,
    PersistenceEvent,
};

use crate::SettingsPreferences;

/// How many explicit Flush receipts may be outstanding at once.
const MAX_PENDING_FLUSHES: usize = 8;

/// One persisted category. Receipts are routed by this identity, so a preset
/// write never clears appearance's unsaved state and the two syntax appearances
/// keep independent submissions and revisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Appearance,
    Preset,
    Locale,
    Fonts,
    Materials,
    SyntaxLight,
    SyntaxDark,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Preset,
        Self::Locale,
        Self::Fonts,
        Self::Materials,
        Self::SyntaxLight,
        Self::SyntaxDark,
    ];

    const fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::Preset => 1,
            Self::Locale => 2,
            Self::Fonts => 3,
            Self::SyntaxLight => 4,
            Self::SyntaxDark => 5,
            Self::Materials => 6,
        }
    }
}

pub enum Update {
    /// Read-only local projection, before daemon access. Failure keeps the
    /// original bytes intact; it does not authorize a default document write.
    LocalLoaded(Result<SettingsPreferences, String>),
    Loaded(SettingsPreferences),
    Saved {
        category: Category,
        submission: u64,
        /// Revision the writer persisted (or failed to persist) for this patch.
        revision: u64,
        result: Result<(), String>,
    },
    Rejected {
        category: Category,
        submission: u64,
        error: String,
    },
    /// Outcome of an explicit Flush of one category's admitted revision.
    ///
    /// `revision` is the flushed revision on success and the flush target on
    /// failure, so the consumer can reject a failure that a newer persist already
    /// covered. `None` means the flush never began (refused for capacity or as a
    /// duplicate), so no revision exists to fence it and nothing was written.
    Flushed {
        category: Category,
        submission: u64,
        revision: Option<u64>,
        result: Result<(), String>,
    },
    /// Surface failure (worker bootstrap, validated document read). It is not a
    /// category result and must never be shown as one.
    Error(String),
}
enum Command {
    SaveFileTree(octarium_domain::settings::file_tree::FileTreePreferences),
    SaveNavigation(octarium_store::persistence::ClientNavigation),
    SaveWorkspace {
        key: octarium_api::WorkspaceKey,
        snapshot: Box<octarium_store::workspaces::dock::WorkspaceSnapshot>,
        owned_sessions: Vec<octarium_domain::SessionId>,
    },
    /// Appearance, preset and locale share the store's preference tuple, so every
    /// send carries the current full snapshot and its own category receipt.
    Save {
        category: Category,
        submission: u64,
        preferences: ClientPreferences,
    },
    SaveMaterials {
        submission: u64,
        materials: MaterialPreferences,
    },
    SaveFonts {
        submission: u64,
        fonts: FontPreferences,
    },
    SaveSyntaxTheme {
        category: Category,
        submission: u64,
        patch: SyntaxThemePatch,
    },
    Flush {
        category: Category,
        submission: u64,
    },
}

/// Non-consuming hydration and layout admission on the existing sole writer.
/// A successful send is admission, not a durable save acknowledgement.
#[derive(Clone)]
pub struct LocalStateHandle {
    commands: SyncSender<Command>,
    state: Arc<Mutex<LocalState>>,
}

#[derive(Default)]
struct LocalState {
    document: Option<octarium_store::persistence::ClientStateV4>,
    pending_revision: Option<u64>,
    file_tree: Option<octarium_domain::settings::file_tree::FileTreePreferences>,
    error: Option<String>,
}

impl LocalStateHandle {
    /// Initial hydration snapshot, not evidence of subsequent save durability.
    pub fn document(&self) -> Option<octarium_store::persistence::ClientStateV4> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .document
            .clone()
    }

    /// Initial validated value or latest admitted explicit choice. This is not
    /// a durability receipt; error() reports the writer independently.
    pub fn file_tree(&self) -> Option<octarium_domain::settings::file_tree::FileTreePreferences> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .file_tree
    }

    pub fn save_file_tree(
        &self,
        preferences: octarium_domain::settings::file_tree::FileTreePreferences,
    ) -> Result<(), String> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.file_tree.is_none() {
            return Err("file-tree preferences are not hydrated".into());
        }
        self.commands
            .try_send(Command::SaveFileTree(preferences))
            .map_err(|error| error.to_string())?;
        state.file_tree = Some(preferences);
        Ok(())
    }

    /// Save workspace selection without replacing the user's ordering.
    pub fn save_active_workspace(&self, key: octarium_api::WorkspaceKey) -> Result<(), String> {
        let document = self.document().ok_or("local state is not hydrated")?;
        let backend = document
            .backends
            .iter()
            .find(|backend| backend.backend_id == key.backend)
            .ok_or("workspace backend is unavailable")?;
        self.commands
            .try_send(Command::SaveNavigation(
                octarium_store::persistence::ClientNavigation {
                    backend_id: key.backend.clone(),
                    project_order: backend.project_order.clone(),
                    workspace_order: backend.workspace_order.clone(),
                    active_workspace: Some(key),
                },
            ))
            .map_err(|error| error.to_string())
    }

    pub fn save_workspace(
        &self,
        key: octarium_api::WorkspaceKey,
        snapshot: octarium_store::workspaces::dock::WorkspaceSnapshot,
        owned_sessions: Vec<octarium_domain::SessionId>,
    ) -> Result<(), String> {
        if key.workspace != snapshot.workspace_id {
            return Err("layout workspace identity mismatch".into());
        }
        octarium_store::workspaces::dock::WorkspaceSnapshotAdapter::validate_structure(&snapshot)
            .map_err(|error| error.to_string())?;
        self.commands
            .try_send(Command::SaveWorkspace {
                key,
                snapshot: Box::new(snapshot),
                owned_sessions,
            })
            .map_err(|error| error.to_string())
    }

    /// Last write error, independent of appearance/settings result consumers.
    pub fn error(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .error
            .clone()
    }
}

type PreferenceCompletion = Arc<(Mutex<Option<Result<(), String>>>, Condvar)>;

/// Retained by the executable until its native event loop returns. Dropping a
/// window requests retirement; only `wait` proves its admitted writes completed.
#[derive(Clone)]
pub struct PreferenceShutdown {
    stop: Arc<AtomicBool>,
    deadline: Arc<Mutex<Option<Instant>>>,
    completion: PreferenceCompletion,
}

impl PreferenceShutdown {
    fn begin(&self) -> Instant {
        let deadline = *self
            .deadline
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(|| Instant::now() + Duration::from_secs(2));
        self.stop.store(true, Ordering::Release);
        deadline
    }

    /// Called after UI teardown, never from the native input callback. Repeated
    /// waits share the first absolute deadline and never retry a failed write.
    pub fn wait(&self) -> Result<(), String> {
        let deadline = self.begin();
        let (completion, wake) = &*self.completion;
        let mut result = completion.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(result) = &*result {
                return result.clone();
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Client preference shutdown timed out".into());
            }
            result = wake
                .wait_timeout(result, remaining)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }
}

struct Completion {
    shutdown: PreferenceShutdown,
    result: Result<(), String>,
}
impl Drop for Completion {
    fn drop(&mut self) {
        let (result, wake) = &*self.shutdown.completion;
        *result.lock().unwrap_or_else(|p| p.into_inner()) = Some(self.result.clone());
        wake.notify_all();
    }
}

pub struct Preferences {
    local: LocalStateHandle,
    commands: SyncSender<Command>,
    latest: Arc<Mutex<VecDeque<Update>>>,
    shutdown: PreferenceShutdown,
    activated: Arc<AtomicBool>,
}

impl Preferences {
    /// Start the worker. `open` runs on the worker thread (connecting, import
    /// and registry validation can block) and yields the store the coordinator
    /// writes; its failure is a surface [`Update::Error`], not a category result.
    pub fn start(
        open: impl FnOnce() -> Result<ClientPreferenceStore, String> + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_inner(None, open)
    }

    /// Read all client-global preferences on the worker before opening any
    /// daemon connection. The caller must apply `LocalLoaded` and explicitly
    /// activate the online phase once its local consumers have settled.
    pub fn start_with_local(
        load: impl FnOnce() -> Result<SettingsPreferences, String> + Send + 'static,
        open: impl FnOnce() -> Result<ClientPreferenceStore, String> + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_inner(Some(Box::new(load)), open)
    }

    /// Release the online store opener. Idempotent; never performs IO here.
    pub fn activate(&self) {
        self.activated.store(true, Ordering::Release);
    }

    fn start_inner(
        load: Option<Box<dyn FnOnce() -> Result<SettingsPreferences, String> + Send>>,
        open: impl FnOnce() -> Result<ClientPreferenceStore, String> + Send + 'static,
    ) -> Result<Self, String> {
        let activated = Arc::new(AtomicBool::new(load.is_none()));
        let activation = activated.clone();
        let (commands, receiver) = mpsc::sync_channel(8);
        let local = LocalStateHandle {
            commands: commands.clone(),
            state: Arc::new(Mutex::new(LocalState::default())),
        };
        let local_output = local.state.clone();
        let latest = Arc::new(Mutex::new(VecDeque::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let output = latest.clone();
        let stopped = stop.clone();
        let deadline = Arc::new(Mutex::new(None));
        let closing_deadline = deadline.clone();
        let shutdown = PreferenceShutdown {
            stop,
            deadline,
            completion: Arc::new((Mutex::new(None), Condvar::new())),
        };
        let worker_shutdown = shutdown.clone();
        thread::Builder::new()
            .name("octarium-native-preferences".into())
            .spawn(move || {
                let mut completion = Completion {
                    shutdown: worker_shutdown,
                    result: Err("Client preference worker stopped without a persistence receipt".into()),
                };
                let publish = |update: Update| {
                    let mut updates = output.lock().unwrap_or_else(|p| p.into_inner());
                    // Keep category feedback independent without an unbounded UI mailbox.
                    updates.retain(|old| match (old, &update) {
                        (
                            Update::Saved {
                                category: a,
                                submission: sa,
                                ..
                            },
                            Update::Saved {
                                category: b,
                                submission: sb,
                                ..
                            },
                        )
                        | (
                            Update::Rejected {
                                category: a,
                                submission: sa,
                                ..
                            },
                            Update::Rejected {
                                category: b,
                                submission: sb,
                                ..
                            },
                        )
                        | (
                            Update::Flushed {
                                category: a,
                                submission: sa,
                                ..
                            },
                            Update::Flushed {
                                category: b,
                                submission: sb,
                                ..
                            },
                        ) => {
                            // Another category never erases this one's result. Within one
                            // category the newer choice owns the mailbox, so the larger
                            // submission survives instead of whichever arrived last; the
                            // delivered terminal is what releases that choice's in-flight
                            // latch.
                            a != b || sa > sb
                        }
                        _ => std::mem::discriminant(old) != std::mem::discriminant(&update),
                    });
                    updates.push_back(update);
                };
                if let Some(load) = load {
                    publish(Update::LocalLoaded(load()));
                    // Mailbox consumption alone is not application: the UI
                    // acknowledges only after its reactive projections settle.
                    while !activation.load(Ordering::Acquire) {
                        if stopped.load(Ordering::Acquire) {
                            completion.result = Ok(());
                            return;
                        }
                        thread::sleep(Duration::from_millis(4));
                    }
                    if stopped.load(Ordering::Acquire) {
                        completion.result = Ok(());
                        return;
                    }
                }
                let store = match open() {
                    Ok(store) => store,
                    Err(error) => {
                        local_output.lock().unwrap_or_else(|p| p.into_inner()).error =
                            Some(error.clone());
                        completion.result = Err(error.clone());
                        publish(Update::Error(error));
                        return;
                    }
                };
                let backend = match store.backend_id() {
                    Ok(backend) => backend,
                    Err(error) => {
                        completion.result = Err(error.to_string());
                        local_output.lock().unwrap_or_else(|p| p.into_inner()).error =
                            Some(error.to_string());
                        publish(Update::Error(error.to_string()));
                        return;
                    }
                };
                let document = match store.load_document() {
                    Ok(document) => document,
                    Err(error) => {
                        local_output.lock().unwrap_or_else(|p| p.into_inner()).error =
                            Some(error.to_string());
                        completion.result = Err(error.to_string());
                        publish(Update::Error(error.to_string()));
                        return;
                    }
                };
                {
                    let mut local = local_output.lock().unwrap_or_else(|p| p.into_inner());
                    local.file_tree = Some(document.file_tree);
                    local.document = Some(document.clone());
                }
                publish(Update::Loaded(SettingsPreferences {
                    appearance: document.appearance,
                    theme_preset: document.theme_preset,
                    locale_override: document.locale_override,
                    fonts: document.fonts,
                    materials: document.materials,
                    syntax: document.syntax_themes,
                }));
                // Do not overwrite hydration with later events before the UI consumes it.
                while !output.lock().unwrap_or_else(|p| p.into_inner()).is_empty()
                    && !stopped.load(Ordering::Acquire)
                {
                    thread::sleep(Duration::from_millis(4));
                }
                let mut writer = ClientPreferenceCoordinator::new(store);
                // Separate category evidence survives coordinator coalescing. A persisted
                // revision covers every earlier patch of its own category still in that
                // batch, and no other category's receipt.
                let mut pending: [Option<(u64, u64)>; Category::ALL.len()] =
                    [None; Category::ALL.len()];
                // Each explicit Flush keeps its own receipt, bounded so a UI fault
                // cannot grow this queue without limit.
                let mut flushes: VecDeque<(Category, u64, ClientFlushReceipt)> = VecDeque::new();
                loop {
                    match receiver.recv_timeout(Duration::from_millis(8)) {
                        Ok(Command::SaveFileTree(preferences)) => {
                            let result = writer.schedule_file_tree(preferences);
                            let mut local = local_output.lock().unwrap_or_else(|p| p.into_inner());
                            match result {
                                Ok(revision) => local.pending_revision = Some(revision),
                                Err(error) => local.error = Some(error),
                            }
                        }
                        Ok(Command::SaveNavigation(navigation)) => {
                            let result = if navigation.backend_id == backend {
                                writer.schedule_navigation(navigation)
                            } else {
                                Err("navigation backend identity mismatch".into())
                            };
                            let mut local = local_output.lock().unwrap_or_else(|p| p.into_inner());
                            match result {
                                Ok(revision) => local.pending_revision = Some(revision),
                                Err(error) => local.error = Some(error),
                            }
                        }
                        Ok(Command::SaveWorkspace {
                            key,
                            snapshot,
                            owned_sessions,
                        }) => {
                            let result = if key.backend == backend
                                && key.workspace == snapshot.workspace_id
                            {
                                writer.schedule_workspace_snapshot(*snapshot, owned_sessions)
                            } else {
                                Err("layout backend/workspace identity mismatch".into())
                            };
                            let mut local = local_output.lock().unwrap_or_else(|p| p.into_inner());
                            match result {
                                Ok(revision) => local.pending_revision = Some(revision),
                                Err(error) => {
                                    local.pending_revision = None;
                                    local.error = Some(error);
                                }
                            }
                        }
                        Ok(Command::Save {
                            category,
                            submission,
                            preferences,
                        }) => match writer.schedule(preferences) {
                            Ok(revision) => {
                                pending[category.index()] = Some((revision, submission))
                            }
                            Err(error) => publish(Update::Rejected {
                                category,
                                submission,
                                error,
                            }),
                        },
                        Ok(Command::SaveMaterials { submission, materials }) => {
                            match writer.schedule_materials(materials) {
                                Ok(revision) => {
                                    pending[Category::Materials.index()] = Some((revision, submission));
                                }
                                Err(error) => publish(Update::Rejected {
                                    category: Category::Materials,
                                    submission,
                                    error,
                                }),
                            }
                        }
                        Ok(Command::SaveFonts { submission, fonts }) => {
                            match writer.schedule_fonts(fonts) {
                                Ok(revision) => {
                                    pending[Category::Fonts.index()] = Some((revision, submission));
                                }
                                Err(error) => publish(Update::Rejected {
                                    category: Category::Fonts,
                                    submission,
                                    error,
                                }),
                            }
                        }
                        Ok(Command::SaveSyntaxTheme {
                            category,
                            submission,
                            patch,
                        }) => match writer.schedule_syntax_theme(patch) {
                            Ok(revision) => {
                                pending[category.index()] = Some((revision, submission))
                            }
                            Err(error) => publish(Update::Rejected {
                                category,
                                submission,
                                error,
                            }),
                        },
                        Ok(Command::Flush {
                            category,
                            submission,
                        }) => {
                            // Refuse before touching the coordinator: a refused request must
                            // not leave an untracked flush running in the original writer,
                            // and every begun flush keeps its own receipt holder.
                            if flushes.iter().any(|(queued, queued_submission, _)| {
                                *queued == category && *queued_submission == submission
                            }) {
                                publish(Update::Flushed {
                                    category,
                                    submission,
                                    revision: None,
                                    result: Err(
                                        "this preference revision is already being retried"
                                            .to_owned(),
                                    ),
                                });
                            } else if flushes.len() >= MAX_PENDING_FLUSHES {
                                publish(Update::Flushed {
                                    category,
                                    submission,
                                    revision: None,
                                    result: Err(
                                        "too many pending preference flushes to track".to_owned()
                                    ),
                                });
                            } else {
                                match writer.begin_flush() {
                                    Ok(receipt) => {
                                        flushes.push_back((category, submission, receipt));
                                    }
                                    Err(error) => publish(Update::Flushed {
                                        category,
                                        submission,
                                        revision: None,
                                        result: Err(error),
                                    }),
                                }
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) if stopped.load(Ordering::Acquire) => {
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    while let Some(event) = writer.try_recv() {
                        let revision = event.revision();
                        let result = match event {
                            PersistenceEvent::Persisted { .. } => Ok(()),
                            PersistenceEvent::Failed { error, .. } => Err(error),
                        };
                        {
                            let mut local = local_output.lock().unwrap_or_else(|p| p.into_inner());
                            if local
                                .pending_revision
                                .is_some_and(|pending| pending <= revision)
                            {
                                local.error = result.clone().err();
                                if result.is_ok() {
                                    local.pending_revision = None;
                                }
                            }
                        }
                        for category in Category::ALL {
                            let slot = &mut pending[category.index()];
                            if let Some((scheduled, submission)) = *slot
                                && scheduled <= revision
                            {
                                // Failure retains the original coordinator payload for explicit
                                // Flush.
                                if result.is_ok() {
                                    *slot = None;
                                }
                                publish(Update::Saved {
                                    category,
                                    submission,
                                    revision,
                                    result: result.clone(),
                                });
                            }
                        }
                    }
                    let mut index = 0;
                    while index < flushes.len() {
                        match flushes[index].2.try_poll() {
                            Some(result) => {
                                if let Some((category, submission, receipt)) = flushes.remove(index)
                                {
                                    // Success carries the flushed revision; a failure carries
                                    // the target it failed to reach, so a newer persist can
                                    // retire it.
                                    let revision = match &result {
                                        Ok(flushed) => *flushed,
                                        Err(_) => receipt.revision(),
                                    };
                                    publish(Update::Flushed {
                                        category,
                                        submission,
                                        revision: Some(revision),
                                        result: result.map(|_| ()),
                                    });
                                }
                            }
                            None => index += 1,
                        }
                    }
                }
                // Window Drop requests retirement without blocking UI cleanup.
                // The executable retains a completion handle through process exit.
                let deadline = closing_deadline
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .unwrap_or_else(|| Instant::now() + Duration::from_secs(2));
                let mut finalization = writer.begin_finalization(deadline);
                while !finalization.retirement_complete() {
                    completion.result = match finalization.poll() {
                        Some(octarium_store::persistence::ClientPreferenceFinalizeOutcome::Persisted { .. }) => Ok(()),
                        Some(octarium_store::persistence::ClientPreferenceFinalizeOutcome::Failed { error }) => Err(error),
                        Some(octarium_store::persistence::ClientPreferenceFinalizeOutcome::TimedOut) => Err("Client preference shutdown timed out".into()),
                        None => completion.result.clone(),
                    };
                    thread::sleep(Duration::from_millis(4));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            local,
            commands,
            latest,
            shutdown,
            activated,
        })
    }
    pub fn shutdown_handle(&self) -> PreferenceShutdown {
        self.shutdown.clone()
    }
    pub fn local_state(&self) -> LocalStateHandle {
        self.local.clone()
    }

    pub fn take(&self) -> Option<Update> {
        self.latest.try_lock().ok()?.pop_front()
    }
    /// Schedule the store's appearance/preset/locale tuple for one category. The
    /// payload is the current snapshot, so a later category cannot overwrite an
    /// earlier one's value with a stale document.
    pub fn save(
        &self,
        category: Category,
        submission: u64,
        value: &SettingsPreferences,
    ) -> Result<(), String> {
        debug_assert!(matches!(
            category,
            Category::Appearance | Category::Preset | Category::Locale
        ));
        self.commands
            .try_send(Command::Save {
                category,
                submission,
                preferences: ClientPreferences::new(
                    value.appearance,
                    value.theme_preset,
                    value.locale_override.clone(),
                ),
            })
            .map_err(|e| e.to_string())
    }

    /// One syntax appearance, on the same coalesced writer as every other patch.
    pub fn save_syntax_theme(
        &self,
        category: Category,
        submission: u64,
        patch: SyntaxThemePatch,
    ) -> Result<(), String> {
        debug_assert!(matches!(
            category,
            Category::SyntaxLight | Category::SyntaxDark
        ));
        self.commands
            .try_send(Command::SaveSyntaxTheme {
                category,
                submission,
                patch,
            })
            .map_err(|e| e.to_string())
    }
    pub fn save_materials(
        &self,
        submission: u64,
        materials: MaterialPreferences,
    ) -> Result<(), String> {
        self.commands
            .try_send(Command::SaveMaterials {
                submission,
                materials,
            })
            .map_err(|e| e.to_string())
    }
    pub fn save_fonts(&self, submission: u64, fonts: FontPreferences) -> Result<(), String> {
        self.commands
            .try_send(Command::SaveFonts { submission, fonts })
            .map_err(|e| e.to_string())
    }
    /// Retry one category's already-admitted revision through a tagged Flush.
    pub fn flush(&self, category: Category, submission: u64) -> Result<(), String> {
        self.commands
            .try_send(Command::Flush {
                category,
                submission,
            })
            .map_err(|e| e.to_string())
    }
}

impl Drop for Preferences {
    fn drop(&mut self) {
        self.shutdown.begin();
    }
}

#[cfg(test)]
mod tests;
