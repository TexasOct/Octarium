//! Pi catalog: layout, SDK discovery, legacy hydration and captured-byte validation.
use std::{
    io::{BufRead as _, BufReader, Read as _},
    path::{Path, PathBuf},
    sync::Arc,
};

use octarium_agent_protocol::{
    AgentCatalog, AgentCatalogError, CapturedHistory, ModelCatalog, ModelCatalogReader,
    NativeSessionRef, SavedHistory, SavedOpening, SavedSession,
};
use octarium_domain::SessionId;

#[derive(Clone)]
pub struct PiCatalog {
    models: ModelCatalogReader,
    logger: Option<octarium_logging::Logger>,
}
impl Default for PiCatalog {
    fn default() -> Self {
        Self::with_model_reader(Arc::new(|workspace| {
            crate::offline::read_settings(workspace).map(Into::into)
        }))
    }
}
impl PiCatalog {
    /// Injection preserves the native saved-history owner without invoking SDK discovery.
    pub fn with_model_reader(models: ModelCatalogReader) -> Self {
        Self {
            models,
            logger: None,
        }
    }

    pub fn with_logger(mut self, logger: Option<octarium_logging::Logger>) -> Self {
        self.logger = logger;
        self
    }
}
fn corrupt(error: impl std::fmt::Display) -> AgentCatalogError {
    AgentCatalogError::Corrupt {
        detail: error.to_string(),
    }
}
fn io(error: impl std::fmt::Display) -> AgentCatalogError {
    AgentCatalogError::Io {
        detail: error.to_string(),
    }
}
fn file(native: &NativeSessionRef) -> Result<&Path, AgentCatalogError> {
    native.as_file().ok_or(AgentCatalogError::Unsupported)
}

