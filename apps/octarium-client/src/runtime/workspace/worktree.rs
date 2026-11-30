//! Local draft checkout preparation over the existing workspace-scoped Git lane.
//! A successful checkout is a separate project root; no workspace is created here.
use std::{
    fs::{self, DirBuilder},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use octarium_api::git::{GitMutation, GitObservation, GitSnapshot, GitWorktreeCheckout};

use crate::{
    async_runtime,
    ipc::{ClientControl, GitCancellation, RemoteGitOperation, RemoteGitResult, RemoteWorkspace},
    runtime::{Connection, PaneIntent, Worker, snapshot::DaemonEndpointSummary},
};
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_domain::workspace::ProjectId;

use super::registry;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Source {
    pub request: u64,
    pub service: ServiceId,
    pub project: ProjectId,
    pub workspace: WorkspaceKey,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Branch {
    pub name: String,
    pub oid: String,
    pub current: bool,
    pub checked_out: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Checkout {
    Existing(String),
    New { name: String, base: String },
}

#[derive(Debug)]
pub(crate) enum Request {
    Read,
    Create(Checkout),
}

pub(crate) enum ResultValue {
    Branches(Vec<Branch>),
    Created(PathBuf),
}

type Result = std::result::Result<ResultValue, String>;
pub(crate) type Receipt = std::sync::mpsc::Receiver<Result>;

pub(in crate::runtime) struct Queued {
    source: Source,
    action: Request,
    reply: std::sync::mpsc::SyncSender<Result>,
}

impl Connection {
    pub(crate) fn draft_worktree(
        &self,
        source: Source,
        action: Request,
    ) -> std::result::Result<Receipt, String> {
        let (reply, receipt) = std::sync::mpsc::sync_channel(1);
        self.panes
            .try_send(PaneIntent::Registry(registry::Queued::DraftWorktree(
                Queued {
                    source,
                    action,
                    reply,
                },
            )))
            .map_err(|_| "The connection is busy or unavailable".to_string())?;
        Ok(receipt)
    }
}

impl Queued {
    pub(in crate::runtime) fn dispatch(self, worker: &Worker) {
        let Self {
            source,
            action,
            reply,
        } = self;
        let admitted = worker.current_registry(source.request, &source.service)
            && worker.model.daemons.iter().any(|daemon| {
                daemon.connected
                    && daemon.service.as_ref() == Some(&source.service)
                    && matches!(daemon.endpoint, DaemonEndpointSummary::Unix { .. })
            })
            && worker
                .daemons
                .workspaces_for_backend(&source.service.backend, &worker.model.workspaces)
                .iter()
                .any(|row| row.key == source.workspace && row.project_id == source.project);
        if !admitted {
            let _ = reply.try_send(Err("The local source workspace changed".into()));
            return;
        }
        let control = match worker
            .daemons
            .control_for_service(&worker.backend, &source.service)
        {
            Ok(control) => control.clone(),
            Err(error) => {
                let _ = reply.try_send(Err(error.into()));
                return;
            }
        };
        let directory = worker.backend.client_directory().to_owned();
        let request = worker.request.clone();
        let stop = worker.stop.clone();
        async_runtime::spawn_blocking(move || {
            use std::sync::atomic::Ordering;
            let current = || {
                request.load(Ordering::Acquire) == source.request && !stop.load(Ordering::Acquire)
            };
            let result = run(&control, &source, action, &directory, current);
            let _ = reply.try_send(result);
        });
    }
}

fn run(
    control: &ClientControl,
    source: &Source,
    action: Request,
    client_directory: &Path,
    current: impl Fn() -> bool,
) -> Result {
    let workspace = async_runtime::block_on(control.open_workspace_key_at_async(
        source.workspace.clone(),
        &source.service,
        &source.project,
        tokio::time::sleep,
    ))
    .map_err(|e| e.to_string())?;
    let result = prepare(&workspace, source, action, client_directory, current);
    let _ = workspace.shutdown();
    result
}

fn observe(
    workspace: &RemoteWorkspace,
) -> std::result::Result<GitObservation<GitSnapshot>, String> {
    match workspace.git().execute(
        RemoteGitOperation::Observe { skip: 0, log: None },
        &GitCancellation::default(),
    ) {
        Ok(RemoteGitResult::Snapshot { observation, .. }) => observation.map_err(|e| e.to_string()),
        Ok(_) => Err("The Git service did not return a branch list".into()),
        Err(error) => Err(error.to_string()),
    }
}

fn prepare(
    workspace: &RemoteWorkspace,
    source: &Source,
    action: Request,
    client_directory: &Path,
    current: impl Fn() -> bool,
) -> Result {
    if !current() {
        return Err("The source workspace changed before the Git request".into());
    }
    let observation = observe(workspace)?;
    // Opening the lease already fenced the daemon identity. Git has its
    // own service ID; fence the mutation against that lane, not the daemon.
    if observation.workspace != source.workspace
        || observation.service.backend != source.workspace.backend
    {
        return Err("The Git result belongs to a different workspace".into());
    }
    let branches = branches(&observation.value);
    let Request::Create(checkout) = action else {
        return Ok(ResultValue::Branches(branches));
    };
    let checkout = validate_checkout(checkout, &branches)?;
    let root = resolve_client_root(client_directory)
        .map_err(|e| format!("Cannot resolve the Octarium data directory: {e}"))?;
    if root.starts_with(&observation.repository.worktree_root)
        || root.starts_with(source.project.as_path())
    {
        return Err("Octarium data must be outside the source checkout".into());
    }
    if !current() {
        return Err("The source workspace changed before checkout".into());
    }
    let path = worktree_path(&root)
        .map_err(|e| format!("Cannot choose an isolated worktree directory: {e}"))?;
    if !current() {
        return Err("The source workspace changed before checkout".into());
    }
    match workspace.git().execute(
        RemoteGitOperation::Mutate(GitMutation::AddWorktree {
            path: path.clone(),
            checkout,
        }),
        &GitCancellation::default(),
    ) {
        Ok(RemoteGitResult::Snapshot {
            mutation: Some(Ok(receipt)),
            ..
        }) if receipt.service == observation.service
            && receipt.workspace == source.workspace
            && receipt.repository == observation.repository =>
        {
            Ok(ResultValue::Created(path))
        }
        Ok(RemoteGitResult::Snapshot {
            mutation: Some(Err(error)),
            ..
        }) => Err(error.to_string()),
        other => {
            let detail = other
                .err()
                .map_or_else(|| "unexpected Git receipt".into(), |e| e.to_string());
            Err(format!(
                "Checkout outcome unknown at {} ({detail}); check the folder before trying again",
                path.display()
            ))
        }
    }
}

fn branches(snapshot: &GitSnapshot) -> Vec<Branch> {
    snapshot
        .branches
        .iter()
        .filter_map(|branch| {
            let name = branch.reference.strip_prefix("refs/heads/")?;
            (!branch.remote && branch.symbolic_target.is_none()).then(|| Branch {
                name: name.into(),
                oid: branch.oid.clone(),
                current: branch.current,
                checked_out: snapshot
                    .worktrees
                    .iter()
                    .any(|tree| tree.branch.as_deref() == Some(&branch.reference)),
            })
        })
        .collect()
}

fn validate_checkout(
    checkout: Checkout,
    branches: &[Branch],
) -> std::result::Result<GitWorktreeCheckout, String> {
    match checkout {
        Checkout::Existing(name)
            if branches
                .iter()
                .any(|branch| branch.name == name && !branch.checked_out) =>
        {
            Ok(GitWorktreeCheckout::ExistingBranch { name })
        }
        Checkout::Existing(_) => Err(
            "That branch is no longer available for checkout; choose a new branch instead".into(),
        ),
        Checkout::New { name, base }
            if !name.trim().is_empty()
                && !branches.iter().any(|branch| branch.name == name)
                && branches.iter().any(|branch| branch.oid == base) =>
        {
            Ok(GitWorktreeCheckout::NewBranch {
                name,
                start_point: Some(base),
            })
        }
        Checkout::New { .. } => {
            Err("Choose a current base branch and a new, unused branch name".into())
        }
    }
}

/// Resolve existing ancestors before any mkdir so a fresh profile cannot
/// create app directories inside the checkout, even through a symlink.
fn resolve_client_root(client: &Path) -> std::io::Result<PathBuf> {
    use std::io::ErrorKind;
    let absolute = std::path::absolute(client)?;
    let mut prefix = absolute.as_path();
    let mut tail = Vec::new();
    loop {
        let missing = match fs::canonicalize(prefix) {
            Ok(mut root) => {
                root.extend(tail.into_iter().rev());
                return Ok(root);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => error,
            Err(error) => return Err(error),
        };
        match fs::symlink_metadata(prefix) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(_) => return Err(missing), // A dangling symlink is not a missing directory.
        }
        let Some((name, parent)) = prefix.file_name().zip(prefix.parent()) else {
            return Err(missing);
        };
        tail.push(name);
        prefix = parent;
    }
}

fn worktree_path(client: &Path) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(client)?;
    if fs::canonicalize(client)? != client {
        return Err(Error::other("the Octarium data directory changed"));
    }
    let directory = client.join("worktrees");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let metadata = fs::symlink_metadata(&directory)?;
    // SAFETY: geteuid is a read-only call with no arguments.
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.permissions().mode() & 0o077 != 0
    {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            "the worktrees directory must be private and owned by the current user",
        ));
    }
    for _ in 0..16 {
        let mut random = [0; 3];
        getrandom::fill(&mut random).map_err(|e| Error::other(e.to_string()))?;
        let [a, b, c] = random.map(|byte| WORDS[usize::from(byte) % WORDS.len()]);
        let path = directory.join(format!("{a}-{b}-{c}"));
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(path),
            Ok(_) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(Error::new(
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
