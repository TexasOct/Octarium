//! Shared lazy identity for the user-managed Node and Pi installation.
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct LaunchSpec {
    pub executable: PathBuf,
    pub prefix: Vec<OsString>,
}
impl LaunchSpec {
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        command.args(&self.prefix);
        command
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct ResolvedRuntime {
    pub node: PathBuf,
    pub package: PathBuf,
    pub entrypoint: PathBuf,
    pub node_version: String,
    pub pi_version: String,
    pub pi_ai_version: String,
}
impl ResolvedRuntime {
    pub fn launch(&self) -> LaunchSpec {
        LaunchSpec {
            executable: self.node.clone(),
            prefix: vec![self.entrypoint.as_os_str().to_owned()],
        }
    }
    pub fn helper_command(&self) -> Command {
        let mut command = Command::new(&self.node);
        command.env("OCTARIUM_PI_SDK_PATH", &self.package);
        command
    }
}
/// Captured policy: tests pass values without mutating process environment.
#[derive(Clone, Debug)]
pub struct RuntimeOptions {
    pub executable: PathBuf,
    pub node: Option<OsString>,
    pub pi: Option<OsString>,
    pub sdk: Option<OsString>,
    pub path: OsString,
    /// Extra directories to search for a bare command name.
    ///
    /// A packaged app inherits a minimal `PATH`, so the caller supplies the
    /// home-relative install directories derived by `octarium-paths`.
    pub search: Vec<PathBuf>,
}
impl RuntimeOptions {
    pub fn capture() -> Result<Self, String> {
        Ok(Self {
            executable: std::env::current_exe().map_err(|e| e.to_string())?,
            node: std::env::var_os("OCTARIUM_NODE_PATH"),
            pi: std::env::var_os("OCTARIUM_PI_PATH"),
            sdk: std::env::var_os("OCTARIUM_PI_SDK_PATH")
                .or_else(|| std::env::var_os("PI_PACKAGE_DIR")),
            path: std::env::var_os("PATH").unwrap_or_default(),
            search: octarium_paths::UserPaths::discover().bin_directories(),
        })
    }
}
fn find_executable(value: &OsStr, path: &OsStr, search: &[PathBuf]) -> Result<PathBuf, String> {
    let input = Path::new(value);
    let candidates = if input.components().count() > 1 || input.is_absolute() {
        vec![input.to_path_buf()]
    } else {
        let mut candidates: Vec<PathBuf> = std::env::split_paths(path)
            .map(|dir| dir.join(input))
            .collect();
        candidates.extend(search.iter().map(|dir| dir.join(input)));
        candidates
    };
    for candidate in candidates {
        if candidate.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if candidate
                    .metadata()
                    .map_err(|e| e.to_string())?
                    .permissions()
                    .mode()
                    & 0o111
                    == 0
                {
                    continue;
                }
            }
            return candidate.canonicalize().map_err(|e| e.to_string());
        }
    }
    Err(format!(
        "Runtime executable {value:?} is missing or not executable; install it so that it is on PATH"
    ))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolutionError {
    NotInstalled(String),
    Incompatible(String),
    Other(String),
}
impl std::fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInstalled(detail) | Self::Incompatible(detail) | Self::Other(detail) => {
                f.write_str(detail)
            }
        }
    }
}
impl std::error::Error for ResolutionError {}

pub fn resolve(options: &RuntimeOptions) -> Result<ResolvedRuntime, String> {
    resolve_checked(options).map_err(|error| error.to_string())
}
fn resolve_checked(options: &RuntimeOptions) -> Result<ResolvedRuntime, ResolutionError> {
    let node = find_executable(
        options.node.as_deref().unwrap_or(OsStr::new("node")),
        &options.path,
        &options.search,
    )
    .map_err(ResolutionError::NotInstalled)?;
    let mut command = Command::new(&node);
    command
        .args([
            "--input-type=module",
            "--eval",
            crate::assets::OFFLINE_SETTINGS,
            "--",
            "--runtime",
        ])
        .env("PATH", &options.path)
        .env_remove("OCTARIUM_PI_PATH")
        .env_remove("OCTARIUM_PI_SDK_PATH")
        .env_remove("PI_PACKAGE_DIR");
    if let Some(sdk) = &options.sdk {
        command.env("OCTARIUM_PI_SDK_PATH", sdk);
    }
    if let Some(pi) = &options.pi {
        command.env(
            "OCTARIUM_PI_PATH",
            find_executable(pi, &options.path, &options.search)
                .map_err(ResolutionError::NotInstalled)?,
        );
    }
    let output = crate::offline::run_command(command).map_err(|e| {
        ResolutionError::Incompatible(format!("Invalid Pi runtime (Node {}): {e}", node.display()))
    })?;
    let mut runtime: ResolvedRuntime = serde_json::from_slice(&output)
        .map_err(|e| ResolutionError::Incompatible(format!("Invalid runtime probe: {e}")))?;
    runtime.node = node;
    Ok(runtime)
}
/// First actual use resolves once; both live and offline retain the same result.
static RUNTIME: OnceLock<Result<ResolvedRuntime, ResolutionError>> = OnceLock::new();
pub fn resolution_known() -> bool {
    RUNTIME.get().is_some()
}
/// Read cached facts only. Identity/UI callers must never initialize discovery.
pub fn cached() -> Option<Result<&'static ResolvedRuntime, &'static ResolutionError>> {
    RUNTIME.get().map(Result::as_ref)
}
pub fn shared() -> Result<&'static ResolvedRuntime, String> {
    RUNTIME
        .get_or_init(|| {
            RuntimeOptions::capture()
                .map_err(ResolutionError::Other)
                .and_then(|options| resolve_checked(&options))
        })
        .as_ref()
        .map_err(ToString::to_string)
}

#[cfg(all(test, unix))]
mod tests;
