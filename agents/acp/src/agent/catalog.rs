//! ACP discovery is initialize/list only. Loading is an execution effect and is
//! admitted by the normal reserved-runtime path, never an opening worker.
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use octarium_agent_protocol::{catalog::ExecutionSource, *};
use octarium_domain::{
    SessionId,
    session::{
        catalog::{RuntimeState, SessionSummary},
        history::{EntryMeta, HistoryBatch},
    },
};
use sha2::{Digest, Sha256};

use crate::protocol::{
    self as acp, AcpAgentConfig,
    schema::{ProtocolVersion, v1::*},
};

use super::Product;

#[derive(Clone)]
/// Catalog with a captured process and storage authority shared with its host.
pub struct Catalog {
    product: Product,
    config: AcpAgentConfig,
    authority: PathBuf,
    scope: String,
    process_error: Option<String>,
    /// Missing variables cannot be represented by SDK child overrides. Refuse
    /// authority drift before spawning instead of inheriting a newly set value.
    absent_environment: Vec<&'static str>,
}
impl Catalog {
    pub fn new(product: Product, mut config: AcpAgentConfig) -> Self {
        let mut absent_environment = Vec::new();
        for key in product.authority_environment() {
            if config.environment().contains_key(*key) {
                continue;
            }
            match std::env::var(*key) {
                Ok(value) => config = config.env(*key, value),
                Err(_) => absent_environment.push(*key),
            }
        }
        // Resolve the executable once using the captured search path. A later
        // process cwd/PATH must not silently select a different server.
        let resolved = resolve_command(
            config.command(),
            config.environment().get("PATH").map(String::as_str),
        );
        let process_error = resolved.as_ref().err().cloned();
        if let Ok(command) = resolved {
            config = AcpAgentConfig::new(command)
                .args(config.arguments().iter().cloned())
                .envs(config.environment().clone());
        }
        let env = config.environment();
        let home = product
            .home_variable()
            .and_then(|variable| {
                env.get(variable)
                    .map(PathBuf::from)
                    .or_else(|| std::env::var_os(variable).map(PathBuf::from))
            })
            .or_else(|| home_directory(env, product.home()))
            .unwrap_or_default();
        let authority = canonical_location(&home);
        // Spawn against the captured physical root, not a symlink alias which
        // can later select another store under the same persisted locator.
        if let Some(variable) = product.home_variable()
            && authority.is_absolute()
            && let Some(value) = authority.to_str()
        {
            config = config.env(variable, value);
            absent_environment.retain(|key| *key != variable);
        }
        let env = config.environment();
        // Never put executable arguments, environment values or credentials in
        // persisted locators. Capture effective process authority in a digest.
        let ambient: Vec<_> = product
            .authority_environment()
            .iter()
            .map(|key| {
                (
                    *key,
                    env.get(*key).cloned().or_else(|| std::env::var(*key).ok()),
                )
            })
            .collect();
        let bytes = serde_json::to_vec(&(&config, &authority, ambient))
            .expect("ACP configuration serialization");
        let scope = format!("{:x}", Sha256::digest(bytes));
        Self {
            product,
            config,
            authority,
            scope,
            process_error,
            absent_environment,
        }
    }
    /// Native namespace and provenance of the registered product.
    pub(super) fn product_key(&self) -> &'static str {
        self.product.key()
    }
    pub(super) fn process_config(&self) -> Result<AcpAgentConfig, AgentCatalogError> {
        if let Some(detail) = &self.process_error {
            return Err(invalid(detail));
        }
        if self
            .absent_environment
            .iter()
            .any(|key| std::env::var_os(key).is_some())
        {
            return Err(invalid(
                "ACP process environment changed since registration",
            ));
        }
        let current_authority = canonical_location(&self.authority);
        if current_authority != self.authority {
            return Err(invalid("ACP storage authority changed since registration"));
        }
        Ok(self.config.clone())
    }
    pub(super) fn history_scope(&self) -> String {
        format!("acp-history:{}", self.scope)
    }
    pub(super) fn identity(
        &self,
        workspace: &Path,
        remote: &str,
    ) -> Result<NativeSessionIdentity, AgentCatalogError> {
        if remote.trim().is_empty()
            || remote.len() > 4096
            || !workspace.is_absolute()
            || !self.authority.is_absolute()
        {
            return Err(invalid("Invalid ACP native session identity"));
        }
        let value = serde_json::to_string(&(1u8, &self.scope, workspace, remote))
            .map_err(|_| invalid("Invalid ACP locator"))?;
        Ok(NativeSessionIdentity::new(
            SessionId::new(remote),
            NativeSessionRef::opaque(self.product.key(), value),
        )
        .with_authority(self.authority.clone()))
    }
    pub(super) fn decode(
        &self,
        native: &NativeSessionRef,
    ) -> Result<(PathBuf, String), AgentCatalogError> {
        let NativeSessionRef::Opaque { namespace, value } = native else {
            return Err(invalid("ACP requires its own opaque locator"));
        };
        if namespace != self.product.key() || value.len() > 16384 {
            return Err(invalid("Foreign ACP locator"));
        }
        let (version, scope, workspace, remote): (u8, String, PathBuf, String) =
            serde_json::from_str(value).map_err(|_| invalid("Invalid ACP locator"))?;
        if version != 1
            || scope != self.scope
            || self.identity(&workspace, &remote)?.locator != *native
        {
            return Err(invalid(
                "ACP locator belongs to a different process authority",
            ));
        }
        Ok((workspace, remote))
    }
}
fn invalid(detail: &str) -> AgentCatalogError {
    AgentCatalogError::Denied {
        detail: detail.into(),
    }
}

