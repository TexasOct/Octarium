//! Resolve managed checkouts on the host that owns the Git repository.
use std::{
    fs::{self, DirBuilder},
    io::{self, ErrorKind},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

use super::{super::state::DaemonState, WireBackendError};
use octarium_api::git::{GitMutation, GitWorktreeCheckout};
use octarium_git::GitController;

pub(in crate::backend) fn resolve(
    daemon: &DaemonState,
    controller: &GitController,
    mutation: GitMutation,
) -> Result<(GitMutation, Option<PathBuf>), WireBackendError> {
    let GitMutation::AddManagedWorktree { base } = mutation else {
        return Ok((mutation, None));
    };
    if !matches!(base.len(), 40 | 64) || !base.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(WireBackendError::invalid("A full base commit is required"));
    }
    let path = allocate(&daemon.data_root(), &controller.repository().worktree_root)
        .map_err(|error| WireBackendError::invalid(format!("Cannot allocate worktree: {error}")))?;
    let name = path
        .file_name()
        .expect("generated worktree name")
        .to_string_lossy();
    Ok((
        GitMutation::AddWorktree {
            path: path.clone(),
            checkout: GitWorktreeCheckout::NewBranch {
                name: format!("octarium/{name}"),
                start_point: Some(base),
            },
        },
        Some(path),
    ))
}

fn allocate(data: &Path, source: &Path) -> io::Result<PathBuf> {
    let data = fs::canonicalize(data)?;
    if data.starts_with(fs::canonicalize(source)?) {
        return Err(io::Error::other(
            "the daemon data directory is inside the source checkout",
        ));
    }
    let directory = data.join("worktrees");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let metadata = fs::symlink_metadata(&directory)?;
    // SAFETY: geteuid reads the process identity and accepts no arguments.
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "worktrees directory is not private",
        ));
    }
    for _ in 0..16 {
        let mut random = [0; 4];
        getrandom::fill(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
        let name = random
            .map(|byte| WORDS[usize::from(byte) % WORDS.len()])
            .join("-");
        let path = directory.join(name);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(path),
            Ok(_) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "no unused worktree name found",
    ))
}

const WORDS: [&str; 32] = [
    "acorn", "alder", "amber", "aspen", "aster", "azure", "birch", "brook", "cedar", "clover",
    "cobalt", "comet", "fern", "finch", "flint", "frost", "harbor", "hazel", "iris", "jade",
    "lake", "larch", "lilac", "maple", "marsh", "moss", "oak", "pebble", "reed", "sage", "spruce",
    "willow",
];
