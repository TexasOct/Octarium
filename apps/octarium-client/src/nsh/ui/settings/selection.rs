//! Frontend preference selection and correlated save feedback. The background
//! writer remains in the controller; this owner never performs storage IO.
use octarium_domain::settings::{appearance::AppearancePreference, fonts::FontTarget};
use octarium_ui_settings::{SettingsIntent, SettingsState};

use crate::nsh::controller::preferences::{Preferences, Update};

#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) state: SettingsState,
    pub(crate) loaded: bool,
    pub(crate) unsaved: bool,
    pub(crate) submission: u64,
    admitted: Option<u64>,
    pub(crate) fonts_unsaved: bool,
    pub(crate) fonts_error: Option<String>,
    fonts_submission: u64,
    fonts_admitted: Option<u64>,
}

impl Selection {
    pub(crate) fn select(&mut self, value: AppearancePreference, worker: Option<&Preferences>) {
        let Some(next) = self.submission.checked_add(1) else {
            self.state
                .save_failed("Preference submission sequence exhausted".into());
            return;
        };
        if self
            .state
            .select(SettingsIntent::Appearance(value))
            .is_some()
        {
            self.unsaved = true;
            self.submission = next;
            if self.loaded {
                self.schedule(worker);
            }
        }
    }
    fn schedule(&mut self, worker: Option<&Preferences>) {
        match worker
            .ok_or_else(|| "Preference worker is unavailable".into())
            .and_then(|w| w.save(self.submission, self.state.preferences()))
        {
            Ok(()) => {
                self.admitted = Some(self.submission);
                self.state.error = None;
            }
            Err(error) => self.state.save_failed(error),
        }
    }
    /// A refused Save has no retained writer payload; retry that exact choice.
    /// An admitted failed write instead retries the original revision by Flush.
    pub(crate) fn retry(&mut self, worker: Option<&Preferences>) {
        if !self.loaded || !self.unsaved || self.state.is_closing() {
            return;
        }
        if self.admitted == Some(self.submission) {
            if let Err(error) = worker
                .ok_or_else(|| "Preference worker is unavailable".to_owned())
                .and_then(Preferences::flush)
            {
                self.state.save_failed(error);
            }
        } else {
            self.schedule(worker);
        }
    }

    pub(crate) fn select_font(
        &mut self,
        target: FontTarget,
        family: Option<String>,
        worker: Option<&Preferences>,
    ) {
        self.select_fonts(SettingsIntent::Font(target, family), worker);
    }

    pub(crate) fn reset_fonts(&mut self, worker: Option<&Preferences>) {
        self.select_fonts(SettingsIntent::ResetFonts, worker);
    }

    fn select_fonts(&mut self, intent: SettingsIntent, worker: Option<&Preferences>) {
        let Some(next) = self.fonts_submission.checked_add(1) else {
            self.fonts_error = Some("Font submission sequence exhausted".into());
            return;
        };
        if self.state.select(intent).is_none() {
            if !self.state.is_closing() {
                self.fonts_error = Some(
                    "Enter a font family of at most 256 bytes without control characters.".into(),
                );
            }
            return;
        }
        self.fonts_submission = next;
        self.fonts_unsaved = true;
        self.fonts_error = None;
        if self.loaded {
            self.schedule_fonts(worker);
        }
    }
    fn schedule_fonts(&mut self, worker: Option<&Preferences>) {
        match worker
            .ok_or_else(|| "Preference worker is unavailable".to_owned())
            .and_then(|w| {
                w.save_fonts(
                    self.fonts_submission,
                    self.state.preferences().fonts.clone(),
                )
            }) {
            Ok(()) => {
                self.fonts_admitted = Some(self.fonts_submission);
                self.fonts_error = None;
            }
            Err(error) => self.fonts_error = Some(error),
        }
    }
    pub(crate) fn retry_fonts(&mut self, worker: Option<&Preferences>) {
        if !self.loaded || !self.fonts_unsaved || self.state.is_closing() {
            return;
        }
        if self.fonts_admitted == Some(self.fonts_submission) {
            if let Err(error) = worker
                .ok_or_else(|| "Preference worker is unavailable".to_owned())
                .and_then(Preferences::flush)
            {
                self.fonts_error = Some(error);
            }
        } else {
            self.schedule_fonts(worker);
        }
    }

    pub(crate) fn apply(&mut self, update: Update, worker: Option<&Preferences>) {
        match update {
            Update::Loaded(loaded) => {
                self.state.adopt(loaded);
                self.loaded = true;
                if self.unsaved {
                    self.schedule(worker);
                }
                if self.fonts_unsaved {
                    self.schedule_fonts(worker);
                }
            }
            Update::FontsSaved { submission, result } if submission == self.fonts_submission => {
                match result {
                    Ok(()) => {
                        self.fonts_unsaved = false;
                        self.fonts_error = None;
                    }
                    Err(error) => self.fonts_error = Some(error),
                }
            }
            Update::Rejected {
                fonts: true,
                submission,
                error,
            } if submission == self.fonts_submission => {
                self.fonts_admitted = None;
                self.fonts_error = Some(error);
            }
            Update::Rejected {
                fonts: false,
                submission,
                error,
            } if submission == self.submission => {
                self.admitted = None;
                self.state.save_failed(error);
            }
            Update::Saved { submission, result } if submission == self.submission => match result {
                Ok(()) => {
                    self.unsaved = false;
                    self.state.error = None;
                }
                Err(error) => self.state.save_failed(error),
            },
            Update::Error(error) => {
                self.fonts_error = Some(error.clone());
                self.state.save_failed(error);
            }
            Update::Saved { .. } | Update::FontsSaved { .. } | Update::Rejected { .. } => {}
        }
    }
}
