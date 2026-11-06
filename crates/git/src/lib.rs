//! Headless Git controller over installed Git, shared by the local backend
//! and its clients' host adapters. Calls are blocking: execute on a host
//! background worker, never in GPUI render/update. A controller is bound to one
//! canonical workspace directory and serializes operations with Busy admission
//! (no unbounded internal queue). It does not register workspaces.
mod diff;
mod mutation;
mod parse;
mod process;

#[cfg(test)]
mod tests;

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, TryLockError},
    time::SystemTime,
};

use octarium_api::{
    error::{BackendError, ErrorCode},
    git::{
        GitBranch, GitMutation, GitMutationReceipt, GitObservation, GitRemote, GitRepository,
        GitSnapshot, GitStatus, GitWorktree,
    },
    identity::{ResourceKey, ServiceId, WorkspaceKey, allocate_service_id},
};
use process::Operation;
pub use process::{GitCancellation, GitOptions};

pub struct GitController {
    service: ServiceId,
    workspace: WorkspaceKey,
    repository: GitRepository,
    options: GitOptions,
    revision: Mutex<u64>,
    binding_identity: [(u64, u64); 3],
}

impl GitController {
    /// `root` comes from the host's registered project/workspace, not cwd.
    /// A subdirectory binding scopes changed paths but not refs/worktrees.
    pub fn open(
        workspace: WorkspaceKey,
        root: impl AsRef<Path>,
        options: GitOptions,
        cancel: &GitCancellation,
    ) -> Result<Self, BackendError> {
        if options.output_limit == 0 || options.timeout.is_zero() {
            return Err(process::invalid("Git limits must be positive"));
        }
        let root = canonical_directory(root.as_ref())?;
        let op = Operation::new(&options, cancel);
        let capability = op.run(&root, &process::arguments(&["--version"]), &[])?;
        if capability.code != Some(0) {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                format!(
                    "installed Git lacks required no-lazy-fetch support: {}",
                    String::from_utf8_lossy(&capability.stderr)
                ),
            ));
        }
        let repository = discover(&op, &root)?;
        // Validate the actual required NUL formats, not a version-string guess.
        read_status(&op, &repository)?;
        read_worktrees(&op, &repository)?;
        let binding_identity = binding_identity(&repository)?;
        let service = allocate_service_id(workspace.backend.clone())?;
        Ok(Self {
            service,
            workspace,
            repository,
            options,
            revision: Mutex::new(0),
            binding_identity,
        })
    }

    pub fn service(&self) -> &ServiceId {
        &self.service
    }
    pub fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }
    pub fn repository(&self) -> &GitRepository {
        &self.repository
    }

    pub fn observe(
        &self,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<GitSnapshot>, BackendError> {
        self.observe_with(cancel, |op| {
            let status = read_status(op, &self.repository)?;
            let log = if let Some(oid) = &status.head.oid {
                parse::log(&op.read(
                    &self.repository.worktree_root,
                    &[
                        "log",
                        "-n",
                        "100",
                        "-z",
                        "--no-decorate",
                        "--no-show-signature",
                        "--no-notes",
                        "--no-color",
                        "--encoding=UTF-8",
                        "--format=%H%x00%P%x00%ct%x00%an%x00%s",
                        oid,
                        "--",
                    ],
                )?)?
            } else {
                Vec::new()
            };
            Ok(GitSnapshot {
                status,
                log,
                branches: read_branches(op, &self.repository)?,
                worktrees: read_worktrees(op, &self.repository)?,
                remotes: read_remotes(op, &self.repository)?,
            })
        })
    }

    pub fn status(
        &self,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<GitStatus>, BackendError> {
        self.observe_with(cancel, |op| read_status(op, &self.repository))
    }

    pub fn branches(
        &self,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<Vec<GitBranch>>, BackendError> {
        self.observe_with(cancel, |op| read_branches(op, &self.repository))
    }

    pub fn worktrees(
        &self,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<Vec<GitWorktree>>, BackendError> {
        self.observe_with(cancel, |op| read_worktrees(op, &self.repository))
    }

    pub fn remotes(
        &self,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<Vec<GitRemote>>, BackendError> {
        self.observe_with(cancel, |op| read_remotes(op, &self.repository))
    }

    /// Inspect one listed, existing worktree. The originating WorkspaceKey
    /// remains attached; this grants no Files access or workspace registration.
    /// Submit individual calls on the host worker for independent errors/cancel.
    pub fn worktree_status(
        &self,
        path: &Path,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<GitStatus>, BackendError> {
        let observation = self.observe_with(cancel, |op| {
            let tree = self.listed_worktree(op, path)?;
            let repository = discover(op, &canonical_directory(&tree.path)?)?;
            if repository.common_directory != self.repository.common_directory {
                return Err(BackendError::new(
                    ErrorCode::ChangedDuringOperation,
                    "worktree repository changed",
                ));
            }
            Ok((repository.clone(), read_status(op, &repository)?))
        })?;
        let (repository, value) = observation.value;
        Ok(GitObservation {
            service: observation.service,
            workspace: observation.workspace,
            repository,
            revision: observation.revision,
            observed_at: observation.observed_at,
            value,
        })
    }

    /// No automatic retry: a cancelled/timed-out mutation may have taken effect.
    /// Refresh before deciding what to do next. No force variants are offered.
    pub fn mutate(
        &self,
        mutation: GitMutation,
        cancel: &GitCancellation,
    ) -> Result<GitMutationReceipt, BackendError> {
        self.with_operation(cancel, |op, revision| {
            self.apply_mutation(op, mutation)?;
            Ok(GitMutationReceipt {
                service: self.service.clone(),
                workspace: self.workspace.clone(),
                repository: self.repository.clone(),
                revision,
            })
        })
    }

    fn observe_with<T>(
        &self,
        cancel: &GitCancellation,
        read: impl FnOnce(&Operation<'_>) -> Result<T, BackendError>,
    ) -> Result<GitObservation<T>, BackendError> {
        self.with_operation(cancel, |op, revision| {
            let value = read(op)?;
            op.check()?;
            // External Git can still change between commands; this is a
            // timestamped observation, never an atomic filesystem snapshot.
            self.validate_binding(op)?;
            Ok(GitObservation {
                service: self.service.clone(),
                workspace: self.workspace.clone(),
                repository: self.repository.clone(),
                revision,
                observed_at: SystemTime::now(),
                value,
            })
        })
    }

    fn with_operation<T>(
        &self,
        cancel: &GitCancellation,
        run: impl FnOnce(&Operation<'_>, u64) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let result = (|| {
            let mut revision = self.revision.try_lock().map_err(|error| match error {
                TryLockError::WouldBlock => {
                    BackendError::new(ErrorCode::Busy, "Git controller is busy")
                }
                TryLockError::Poisoned(_) => {
                    BackendError::new(ErrorCode::WorkerFailed, "Git controller state poisoned")
                }
            })?;
            let op = Operation::new(&self.options, cancel);
            op.check()?;
            self.validate_binding(&op)?;
            // Advance before effects, even if a mutation is interrupted. A later
            // result cannot reuse the earlier revision after uncertain effects.
            *revision = revision.checked_add(1).ok_or_else(|| {
                BackendError::new(ErrorCode::WorkerFailed, "Git revision exhausted")
            })?;
            run(&op, *revision)
        })();
        result.map_err(|mut error| {
            error.resource = Some(Box::new(ResourceKey::Workspace(self.workspace.clone())));
            error
        })
    }

    fn validate_binding(&self, op: &Operation<'_>) -> Result<(), BackendError> {
        let root = canonical_directory(&self.repository.workspace_root)?;
        if root != self.repository.workspace_root
            || binding_identity(&self.repository)? != self.binding_identity
            || discover(op, &root)? != self.repository
        {
            return Err(BackendError::new(
                ErrorCode::ChangedDuringOperation,
                "Git workspace/repository binding changed; reopen the controller",
            ));
        }
        Ok(())
    }

    fn listed_worktree(
        &self,
        op: &Operation<'_>,
        path: &Path,
    ) -> Result<GitWorktree, BackendError> {
        if !path.is_absolute() {
            return Err(process::invalid("worktree path must be absolute"));
        }
        let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        read_worktrees(op, &self.repository)?
            .into_iter()
            .find(|tree| {
                std::fs::canonicalize(&tree.path).unwrap_or_else(|_| tree.path.clone()) == target
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::NotFound,
                    "path is not a worktree of this repository",
                )
            })
    }
}

fn binding_identity(repository: &GitRepository) -> Result<[(u64, u64); 3], BackendError> {
    let mut result = [(0, 0); 3];
    for (slot, path) in result.iter_mut().zip([
        &repository.workspace_root,
        &repository.git_directory,
        &repository.common_directory,
    ]) {
        let metadata = std::fs::metadata(path).map_err(|error| {
            BackendError::new(ErrorCode::ChangedDuringOperation, error.to_string())
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            *slot = (metadata.dev(), metadata.ino());
        }
        #[cfg(not(unix))]
        {
            let _ = (slot, metadata);
        }
    }
    Ok(result)
}

fn canonical_directory(path: &Path) -> Result<PathBuf, BackendError> {
    let root = std::fs::canonicalize(path)
        .map_err(|error| BackendError::new(ErrorCode::NotFound, error.to_string()))?;
    if !root.is_dir() {
        return Err(process::invalid("Git workspace root must be a directory"));
    }
    Ok(root)
}

fn discover(op: &Operation<'_>, root: &Path) -> Result<GitRepository, BackendError> {
    let output = op.run(
        root,
        &process::arguments(&["rev-parse", "--path-format=absolute", "--show-toplevel"]),
        &[],
    )?;
    if output.code != Some(0) {
        return Err(BackendError::new(
            ErrorCode::NotFound,
            format!(
                "no supported Git worktree at workspace root: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
        ));
    }
    let worktree_root = canonical_directory(&parse::line_path(&output.stdout)?)?;
    if !root.starts_with(&worktree_root) {
        return Err(process::invalid(
            "workspace is outside discovered Git worktree",
        ));
    }
    let git_directory = canonical_directory(&parse::line_path(
        &op.read(root, &["rev-parse", "--absolute-git-dir"])?,
    )?)?;
    let common_directory = canonical_directory(&parse::line_path(&op.read(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?)?)?;
    Ok(GitRepository {
        common_directory,
        git_directory,
        worktree_root,
        workspace_root: root.to_path_buf(),
    })
}

fn read_status(op: &Operation<'_>, repository: &GitRepository) -> Result<GitStatus, BackendError> {
    let mut status = parse::status(&op.read(
        &repository.worktree_root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?)?;
    let scope = repository
        .workspace_root
        .strip_prefix(&repository.worktree_root)
        .map_err(|_| process::invalid("invalid Git scope"))?;
    if !scope.as_os_str().is_empty() {
        status.paths.retain(|entry| {
            let inside = |path: &octarium_api::git::GitPath| {
                process::native_path(path.as_bytes()).is_ok_and(|path| path.starts_with(scope))
            };
            inside(&entry.path) || entry.original_path.as_ref().is_some_and(inside)
        });
    }
    Ok(status)
}

fn read_branches(
    op: &Operation<'_>,
    repository: &GitRepository,
) -> Result<Vec<GitBranch>, BackendError> {
    parse::branches(&op.read(
        &repository.worktree_root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(HEAD)%00%(upstream)%00%(symref)",
            "refs/heads/",
            "refs/remotes/",
        ],
    )?)
}

fn read_worktrees(
    op: &Operation<'_>,
    repository: &GitRepository,
) -> Result<Vec<GitWorktree>, BackendError> {
    parse::worktrees(&op.read(
        &repository.worktree_root,
        &["worktree", "list", "--porcelain", "-z"],
    )?)
}

fn read_remotes(
    op: &Operation<'_>,
    repository: &GitRepository,
) -> Result<Vec<GitRemote>, BackendError> {
    let output = op.run(
        &repository.worktree_root,
        &process::arguments(&["config", "--null", "--get-regexp", "^remote\\."]),
        &[],
    )?;
    if output.code == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
        return Ok(Vec::new());
    }
    parse::remotes(&output.success()?)
}