fn home_directory(environment: &BTreeMap<String, String>, directory: &str) -> Option<PathBuf> {
    environment
        .get("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .map(|home| home.join(directory))
}

/// Resolve existing ancestors too: a not-yet-created product directory must
/// not leave its symlinked home directory as mutable process authority.
fn canonical_location(path: &Path) -> PathBuf {
    if let Ok(path) = path.canonicalize() {
        return path;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent != path => canonical_location(parent).join(name),
        _ => path.to_path_buf(),
    }
}

fn resolve_command(command: &Path, path: Option<&str>) -> Result<PathBuf, String> {
    let candidates = if command.components().count() > 1 || command.is_absolute() {
        vec![command.to_path_buf()]
    } else {
        path.map(std::env::split_paths)
            .into_iter()
            .flatten()
            .map(|base| base.join(command))
            .collect()
    };
    candidates
        .into_iter()
        .find_map(|candidate| {
            let canonical = candidate.canonicalize().ok()?;
            let metadata = canonical.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o111 == 0 {
                    return None;
                }
            }
            Some(canonical)
        })
        .ok_or_else(|| "ACP executable could not be resolved at registration".into())
}

impl AgentCatalog for Catalog {
    fn requires_runtime_history(&self, _: &SessionId) -> bool {
        true
    }
    fn resume_saved_on_open(&self, _: &SessionId) -> bool {
        true
    }
    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(workspace.join(".octarium").join(self.product.key()))
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        _: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let workspace = workspace
            .canonicalize()
            .map_err(|e| AgentCatalogError::Io {
                detail: e.to_string(),
            })?;
        let rows = list(self.process_config()?, workspace.clone())?;
        rows.into_iter()
            .filter(|row| row.cwd.canonicalize().ok().as_ref() == Some(&workspace))
            .map(|row| {
                let identity = self.identity(&workspace, &row.session_id.to_string())?;
                let last_activity = row
                    .updated_at
                    .as_deref()
                    .and_then(|value| value.parse::<jiff::Timestamp>().ok())
                    .and_then(|value| u64::try_from(value.as_millisecond()).ok())
                    .unwrap_or(0);
                Ok(SavedSession {
                    summary: SessionSummary {
                        id: identity.session_id,
                        session_file: None,
                        workspace_root: workspace.clone(),
                        name: row.title.clone(),
                        name_display: row.title.map(Into::into),
                        first_message: None,
                        last_activity,
                        runtime_state: RuntimeState::Dormant,
                        unread_activity: false,
                    },
                    native: identity.locator,
                    binding: None,
                })
            })
            .collect()
    }
    fn saved_identity(
        &self,
        saved: &SavedSession,
    ) -> Result<NativeSessionIdentity, AgentCatalogError> {
        let (workspace, remote) = self.decode(&saved.native)?;
        let identity = self.identity(&workspace, &remote)?;
        if identity.session_id != saved.summary.id || workspace != saved.summary.workspace_root {
            return Err(invalid("ACP discovery identity mismatch"));
        }
        Ok(identity)
    }
    fn validate_identity(&self, identity: &NativeSessionIdentity) -> Result<(), AgentCatalogError> {
        let (workspace, remote) = self.decode(&identity.locator)?;
        if self.identity(&workspace, &remote)? != *identity {
            return Err(invalid("ACP native identity mismatch"));
        }
        Ok(())
    }
    fn execution_source(
        &self,
        request: &AgentLaunchRequest,
    ) -> Result<Option<ExecutionSource>, AgentCatalogError> {
        let Some(native) = &request.resume else {
            return Ok(None);
        };
        let (workspace, remote) = self.decode(native)?;
        if workspace != request.workspace || request.session.0 != remote {
            return Err(invalid("ACP execution workspace or session mismatch"));
        }
        // Workspace is not part of the exclusion key: one exact remote session
        // cannot be loaded concurrently through different workspace aliases.
        Ok(Some(ExecutionSource::Opaque {
            namespace: self.product.key().into(),
            key: serde_json::to_string(&(&self.scope, remote)).expect("ACP identity serialization"),
        }))
    }
    fn open_saved(
        &self,
        _: &Path,
        _: &SessionId,
        _: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        Err(AgentCatalogError::Unsupported)
    }
    fn read_captured(
        &self,
        _: &Path,
        _: &SessionId,
        _: &NativeSessionRef,
        _: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        Err(AgentCatalogError::Unsupported)
    }
    fn model_catalog(&self, _: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        Ok(ModelCatalog::default())
    }
    fn retained_history(
        &self,
        entries: &[EntryMeta],
        leaf: Option<String>,
    ) -> Result<HistoryBatch, AgentCatalogError> {
        crate::history::retained(entries, leaf)
    }
}

