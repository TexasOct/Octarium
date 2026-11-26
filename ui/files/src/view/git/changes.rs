//! Change paths folded into the same disclosure tree the Files pane teaches:
//! directories fold, files open their diff, and depth is the only indentation.

use std::collections::{BTreeMap, BTreeSet};

use octarium_api::git::{GitChange, GitCommitFile, GitLineStats};

/// One visible line of the change tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangeRow {
    /// Full path; the row's identity across refreshes and folds.
    pub key: String,
    /// Last path segment, the only label the row shows.
    pub name: String,
    pub depth: usize,
    /// Directories fold; files open a diff.
    pub directory: bool,
    pub expanded: bool,
    /// A file's status. Directories carry none of their own.
    pub change: Option<GitChange>,
    /// Index into the observed file list, so a press never re-scans by path.
    pub file: Option<usize>,
    /// Lines a working-tree file adds and removes; commit rows carry none.
    pub lines: Option<GitLineStats>,
}

/// The path a row keys on: the repository-relative path, lossy but stable.
pub fn path(file: &GitCommitFile) -> String {
    String::from_utf8_lossy(file.path.as_bytes()).into_owned()
}

type Entry = (String, String, GitChange, Option<usize>, Option<GitLineStats>);

#[derive(Default)]
struct Node {
    directories: BTreeMap<String, Node>,
    files: Vec<Entry>,
}

/// Fold plain `(path, change)` entries into rows. The working-tree status has no
/// file index to keep, so its rows carry none.
pub fn rows_of(
    entries: impl IntoIterator<Item = (String, GitChange, Option<GitLineStats>)>,
    folded: &BTreeSet<String>,
) -> Vec<ChangeRow> {
    rows_inner(
        entries
            .into_iter()
            .map(|(path, change, lines)| (path, change, None, lines))
            .collect(),
        folded,
    )
}

/// Fold `files` into rows. Directories start expanded, so nothing is hidden
/// until the reader folds it, and a folded directory keeps its own row.
pub fn rows(files: &[GitCommitFile], folded: &BTreeSet<String>) -> Vec<ChangeRow> {
    rows_inner(
        files
            .iter()
            .enumerate()
            .map(|(index, file)| (path(file), file.change, Some(index), None))
            .collect(),
        folded,
    )
}

fn rows_inner(
    entries: Vec<(String, GitChange, Option<usize>, Option<GitLineStats>)>,
    folded: &BTreeSet<String>,
) -> Vec<ChangeRow> {
    let mut root = Node::default();
    for (path, change, index, lines) in entries {
        let mut node = &mut root;
        let mut prefix = String::new();
        let segments = path.split('/').map(str::to_owned).collect::<Vec<_>>();
        let last = segments.len().saturating_sub(1);
        for (position, segment) in segments.into_iter().enumerate() {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(&segment);
            if position == last {
                node.files.push((segment, prefix.clone(), change, index, lines));
            } else {
                node = node.directories.entry(segment).or_default();
            }
        }
    }
    let mut out = Vec::new();
    append(&root, "", 0, folded, &mut out);
    out
}

fn append(
    node: &Node,
    prefix: &str,
    depth: usize,
    folded: &BTreeSet<String>,
    out: &mut Vec<ChangeRow>,
) {
    for (name, child) in &node.directories {
        let key = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let expanded = !folded.contains(&key);
        out.push(ChangeRow {
            key: key.clone(),
            name: name.clone(),
            depth,
            directory: true,
            expanded,
            change: None,
            file: None,
            lines: None,
        });
        if expanded {
            append(child, &key, depth + 1, folded, out);
        }
    }
    for (name, key, change, index, lines) in &node.files {
        out.push(ChangeRow {
            key: key.clone(),
            name: name.clone(),
            depth,
            directory: false,
            expanded: false,
            change: Some(*change),
            file: *index,
            lines: *lines,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octarium_api::git::GitPath;

    fn file(path: &str) -> GitCommitFile {
        GitCommitFile {
            path: GitPath::new(path).expect("path"),
            original_path: None,
            change: GitChange::Modified,
            old_mode: String::new(),
            new_mode: String::new(),
            old_oid: String::new(),
            new_oid: String::new(),
        }
    }

    #[test]
    fn directories_fold_into_one_row_and_hide_their_children() {
        let files = vec![file("src/view/git.rs"), file("src/view/files.rs"), file("README.md")];
        let open = rows(&files, &BTreeSet::new());
        let labels = open
            .iter()
            .map(|row| (row.depth, row.name.as_str(), row.directory))
            .collect::<Vec<_>>();
        assert_eq!(
            labels,
            vec![
                (0, "src", true),
                (1, "view", true),
                (2, "git.rs", false),
                (2, "files.rs", false),
                (0, "README.md", false),
            ]
        );

        let folded = rows(&files, &BTreeSet::from(["src/view".to_owned()]));
        assert_eq!(folded.len(), 3);
        assert!(folded.iter().any(|row| row.key == "src/view" && !row.expanded));
        assert!(!folded.iter().any(|row| row.name.ends_with(".rs")));
    }

    #[test]
    fn a_file_row_keeps_its_index_and_status() {
        let files = vec![file("src/lib.rs"), file("README.md")];
        let rows = rows(&files, &BTreeSet::new());
        let readme = rows.iter().find(|row| row.name == "README.md").expect("row");
        assert_eq!(readme.file, Some(1));
        assert_eq!(readme.change, Some(GitChange::Modified));
        assert_eq!(readme.depth, 0);
    }
}
