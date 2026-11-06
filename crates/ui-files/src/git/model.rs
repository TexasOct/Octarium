use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use octarium_api::git::{GitChange, GitObservation, GitPath, GitSnapshot};
use octarium_domain::workspace::WorkspaceFileId;

use super::changes::ChangeRow;
use crate::navigator::GitDecoration;

pub(super) fn symbol(change: GitChange) -> &'static str {
    match change {
        GitChange::Unchanged => "·",
        GitChange::Added => "A",
        GitChange::Modified => "M",
        GitChange::Deleted => "D",
        GitChange::Renamed => "R",
        GitChange::Copied => "C",
        GitChange::TypeChanged => "T",
        GitChange::Unmerged => "U",
        GitChange::Untracked => "?",
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitTone {
    Added,
    Modified,
    Deleted,
}
impl GitTone {
    pub(crate) fn color(self, tokens: &octarium_ui_theme::MaterialTokens) -> gpui_kit::Hsla {
        match self {
            Self::Added => tokens.success,
            Self::Modified => tokens.warning,
            Self::Deleted => tokens.error,
        }
    }
}
pub(crate) fn tone(change: GitChange, conflict: bool) -> Option<GitTone> {
    if conflict {
        return Some(GitTone::Deleted);
    }
    match change {
        GitChange::Added | GitChange::Untracked | GitChange::Copied => Some(GitTone::Added),
        GitChange::Modified | GitChange::Renamed | GitChange::TypeChanged => {
            Some(GitTone::Modified)
        }
        GitChange::Deleted | GitChange::Unmerged => Some(GitTone::Deleted),
        GitChange::Unchanged => None,
    }
}
pub(super) fn description(change: GitChange) -> octarium_i18n::message::MessageId {
    use octarium_i18n::message::MessageId as M;
    match change {
        GitChange::Added => M::GitAdded,
        GitChange::Deleted => M::GitDeleted,
        GitChange::Renamed => M::GitRenamed,
        GitChange::Copied => M::GitCopied,
        GitChange::TypeChanged => M::GitTypeChanged,
        GitChange::Unmerged => M::GitConflict,
        GitChange::Untracked => M::GitUntracked,
        _ => M::GitModified,
    }
}
fn native(path: &GitPath) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(path.as_bytes()))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(path.as_bytes()).as_ref())
    }
}
fn relative(root: &Path, workspace: &Path, path: &GitPath) -> Option<WorkspaceFileId> {
    let full = root.join(native(path));
    WorkspaceFileId::new(full.strip_prefix(workspace).ok()?).ok()
}
pub(super) fn rows(observation: &GitObservation<GitSnapshot>) -> Vec<ChangeRow> {
    let repo = &observation.repository;
    let mut rows = Vec::new();
    for entry in &observation.value.status.paths {
        let file = relative(&repo.worktree_root, &repo.workspace_root, &entry.path);
        let crosses = file.is_none()
            || entry
                .original_path
                .as_ref()
                .is_some_and(|p| relative(&repo.worktree_root, &repo.workspace_root, p).is_none());
        let label = String::from_utf8_lossy(entry.path.as_bytes())
            .replace('\n', "\\n")
            .replace('\t', "\\t");
        let label = entry
            .original_path
            .as_ref()
            .map(|source| {
                format!(
                    "{} → {label}",
                    String::from_utf8_lossy(source.as_bytes()).replace('\n', "\\n")
                )
            })
            .unwrap_or(label);
        for (staged, change) in [(false, entry.worktree), (true, entry.index)] {
            if change == GitChange::Unchanged {
                continue;
            }
            rows.push(ChangeRow {
                id: format!(
                    "{}-{:?}",
                    if staged { "index" } else { "worktree" },
                    entry.path.as_bytes()
                )
                .into(),
                label: label.clone(),
                path: entry.path.clone(),
                disk_file: file.clone(),
                file: (entry.worktree != GitChange::Deleted
                    && entry.index != GitChange::Deleted
                    && !crosses)
                    .then(|| file.clone())
                    .flatten(),
                staged,
                change,
                conflict: entry.conflicted,
                mutable: !crosses && !entry.conflicted && entry.submodule.is_none(),
            });
        }
    }
    rows.sort_by(|a, b| {
        a.group()
            .cmp(&b.group())
            .then_with(|| a.path.as_bytes().cmp(b.path.as_bytes()))
    });
    rows
}
pub(super) fn decorations(
    observation: &GitObservation<GitSnapshot>,
) -> BTreeMap<WorkspaceFileId, GitDecoration> {
    let repo = &observation.repository;
    let mut map = BTreeMap::new();
    let mut parents = BTreeMap::<WorkspaceFileId, HashMap<GitPath, GitChange>>::new();
    for entry in &observation.value.status.paths {
        let Some(file) = relative(&repo.worktree_root, &repo.workspace_root, &entry.path) else {
            continue;
        };
        let change = if entry.conflicted {
            GitChange::Unmerged
        } else if entry.worktree != GitChange::Unchanged {
            entry.worktree
        } else {
            entry.index
        };
        map.insert(
            file.clone(),
            GitDecoration {
                marker: format!("{}{}", symbol(entry.index), symbol(entry.worktree)).into(),
                conflict: entry.conflicted,
                tone: tone(change, entry.conflicted),
            },
        );
        let mut parent = file.as_path().parent();
        while let Some(path) = parent.filter(|p| !p.as_os_str().is_empty()) {
            if let Ok(id) = WorkspaceFileId::new(path) {
                parents
                    .entry(id)
                    .or_default()
                    .insert(entry.path.clone(), change);
            }
            parent = path.parent();
        }
    }
    for (path, files) in parents {
        // Count each path's effective operation once. Later entries win ties:
        // red before yellow before green, regardless of snapshot/hash order.
        let dominant = [
            GitChange::Untracked,
            GitChange::Copied,
            GitChange::Added,
            GitChange::TypeChanged,
            GitChange::Renamed,
            GitChange::Modified,
            GitChange::Unmerged,
            GitChange::Deleted,
        ]
        .into_iter()
        .map(|change| {
            (
                change,
                files.values().filter(|&&value| value == change).count(),
            )
        })
        .filter(|(_, count)| *count > 0)
        .max_by_key(|(_, count)| *count)
        .and_then(|(change, _)| tone(change, false));
        map.entry(path).or_insert(GitDecoration {
            marker: files.len().to_string().into(),
            conflict: false,
            tone: dominant,
        });
    }
    map
}
