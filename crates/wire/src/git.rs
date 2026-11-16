//! Owned Git messages. Repository-relative paths preserve Git's bytes; native
//! paths use the negotiated host-path vocabulary, never shell arguments.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use octarium_api::git as api;

use crate::{
    error::WireBackendError,
    ids::{WirePath, WireServiceId, WireWorkspaceKey},
};

pub const OPERATION_GIT_BEGIN: &str = "git.begin";
pub const OPERATION_GIT_RUN: &str = "git.run";
pub const OPERATION_GIT_CANCEL: &str = "git.cancel";

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WireGitBegin {
    pub schema: u32,
    pub workspace: WireWorkspaceKey,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WireGitJob {
    pub schema: u32,
    pub job: u64,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WireGitRequest {
    pub schema: u32,
    pub job: u64,
    pub operation: WireGitOperation,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireGitOperation {
    Observe,
    Mutate {
        mutation: WireGitMutation,
    },
    CommitChanges {
        target: WireGitCommitTarget,
    },
    CommitDiff {
        target: WireGitCommitTarget,
        file: WireGitCommitFile,
    },
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireGitResult {
    Snapshot {
        mutation: Option<Result<WireGitMutationReceipt, WireBackendError>>,
        observation: Result<WireGitObservation<WireGitSnapshot>, WireBackendError>,
    },
    CommitChanges {
        observation: WireGitObservation<WireGitCommitChanges>,
    },
    CommitDiff {
        observation: WireGitObservation<WireGitCommitDiff>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitRepository {
    pub common_directory: WirePath,
    pub git_directory: WirePath,
    pub worktree_root: WirePath,
    pub workspace_root: WirePath,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitObservation<T> {
    pub service: WireServiceId,
    pub workspace: WireWorkspaceKey,
    pub repository: WireGitRepository,
    pub revision: u64,
    pub observed_unix_ms: u64,
    pub value: T,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitSnapshot {
    pub status: WireGitStatus,
    pub branches: Vec<WireGitBranch>,
    pub worktrees: Vec<WireGitWorktree>,
    pub remotes: Vec<WireGitRemote>,
    pub log: Vec<WireGitCommit>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitCommit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author: String,
    pub committed_at: i64,
    pub subject: String,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitCommitTarget {
    pub service: WireServiceId,
    pub workspace: WireWorkspaceKey,
    pub repository: WireGitRepository,
    pub commit: WireGitCommit,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitCommitFile {
    pub path: WireGitPath,
    pub original_path: Option<WireGitPath>,
    pub change: WireGitChange,
    pub old_mode: String,
    pub new_mode: String,
    pub old_oid: String,
    pub new_oid: String,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitCommitChanges {
    pub commit: WireGitCommit,
    pub base: Option<String>,
    pub files: Vec<WireGitCommitFile>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitCommitDiff {
    pub oid: String,
    pub base: Option<String>,
    pub file: WireGitCommitFile,
    pub content: WireGitDiffContent,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum WireGitDiffContent {
    Text(String),
    Sides {
        before: String,
        after: String,
        patch: String,
    },
    Binary {
        before_bytes: u64,
        after_bytes: u64,
    },
    TooLarge {
        actual_bytes: u64,
        limit: u64,
    },
    UnsupportedEncoding,
    Submodule,
    MetadataOnly,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct WireGitPath(pub Vec<u8>);
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireGitChange {
    Unchanged,
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Unmerged,
    Untracked,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitSubmoduleStatus {
    pub commit_changed: bool,
    pub tracked_changes: bool,
    pub untracked_changes: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitPathStatus {
    pub path: WireGitPath,
    pub original_path: Option<WireGitPath>,
    pub index: WireGitChange,
    pub worktree: WireGitChange,
    pub conflicted: bool,
    pub submodule: Option<WireGitSubmoduleStatus>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitHead {
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitStatus {
    pub head: WireGitHead,
    pub paths: Vec<WireGitPathStatus>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitBranch {
    pub reference: String,
    pub oid: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub symbolic_target: Option<String>,
    pub remote: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitWorktree {
    pub path: WirePath,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub main: bool,
    pub bare: bool,
    pub detached: bool,
    pub locked: Option<String>,
    pub prunable: Option<String>,
    pub exists: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitRemote {
    pub name: String,
    pub fetch_urls: Vec<String>,
    pub push_urls: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireGitWorktreeCheckout {
    ExistingBranch {
        name: String,
    },
    NewBranch {
        name: String,
        start_point: Option<String>,
    },
    Detached {
        start_point: Option<String>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireGitMutation {
    Stage {
        paths: Vec<WireGitPath>,
    },
    Unstage {
        paths: Vec<WireGitPath>,
    },
    CreateBranch {
        name: String,
        start_point: Option<String>,
    },
    SwitchBranch {
        name: String,
    },
    AddWorktree {
        path: WirePath,
        checkout: WireGitWorktreeCheckout,
    },
    MoveWorktree {
        path: WirePath,
        destination: WirePath,
    },
    RemoveWorktree {
        path: WirePath,
    },
    LockWorktree {
        path: WirePath,
        reason: Option<String>,
    },
    UnlockWorktree {
        path: WirePath,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireGitMutationReceipt {
    pub service: WireServiceId,
    pub workspace: WireWorkspaceKey,
    pub repository: WireGitRepository,
    pub revision: u64,
}

// Every conversion is explicit and validated. These private helpers only remove
// repetition in struct fields, not a domain-serde tunnel through the protocol.
// Local conversion traits cover containers and existing identity/path DTOs.
trait Encode<W> {
    fn wire(&self) -> Result<W, WireBackendError>;
}
trait Decode<T> {
    fn native(self) -> Result<T, WireBackendError>;
}
macro_rules! scalar {
    ($($t:ty),*) => { $(impl Encode<$t> for $t { fn wire(&self) -> Result<$t, WireBackendError> { Ok(self.clone()) } } impl Decode<$t> for $t { fn native(self) -> Result<$t, WireBackendError> { Ok(self) } })* };
}
scalar!(String, u64, i64, bool);
impl<T: Encode<W>, W> Encode<Vec<W>> for Vec<T> {
    fn wire(&self) -> Result<Vec<W>, WireBackendError> {
        self.iter().map(Encode::wire).collect()
    }
}
impl<T: Encode<W>, W> Encode<Option<W>> for Option<T> {
    fn wire(&self) -> Result<Option<W>, WireBackendError> {
        self.as_ref().map(Encode::wire).transpose()
    }
}
impl<W: Decode<T>, T> Decode<Vec<T>> for Vec<W> {
    fn native(self) -> Result<Vec<T>, WireBackendError> {
        self.into_iter().map(Decode::native).collect()
    }
}
impl<W: Decode<T>, T> Decode<Option<T>> for Option<W> {
    fn native(self) -> Result<Option<T>, WireBackendError> {
        self.map(Decode::native).transpose()
    }
}
macro_rules! conversion {
    ($native:ty, $wire:ty) => {
        impl Encode<$wire> for $native {
            fn wire(&self) -> Result<$wire, WireBackendError> {
                <$wire>::try_from(self)
            }
        }
        impl Decode<$native> for $wire {
            fn native(self) -> Result<$native, WireBackendError> {
                <$native>::try_from(self)
            }
        }
    };
}
macro_rules! identity {
    ($native:ty, $wire:ty, $encode:expr, $decode:expr) => {
        impl Encode<$wire> for $native {
            fn wire(&self) -> Result<$wire, WireBackendError> {
                ($encode)(self)
            }
        }
        impl Decode<$native> for $wire {
            fn native(self) -> Result<$native, WireBackendError> {
                ($decode)(self)
            }
        }
    };
}
identity!(
    std::path::PathBuf,
    WirePath,
    |v: &std::path::PathBuf| WirePath::from_path(v),
    |v: WirePath| Ok(v.to_path_buf())
);
identity!(
    octarium_api::ServiceId,
    WireServiceId,
    |v: &octarium_api::ServiceId| Ok(WireServiceId::from(v)),
    |v: WireServiceId| v.to_api()
);
identity!(
    octarium_api::WorkspaceKey,
    WireWorkspaceKey,
    |v: &octarium_api::WorkspaceKey| Ok(WireWorkspaceKey::from(v)),
    |v: WireWorkspaceKey| v.to_api()
);
identity!(
    api::GitPath,
    WireGitPath,
    |v: &api::GitPath| Ok(WireGitPath(v.as_bytes().to_vec())),
    |v: WireGitPath| api::GitPath::new(v.0).map_err(WireBackendError::invalid)
);

macro_rules! fields {
    ($wire:ident, $native:ident { $($field:ident),* $(,)? }) => {
        impl TryFrom<&api::$native> for $wire { type Error = WireBackendError; fn try_from(v: &api::$native) -> Result<Self, Self::Error> { Ok(Self { $($field: v.$field.wire()?),* }) } }
        impl TryFrom<$wire> for api::$native { type Error = WireBackendError; fn try_from(v: $wire) -> Result<Self, Self::Error> { Ok(Self { $($field: v.$field.native()?),* }) } }
        conversion!(api::$native, $wire);
    };
}
fields!(
    WireGitRepository,
    GitRepository {
        common_directory,
        git_directory,
        worktree_root,
        workspace_root
    }
);
fields!(
    WireGitSnapshot,
    GitSnapshot {
        status,
        branches,
        worktrees,
        remotes,
        log
    }
);
fields!(
    WireGitCommit,
    GitCommit {
        oid,
        parents,
        author,
        committed_at,
        subject
    }
);
fields!(
    WireGitCommitTarget,
    GitCommitTarget {
        service,
        workspace,
        repository,
        commit
    }
);
fields!(
    WireGitCommitFile,
    GitCommitFile {
        path,
        original_path,
        change,
        old_mode,
        new_mode,
        old_oid,
        new_oid
    }
);
fields!(
    WireGitCommitChanges,
    GitCommitChanges {
        commit,
        base,
        files
    }
);
fields!(
    WireGitCommitDiff,
    GitCommitDiff {
        oid,
        base,
        file,
        content
    }
);
fields!(
    WireGitSubmoduleStatus,
    GitSubmoduleStatus {
        commit_changed,
        tracked_changes,
        untracked_changes
    }
);
fields!(
    WireGitPathStatus,
    GitPathStatus {
        path,
        original_path,
        index,
        worktree,
        conflicted,
        submodule
    }
);
fields!(
    WireGitHead,
    GitHead {
        branch,
        oid,
        upstream,
        ahead,
        behind
    }
);
fields!(WireGitStatus, GitStatus { head, paths });
fields!(
    WireGitBranch,
    GitBranch {
        reference,
        oid,
        current,
        upstream,
        symbolic_target,
        remote
    }
);
fields!(
    WireGitWorktree,
    GitWorktree {
        path,
        head,
        branch,
        main,
        bare,
        detached,
        locked,
        prunable,
        exists
    }
);
fields!(
    WireGitRemote,
    GitRemote {
        name,
        fetch_urls,
        push_urls
    }
);
fields!(
    WireGitMutationReceipt,
    GitMutationReceipt {
        service,
        workspace,
        repository,
        revision
    }
);

macro_rules! variants {
    ($wire:ident, $native:ident { $($unit:ident),* ; $($case:ident { $($field:ident),* }),* $(,)? }) => {
        impl TryFrom<&api::$native> for $wire { type Error = WireBackendError; fn try_from(v: &api::$native) -> Result<Self, Self::Error> { Ok(match v { $(api::$native::$unit => Self::$unit,)* $(api::$native::$case { $($field),* } => Self::$case { $($field: $field.wire()?),* },)* }) } }
        impl TryFrom<$wire> for api::$native { type Error = WireBackendError; fn try_from(v: $wire) -> Result<Self, Self::Error> { Ok(match v { $($wire::$unit => Self::$unit,)* $($wire::$case { $($field),* } => Self::$case { $($field: $field.native()?),* },)* }) } }
        conversion!(api::$native, $wire);
    };
}
variants!(WireGitChange, GitChange { Unchanged, Added, Modified, Deleted, Renamed, Copied, TypeChanged, Unmerged, Untracked; });
variants!(WireGitWorktreeCheckout, GitWorktreeCheckout { ; ExistingBranch { name }, NewBranch { name, start_point }, Detached { start_point } });
variants!(WireGitMutation, GitMutation { ; Stage { paths }, Unstage { paths }, CreateBranch { name, start_point }, SwitchBranch { name }, AddWorktree { path, checkout }, MoveWorktree { path, destination }, RemoveWorktree { path }, LockWorktree { path, reason }, UnlockWorktree { path } });
impl TryFrom<&api::GitDiffContent> for WireGitDiffContent {
    type Error = WireBackendError;
    fn try_from(v: &api::GitDiffContent) -> Result<Self, Self::Error> {
        Ok(match v {
            api::GitDiffContent::Text(s) => Self::Text(s.clone()),
            api::GitDiffContent::Sides {
                before,
                after,
                patch,
            } => Self::Sides {
                before: before.clone(),
                after: after.clone(),
                patch: patch.clone(),
            },
            api::GitDiffContent::Binary {
                before_bytes,
                after_bytes,
            } => Self::Binary {
                before_bytes: *before_bytes,
                after_bytes: *after_bytes,
            },
            api::GitDiffContent::TooLarge {
                actual_bytes,
                limit,
            } => Self::TooLarge {
                actual_bytes: *actual_bytes,
                limit: *limit,
            },
            api::GitDiffContent::UnsupportedEncoding => Self::UnsupportedEncoding,
            api::GitDiffContent::Submodule => Self::Submodule,
            api::GitDiffContent::MetadataOnly => Self::MetadataOnly,
        })
    }
}
impl TryFrom<WireGitDiffContent> for api::GitDiffContent {
    type Error = WireBackendError;
    fn try_from(v: WireGitDiffContent) -> Result<Self, Self::Error> {
        Ok(match v {
            WireGitDiffContent::Text(s) => Self::Text(s),
            WireGitDiffContent::Sides {
                before,
                after,
                patch,
            } => Self::Sides {
                before,
                after,
                patch,
            },
            WireGitDiffContent::Binary {
                before_bytes,
                after_bytes,
            } => Self::Binary {
                before_bytes,
                after_bytes,
            },
            WireGitDiffContent::TooLarge {
                actual_bytes,
                limit,
            } => Self::TooLarge {
                actual_bytes,
                limit,
            },
            WireGitDiffContent::UnsupportedEncoding => Self::UnsupportedEncoding,
            WireGitDiffContent::Submodule => Self::Submodule,
            WireGitDiffContent::MetadataOnly => Self::MetadataOnly,
        })
    }
}
conversion!(api::GitDiffContent, WireGitDiffContent);
impl<T: Encode<W>, W> TryFrom<&api::GitObservation<T>> for WireGitObservation<W> {
    type Error = WireBackendError;
    fn try_from(v: &api::GitObservation<T>) -> Result<Self, Self::Error> {
        let observed_unix_ms = u64::try_from(
            v.observed_at
                .duration_since(UNIX_EPOCH)
                .map_err(|_| WireBackendError::invalid("Git observation precedes Unix epoch"))?
                .as_millis(),
        )
        .map_err(|_| WireBackendError::invalid("Git observation clock overflow"))?;
        Ok(Self {
            service: (&v.service).into(),
            workspace: (&v.workspace).into(),
            repository: (&v.repository).try_into()?,
            revision: v.revision,
            observed_unix_ms,
            value: v.value.wire()?,
        })
    }
}
impl<W: Decode<T>, T> TryFrom<WireGitObservation<W>> for api::GitObservation<T> {
    type Error = WireBackendError;
    fn try_from(v: WireGitObservation<W>) -> Result<Self, Self::Error> {
        let observed_at: SystemTime = UNIX_EPOCH
            .checked_add(Duration::from_millis(v.observed_unix_ms))
            .ok_or_else(|| WireBackendError::invalid("Git observation clock overflow"))?;
        Ok(Self {
            service: v.service.to_api()?,
            workspace: v.workspace.to_api()?,
            repository: v.repository.try_into()?,
            revision: v.revision,
            observed_at,
            value: v.value.native()?,
        })
    }
}
