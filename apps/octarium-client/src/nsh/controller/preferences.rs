//! Background preference bootstrap and persistence. Frontend selection lives in
//! `ui::settings::selection`; the worker exchanges bounded values, never signals.

#![allow(dead_code, reason = "consumed when the rebuilt UI layers are wired")]
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_domain::settings::fonts::FontPreferences;
use octarium_store::persistence::{
    ClientPreferenceCoordinator, ClientPreferenceStore, ClientPreferences, PersistenceEvent,
};
use octarium_ui_settings::SettingsPreferences;

pub(crate) enum Update {
    Loaded(SettingsPreferences),
    Saved {
        submission: u64,
        result: Result<(), String>,
    },
    FontsSaved {
        submission: u64,
        result: Result<(), String>,
    },
    Rejected {
        fonts: bool,
        submission: u64,
        error: String,
    },
    Error(String),
}
enum Command {
    Save {
        submission: u64,
        preferences: ClientPreferences,
    },
    SaveFonts {
        submission: u64,
        fonts: FontPreferences,
    },
    Flush,
}

pub(crate) struct Preferences {
    commands: SyncSender<Command>,
    latest: Arc<Mutex<VecDeque<Update>>>,
    stop: Arc<AtomicBool>,
    deadline: Arc<Mutex<Option<Instant>>>,
}

impl Preferences {
    pub(crate) fn start(
        profile: octarium_daemon_manager::LocalProfile,
        directory: PathBuf,
    ) -> Result<Self, String> {
        Self::start_with(move || {
            let control = crate::ClientControl::connect_profile(
                profile,
                "octarium-ui",
                env!("CARGO_PKG_VERSION"),
            )
            .map_err(|e| e.to_string())?;
            let backend = control
                .bootstrap()
                .service
                .backend
                .to_api()
                .map_err(|e| e.to_string())?;
            crate::ipc::preferences::open_remote_preferences(&control, &directory, backend)
        })
    }
    pub(crate) fn start_with(
        open: impl FnOnce() -> Result<ClientPreferenceStore, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel(8);
        let latest = Arc::new(Mutex::new(VecDeque::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let output = latest.clone();
        let stopped = stop.clone();
        let deadline = Arc::new(Mutex::new(None));
        let closing_deadline = deadline.clone();
        thread::Builder::new()
            .name("octarium-native-preferences".into())
            .spawn(move || {
                let publish = |update: Update| {
                    let mut updates = output.lock().unwrap_or_else(|p| p.into_inner());
                    // Keep category feedback independent without an unbounded UI mailbox.
                    updates.retain(|old| match (old, &update) {
                        (Update::Rejected { fonts: a, .. }, Update::Rejected { fonts: b, .. }) => {
                            a != b
                        }
                        _ => std::mem::discriminant(old) != std::mem::discriminant(&update),
                    });
                    updates.push_back(update);
                };
                let store = match open() {
                    Ok(store) => store,
                    Err(error) => {
                        publish(Update::Error(error));
                        return;
                    }
                };
                let document = match store.load_document() {
                    Ok(document) => document,
                    Err(error) => {
                        publish(Update::Error(error.to_string()));
                        return;
                    }
                };
                publish(Update::Loaded(SettingsPreferences {
                    appearance: document.appearance,
                    theme_preset: document.theme_preset,
                    locale_override: document.locale_override,
                    fonts: document.fonts,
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
                // revision covers every earlier category patch still in that batch.
                let mut appearance_pending = None;
                let mut fonts_pending = None;
                let mut flush = None;
                loop {
                    match receiver.recv_timeout(Duration::from_millis(8)) {
                        Ok(Command::Save {
                            submission,
                            preferences,
                        }) => match writer.schedule(preferences) {
                            Ok(revision) => appearance_pending = Some((revision, submission)),
                            Err(error) => publish(Update::Rejected {
                                fonts: false,
                                submission,
                                error,
                            }),
                        },
                        Ok(Command::SaveFonts { submission, fonts }) => {
                            match writer.schedule_fonts(fonts) {
                                Ok(revision) => fonts_pending = Some((revision, submission)),
                                Err(error) => publish(Update::Rejected {
                                    fonts: true,
                                    submission,
                                    error,
                                }),
                            }
                        }
                        Ok(Command::Flush) => match writer.begin_flush() {
                            Ok(receipt) => flush = Some(receipt),
                            Err(error) => publish(Update::Error(error)),
                        },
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
                        for (fonts, pending) in
                            [(false, &mut appearance_pending), (true, &mut fonts_pending)]
                        {
                            if let Some((scheduled, submission)) = *pending
                                && scheduled <= revision
                            {
                                // Failure retains the original coordinator payload for explicit
                                // Flush.
                                if result.is_ok() {
                                    *pending = None;
                                }
                                publish(if fonts {
                                    Update::FontsSaved {
                                        submission,
                                        result: result.clone(),
                                    }
                                } else {
                                    Update::Saved {
                                        submission,
                                        result: result.clone(),
                                    }
                                });
                            }
                        }
                    }
                    if let Some(result) = flush.as_mut().and_then(|receipt| receipt.try_poll()) {
                        if let Err(error) = result {
                            publish(Update::Error(error));
                        }
                        flush = None;
                    }
                }
                // Window Drop is BEST EFFORT, not an NSH pre-close barrier. Capture
                // once; late cleanup may collect the worker but never renews time.
                let deadline = closing_deadline
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .unwrap_or_else(|| Instant::now() + Duration::from_secs(2));
                let mut finalization = writer.begin_finalization(deadline);
                while !finalization.retirement_complete() {
                    let _ = finalization.poll();
                    thread::sleep(Duration::from_millis(4));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            commands,
            latest,
            stop,
            deadline,
        })
    }
    pub(crate) fn take(&self) -> Option<Update> {
        self.latest.try_lock().ok()?.pop_front()
    }
    pub(crate) fn save(&self, submission: u64, value: &SettingsPreferences) -> Result<(), String> {
        self.commands
            .try_send(Command::Save {
                submission,
                preferences: ClientPreferences::new(
                    value.appearance,
                    value.theme_preset,
                    value.locale_override.clone(),
                ),
            })
            .map_err(|e| e.to_string())
    }
    pub(crate) fn save_fonts(&self, submission: u64, fonts: FontPreferences) -> Result<(), String> {
        self.commands
            .try_send(Command::SaveFonts { submission, fonts })
            .map_err(|e| e.to_string())
    }
    pub(crate) fn flush(&self) -> Result<(), String> {
        self.commands
            .try_send(Command::Flush)
            .map_err(|e| e.to_string())
    }
}

impl Drop for Preferences {
    fn drop(&mut self) {
        *self.deadline.lock().unwrap_or_else(|p| p.into_inner()) =
            Some(Instant::now() + Duration::from_secs(2));
        self.stop.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests;
