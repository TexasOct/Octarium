//! Live client-preference writes for the activated client-state document.
//!
//! The activated `client-state-v4.json` is the authority for appearance, theme
//! preset and locale override after migration. The UI changes those preferences
//! while the application runs, so this module provides the one write path that
//! re-reads the activated pair, applies the change, revalidates it, and
//! atomically replaces the same client document.
//!
//! The write is deliberately narrow:
//!
//! - it never creates a new generation and never publishes an activation
//!   manifest;
//! - it never writes `backend-state-v1.json`, so the backend registry stays the
//!   owner of its own document;
//! - it never writes the legacy `ui-metadata.json`, which stays the untouched
//!   rollback snapshot;
//! - the validated-pair invariant is preserved: the backend document is read
//!   and the client document is validated against it before any write, so a
//!   stale generation or an invalid document cannot be partially adopted.

use std::fs;
use std::io::Read;
use std::path::Path;

use minipi_domain::settings::appearance::{AppearancePreference, ThemePreset};

use super::activation::SplitStorePaths;
use super::backend_state::BackendStateV1;
use super::client_state::{ClientStateError, ClientStateV4};
use super::migration::{MigrationError, write_client_state_atomic};
use super::store::MAX_METADATA_BYTES;

/// The client-owned preferences this module persists.
///
/// These three fields are the whole surface: they are client-global (not
/// backend-scoped) and were historically stored in the legacy `UiStateV3`
/// document. Layout, selection, ordering and drafts stay with their own
/// owners.
#[derive(Clone, Debug, PartialEq)]
pub struct ClientPreferences {
    pub appearance: AppearancePreference,
    pub theme_preset: ThemePreset,
    /// The persisted locale tag, or `None` for the System default.
    pub locale_override: Option<String>,
}

impl ClientPreferences {
    pub fn new(
        appearance: AppearancePreference,
        theme_preset: ThemePreset,
        locale_override: Option<String>,
    ) -> Self {
        Self {
            appearance,
            theme_preset,
            locale_override,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClientPreferenceError {
    /// No activation manifest is published, or the generation directory is
    /// missing, so there is nowhere to write.
    NotActivated,
    /// The client document failed version, generation, locale or registry
    /// validation.
    Client(ClientStateError),
    /// The document could not be read or written.
    Io(String),
    /// The read document did not decode, or could not be encoded for the write.
    Encoding(String),
}

impl std::fmt::Display for ClientPreferenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotActivated => formatter.write_str("no activated client-state document"),
            Self::Client(error) => write!(formatter, "client-state validation failed: {error}"),
            Self::Io(detail) => write!(formatter, "client-state I/O failed: {detail}"),
            Self::Encoding(detail) => {
                write!(formatter, "client-state encoding failed: {detail}")
            }
        }
    }
}

impl std::error::Error for ClientPreferenceError {}

impl From<ClientStateError> for ClientPreferenceError {
    fn from(error: ClientStateError) -> Self {
        Self::Client(error)
    }
}

impl From<MigrationError> for ClientPreferenceError {
    fn from(error: MigrationError) -> Self {
        match error {
            MigrationError::Io(detail) => Self::Io(detail),
            MigrationError::Encoding(detail) => Self::Encoding(detail),
            other => Self::Encoding(other.to_string()),
        }
    }
}

/// Reads and rewrites the activated client document for one generation.
///
/// Both the store and its [`ClientPreferences`] load share the validated-pair
/// invariant: the backend document is read first, then the client document is
/// validated against it. A write applies the change to a fully loaded,
/// validated document, so a partial or invalid file is never overwritten with
/// fabricated defaults.
#[derive(Clone, Debug)]
pub struct ClientPreferenceStore {
    paths: SplitStorePaths,
    generation: String,
}

impl ClientPreferenceStore {
    pub fn new(paths: SplitStorePaths, generation: impl Into<String>) -> Self {
        Self {
            paths,
            generation: generation.into(),
        }
    }

    pub fn generation(&self) -> &str {
        &self.generation
    }

    pub fn client_state_path(&self) -> std::path::PathBuf {
        self.paths.client_state_path(&self.generation)
    }

    /// Load and validate the activated client preferences.
    ///
    /// This reads the pair and rejects an unsupported version, a generation
    /// mismatch or an invalid locale before returning anything, so a caller
    /// cannot hydrate from a partial document.
    pub fn load(&self) -> Result<ClientPreferences, ClientPreferenceError> {
        let client = self.read_validated_client()?;
        Ok(ClientPreferences::new(
            client.appearance,
            client.theme_preset,
            client.locale_override,
        ))
    }

    /// Apply the given preferences to the activated client document.
    ///
    /// The existing document is loaded and validated against the backend
    /// document, the three client-global fields are replaced, the result is
    /// revalidated, and the same `client-state-v4.json` is atomically replaced.
    /// Every other field (selection, ordering and snapshots) retains its value
    /// from the document read for this write.
    pub fn apply(
        &self,
        preferences: &ClientPreferences,
    ) -> Result<ClientPreferences, ClientPreferenceError> {
        let mut client = self.read_validated_client()?;
        client.appearance = preferences.appearance;
        client.theme_preset = preferences.theme_preset;
        client.locale_override = preferences.locale_override.clone();
        // Revalidate the candidate against the backend registry before the
        // write, so a caller cannot durably publish an invalid locale.
        let backend = self.read_backend()?;
        client.validate_against_registry(&backend)?;
        write_client_state_atomic(&self.client_state_path(), &client)?;
        Ok(preferences.clone())
    }

    fn read_validated_client(&self) -> Result<ClientStateV4, ClientPreferenceError> {
        let backend = self.read_backend()?;
        let client: ClientStateV4 = read_document(&self.client_state_path())?;
        if client.generation != self.generation || backend.generation != self.generation {
            return Err(ClientPreferenceError::Encoding(
                "activated generation does not match the client document".to_owned(),
            ));
        }
        client.validate_against_registry(&backend)?;
        Ok(client)
    }

    fn read_backend(&self) -> Result<BackendStateV1, ClientPreferenceError> {
        let path = self.paths.backend_state_path(&self.generation);
        if !path.exists() {
            return Err(ClientPreferenceError::NotActivated);
        }
        let backend: BackendStateV1 = read_document(&path)?;
        backend
            .validate()
            .map_err(|error| ClientPreferenceError::Encoding(error.to_string()))?;
        Ok(backend)
    }
}

fn read_document<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, ClientPreferenceError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ClientPreferenceError::NotActivated);
        }
        Err(error) => return Err(ClientPreferenceError::Io(error.to_string())),
    };
    if file
        .metadata()
        .map_err(|error| ClientPreferenceError::Io(error.to_string()))?
        .len()
        > MAX_METADATA_BYTES as u64
    {
        return Err(ClientPreferenceError::Encoding(format!(
            "{} exceeds {MAX_METADATA_BYTES} bytes",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.take(MAX_METADATA_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| ClientPreferenceError::Io(error.to_string()))?;
    if bytes.len() > MAX_METADATA_BYTES {
        return Err(ClientPreferenceError::Encoding(format!(
            "{} exceeds {MAX_METADATA_BYTES} bytes",
            path.display()
        )));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| ClientPreferenceError::Encoding(error.to_string()))
}