fn header(
    workspace: &Path,
    expected: &SessionId,
    bytes: &[u8],
    captured: bool,
) -> Result<(PathBuf, u32), AgentCatalogError> {
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    let header: serde_json::Value = serde_json::from_slice(line).map_err(corrupt)?;
    if header["type"].as_str() != Some("session") || header["id"].as_str() != Some(&expected.0) {
        return Err(corrupt(
            "Pi session header does not match expected identity",
        ));
    }
    let version = match header.get("version") {
        None => 1,
        Some(value) => value
            .as_u64()
            .ok_or_else(|| corrupt("invalid history format version"))?,
    };
    if captured && version < 3 {
        return Err(AgentCatalogError::UnsupportedFormat {
            detail: "read-only history requires version 3 or later".into(),
        });
    }
    let version =
        u32::try_from(version).map_err(|_| corrupt("history format version is out of range"))?;
    let cwd = header["cwd"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| corrupt("history header has no cwd"))?;
    if cwd.canonicalize().map_err(io)? != workspace.canonicalize().map_err(io)? {
        return Err(AgentCatalogError::Denied {
            detail: "history belongs to another workspace".into(),
        });
    }
    Ok((cwd, version))
}
impl PiCatalog {
    /// The session file an identity names, resolved against today's roots.
    fn session_file(
        &self,
        workspace: &Path,
        identity: &octarium_agent_protocol::NativeSessionIdentity,
    ) -> Result<PathBuf, AgentCatalogError> {
        let recorded = file(&identity.locator)?;
        let deployment = octarium_paths::UserPaths::discover().sessions().to_owned();
        let default = self.storage_root(workspace)?;
        Ok(crate::history::index::resolve_session_file(
            recorded,
            &[deployment.as_path(), default.as_path()],
        ))
    }
}
impl AgentCatalog for PiCatalog {
    fn open_history_pages(
        &self,
        workspace: &Path,
        identity: &octarium_agent_protocol::NativeSessionIdentity,
        limits: octarium_agent_protocol::HistoryOpenLimits,
    ) -> Result<
        Box<dyn octarium_agent_protocol::HistoryPageSource>,
        octarium_agent_protocol::HistoryPageError,
    > {
        self.validate_identity(identity)?;
        crate::history::pages::open_port(
            &self.session_file(workspace, identity)?,
            &identity.session_id,
            workspace,
            limits,
            self.logger.clone(),
        )
    }
    fn supports_history_index(&self) -> bool {
        true
    }
    fn open_history_index(
        &self,
        workspace: &Path,
        identity: &octarium_agent_protocol::NativeSessionIdentity,
        limits: octarium_agent_protocol::HistoryIndexLimits,
    ) -> Result<
        Box<dyn octarium_agent_protocol::HistoryPageSource>,
        octarium_agent_protocol::HistoryPageError,
    > {
        self.validate_identity(identity)?;
        crate::history::pages::open_index_port(
            &self.session_file(workspace, identity)?,
            &identity.session_id,
            workspace,
            limits,
            self.logger.clone(),
        )
    }
    fn validate_identity(
        &self,
        identity: &octarium_agent_protocol::NativeSessionIdentity,
    ) -> Result<(), AgentCatalogError> {
        let path = file(&identity.locator)?;
        if identity.authority.is_some()
            || identity.session_id.0.is_empty()
            || identity.session_id.0.len() > 512
            || identity.session_id.0.chars().any(char::is_control)
            || !path.is_absolute()
            || path.as_os_str().as_encoded_bytes().contains(&0)
            || path.components().any(|part| {
                matches!(
                    part,
                    std::path::Component::ParentDir | std::path::Component::CurDir
                )
            })
        {
            return Err(corrupt("invalid native Pi identity or authority"));
        }
        Ok(())
    }
    fn execution_source(
        &self,
        request: &octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<Option<octarium_agent_protocol::catalog::ExecutionSource>, AgentCatalogError> {
        // Never reinterpret a foreign handle as a fresh Pi session.
        request
            .resume
            .as_ref()
            .map(|native| {
                file(native).map(|path| {
                    octarium_agent_protocol::catalog::ExecutionSource::File(path.to_path_buf())
                })
            })
            .transpose()
    }
    fn execution_file(
        &self,
        workspace: &Path,
        storage: &Path,
        expected: &SessionId,
        explicit: Option<&Path>,
    ) -> Result<Option<PathBuf>, AgentCatalogError> {
        if let Some(path) = explicit {
            return Ok(Some(path.to_path_buf()));
        }
        let default = self.storage_root(workspace)?;
        // A nonexisting default root cannot contain a candidate. Compare existing
        // canonical roots to preserve default-vs-override foreign workspace policy.
        let filter_workspace = match (default.canonicalize(), storage.canonicalize()) {
            (Ok(default), Ok(storage)) => default != storage,
            _ => default != storage,
        };
        let entries = match std::fs::read_dir(storage) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io(error)),
        };
        let mut candidates = std::collections::HashSet::new();
        for entry in entries {
            let path = entry.map_err(io)?.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                continue;
            }
            if !path.metadata().map_err(io)?.is_file() {
                return Err(corrupt("session candidate is not a regular file"));
            }
            let mut line = String::new();
            std::io::BufReader::new(std::fs::File::open(&path).map_err(io)?)
                .take(8193)
                .read_line(&mut line)
                .map_err(io)?;
            if line.len() > 8192 {
                return Err(corrupt("session header exceeds bound"));
            }
            let header = self.source_identity(line.as_bytes())?;
            if &header.session != expected {
                continue;
            }
            if header.workspace.canonicalize().map_err(io)? != workspace {
                if filter_workspace {
                    continue;
                }
                return Err(AgentCatalogError::Denied {
                    detail: "default-root candidate belongs to another project".into(),
                });
            }
            candidates.insert(path.canonicalize().map_err(io)?);
        }
        if candidates.len() > 1 {
            return Err(AgentCatalogError::Conflict {
                detail: "ambiguous existing session identity".into(),
            });
        }
        Ok(candidates.into_iter().next())
    }

    fn source_identity(
        &self,
        prefix: &[u8],
    ) -> Result<octarium_agent_protocol::catalog::SavedSourceIdentity, AgentCatalogError> {
        let raw: serde_json::Value = serde_json::from_slice(prefix).map_err(corrupt)?;
        if !raw.is_object() {
            return Err(corrupt("session header is not an object"));
        }
        let header: crate::history::SessionHeaderWire =
            serde_json::from_value(raw).map_err(corrupt)?;
        if header.record_type.as_deref() != Some("session") {
            return Err(corrupt("invalid session header type"));
        }
        let id = header
            .id
            .filter(|id| !id.is_empty())
            .ok_or_else(|| corrupt("missing session identity"))?;
        let workspace = header
            .cwd
            .map(PathBuf::from)
            .filter(|cwd| cwd.is_absolute())
            .ok_or_else(|| corrupt("missing absolute session cwd"))?;
        Ok(octarium_agent_protocol::catalog::SavedSourceIdentity {
            session: SessionId::new(id),
            workspace,
            format_version: header.version,
        })
    }

    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(crate::history::index::default_session_root(workspace)
            .unwrap_or_else(|| workspace.join(".pi-sessions")))
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        storage_root: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        crate::history::index::discover_sessions(workspace, storage_root)
            .map(|sessions| {
                sessions
                    .into_iter()
                    .map(|summary| SavedSession {
                        native: NativeSessionRef::file(
                            summary
                                .session_file
                                .as_ref()
                                .expect("Pi discovery has file authority"),
                        ),
                        summary,
                        binding: None,
                    })
                    .collect()
            })
            .map_err(io)
    }
    fn open_saved(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        let path = file(native)?;
        // Native storage is read-only; never migrate legacy histories.
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let file = options.open(path).map_err(|error| {
            // Only absence of this exact filename in a fully enumerated parent
            // establishes deletion. A missing mount/root or dangling link does not.
            let absent = error.kind() == std::io::ErrorKind::NotFound
                && path
                    .parent()
                    .and_then(|parent| std::fs::read_dir(parent).ok())
                    .and_then(|entries| {
                        entries
                            .map(|entry| entry.map(|entry| entry.file_name()))
                            .collect::<Result<Vec<_>, _>>()
                            .ok()
                    })
                    .is_some_and(|names| {
                        path.file_name()
                            .is_some_and(|name| !names.iter().any(|known| known == name))
                    });
            if absent {
                AgentCatalogError::SourceMissing {
                    detail: format!("Native session source no longer exists: {}", path.display()),
                }
            } else {
                io(error)
            }
        })?;
        // Read just the captured byte range of the opened file. Do not adopt
        // a history assembled while that file was being modified.
        let metadata = file.metadata().map_err(io)?;
        if !metadata.is_file() {
            return Err(corrupt("session source is not a regular file"));
        }
        let mut reader = BufReader::new(file.take(metadata.len()));
        let mut header_line = Vec::new();
        reader.read_until(b'\n', &mut header_line).map_err(io)?;
        let (_, version) = header(workspace, expected, &header_line, false)?;
        drop(header_line);
        if version < 3 {
            return Err(AgentCatalogError::UnsupportedFormat {
                detail: format!("Pi history version {version} requires native migration"),
            });
        }
        let history = crate::history::saved::read_current_body(path, expected, &mut reader);
        let source = reader.get_ref();
        let after = source.get_ref().metadata().map_err(io)?;
        if metadata.len() != after.len()
            || metadata.modified().map_err(io)? != after.modified().map_err(io)?
        {
            return Err(io("session source changed during opening; retry"));
        }
        let history = history.map_err(|error| {
            if let Some(read) = error.downcast_ref::<std::io::Error>()
                && read.kind() != std::io::ErrorKind::InvalidData
            {
                return io(read);
            }
            corrupt(error)
        })?;
        if source.limit() != 0 {
            return Err(io("session source ended before the captured length"));
        }
        Ok(SavedOpening {
            session: expected.clone(),
            native: native.clone(),
            binding: None,
            history: history.into(),
        })
    }
    fn model_catalog(&self, workspace: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        (self.models)(workspace).map_err(io)
    }
    fn read_captured(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &NativeSessionRef,
        bytes: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        let path = file(native)?;
        let (recorded_workspace, format_version) = header(workspace, expected, bytes, true)?;
        let history = crate::history::saved::read_saved_history_snapshot(path, expected, bytes)
            .map_err(corrupt)?
            .into();
        Ok(CapturedHistory {
            recorded_workspace,
            format_version,
            history,
        })
    }
    fn validate_captured(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &NativeSessionRef,
        bytes: &[u8],
    ) -> Result<octarium_agent_protocol::CapturedHistorySource, AgentCatalogError> {
        file(native)?;
        let (recorded_workspace, format_version) = header(workspace, expected, bytes, true)?;
        Ok(octarium_agent_protocol::CapturedHistorySource {
            recorded_workspace,
            format_version,
        })
    }
    fn retained_history(
        &self,
        entries: &[octarium_domain::session::history::EntryMeta],
        leaf: Option<String>,
    ) -> Result<octarium_domain::session::history::HistoryBatch, AgentCatalogError> {
        Ok(crate::history::entry::decode_history_batch(
            serde_json::json!({ "entries": entries.iter().map(|entry| &entry.raw).collect::<Vec<_>>(), "leafId": leaf }),
        ))
    }
    fn read_child_history(
        &self,
        expected: &SessionId,
        native: &NativeSessionRef,
        bytes: &[u8],
        execution_leaf: Option<&str>,
    ) -> Result<octarium_domain::session::history::HistoryBatch, AgentCatalogError> {
        let path = native.as_file().ok_or(AgentCatalogError::Unsupported)?;
        let records =
            crate::history::saved::read_saved_snapshot_records(expected, bytes).map_err(io)?;
        let leaf = execution_leaf
            .or_else(|| records.iter().rev().find_map(|entry| entry["id"].as_str()))
            .map(str::to_owned);
        crate::history::entry::validate_child_history_records(&records, leaf.as_deref())
            .map_err(corrupt)?;
        let saved =
            crate::history::saved::hydrate_records(path, expected, records, leaf.as_deref())
                .map_err(io)?;
        saved
            .batch
            .child_ancestry()
            .map_err(|detail| AgentCatalogError::Corrupt { detail })
    }
    fn native_ref(&self, _workspace: &Path, path: &Path) -> Option<NativeSessionRef> {
        Some(NativeSessionRef::file(path))
    }
}
impl From<crate::history::saved::SavedHistory> for SavedHistory {
    fn from(value: crate::history::saved::SavedHistory) -> Self {
        Self {
            batch: value.batch,
            selection: value.selection.into(),
            observation: value.observation,
        }
    }
}
impl From<crate::offline::OfflineSettings> for ModelCatalog {
    fn from(value: crate::offline::OfflineSettings) -> Self {
        Self {
            models: value.models.into_iter().map(Into::into).collect(),
            capabilities: value
                .capabilities
                .into_iter()
                .map(|c| octarium_agent_protocol::ModelCapabilities {
                    model: c.model.into(),
                    levels: c.levels.into_iter().map(Into::into).collect(),
                    default_thinking: c.default_thinking.into(),
                    continuation_thinking: c.continuation_thinking.into(),
                    virtual_model: c.is_virtual,
                })
                .collect(),
            default: octarium_agent_protocol::ModelDefaults {
                model: value.default.model.map(Into::into),
                thinking: value.default.thinking.map(Into::into),
            },
        }
    }
}

#[cfg(test)]
mod tests;