#[cfg(test)]
mod tests;

fn list(config: AcpAgentConfig, workspace: PathBuf) -> Result<Vec<SessionInfo>, AgentCatalogError> {
    futures_lite::future::block_on(async move {
        let (stdin, stdout, mut stderr, child) = acp::AcpAgent::new(config)
            .spawn_process()
            .map_err(|e| AgentCatalogError::Io {
                detail: e.to_string(),
            })?;
        let mut process = crate::process::Process::new(child);
        let driver = acp::Client.builder().connect_with(
            acp::ByteStreams::new(stdin, stdout),
            async move |cx| {
                let initialized = cx
                    .send_request(
                        InitializeRequest::new(ProtocolVersion::V1).client_capabilities(
                            ClientCapabilities::new().session(
                                ClientSessionCapabilities::new().config_options(
                                    SessionConfigOptionsCapabilities::new()
                                        .boolean(BooleanConfigOptionCapabilities::new()),
                                ),
                            ),
                        ),
                    )
                    .block_task()
                    .await?;
                if initialized
                    .agent_capabilities
                    .session_capabilities
                    .list
                    .is_none()
                {
                    return Ok(Vec::new());
                }
                let mut rows = Vec::new();
                let mut ids = HashSet::new();
                let mut cursors = HashSet::new();
                let mut cursor = None;
                let mut bytes = 0usize;
                for _ in 0..128 {
                    let page = cx
                        .send_request(
                            ListSessionsRequest::new()
                                .cwd(workspace.clone())
                                .cursor(cursor),
                        )
                        .block_task()
                        .await?;
                    bytes = bytes.saturating_add(
                        serde_json::to_vec(&page)
                            .map_err(acp::Error::into_internal_error)?
                            .len(),
                    );
                    if rows.len().saturating_add(page.sessions.len()) > 4096
                        || bytes > 8 * 1024 * 1024
                    {
                        return Err(acp::Error::internal_error()
                            .data("ACP session listing exceeds capacity"));
                    }
                    for row in page.sessions {
                        if !ids.insert(row.session_id.to_string()) {
                            return Err(acp::Error::internal_error()
                                .data("ACP session listing repeated an identity"));
                        }
                        rows.push(row);
                    }
                    let Some(next) = page.next_cursor else {
                        return Ok(rows);
                    };
                    if next.len() > 4096 || !cursors.insert(next.clone()) {
                        return Err(acp::Error::internal_error()
                            .data("ACP session listing cursor is invalid or repeated"));
                    }
                    cursor = Some(next);
                }
                Err(acp::Error::internal_error().data("ACP session listing page limit exceeded"))
            },
        );
        let result = futures_lite::future::race(
            async {
                driver.await.map_err(|e| AgentCatalogError::Io {
                    detail: e.to_string(),
                })
            },
            futures_lite::future::race(
                async {
                    let _ =
                        futures_lite::io::copy(&mut stderr, &mut futures_lite::io::sink()).await;
                    std::future::pending::<Result<Vec<SessionInfo>, AgentCatalogError>>().await
                },
                async {
                    async_io::Timer::after(Duration::from_secs(30)).await;
                    Err(AgentCatalogError::Io {
                        detail: "ACP session listing timed out".into(),
                    })
                },
            ),
        )
        .await;
        process.reap().await.map_err(|e| AgentCatalogError::Io {
            detail: format!("ACP catalog process wait failed: {e}"),
        })?;
        result
    })
}
