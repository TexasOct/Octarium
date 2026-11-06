//! Byte-keyed snapshot projection. Directories only disclose; only original
//! ChangeRows carry file-open or index-write authority.
use std::collections::{BTreeMap, HashSet};

use gpui_kit::{SharedString, component::tree::TreeItem};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::{
    I18n,
    message::{MessageId, UiValue},
};

use super::ChangeRow;

#[derive(Default)]
struct Node {
    children: BTreeMap<Vec<u8>, Node>,
    rows: Vec<usize>,
}

pub(super) fn directory_id(group: usize, path: &[u8]) -> SharedString {
    format!("git-change-dir-{group}-{path:?}").into()
}

pub(super) fn label(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

pub(super) fn items(
    rows: &[ChangeRow],
    collapsed: &HashSet<SharedString>,
    locale: SupportedLocale,
) -> Vec<TreeItem> {
    let mut groups = BTreeMap::<usize, (Node, usize)>::new();
    for (ix, row) in rows.iter().enumerate() {
        let (root, count) = groups.entry(row.group()).or_default();
        *count += 1;
        let mut node = root;
        for part in row.path.as_bytes().split(|b| *b == b'/') {
            node = node.children.entry(part.to_vec()).or_default();
        }
        node.rows.push(ix);
    }
    groups
        .into_iter()
        .map(|(group, (root, count))| {
            let id: SharedString = format!("git-change-group-{group}").into();
            let message = match group {
                0 => MessageId::GitConflicts,
                1 => MessageId::GitUnstaged,
                _ => MessageId::GitStaged,
            };
            TreeItem::new(
                id.clone(),
                I18n::new(locale).tr(message, &[("count", UiValue::Unsigned(count as u64))]),
            )
            .expanded(!collapsed.contains(&id))
            .children(project(root, b"", group, rows, collapsed))
        })
        .collect()
}

fn project(
    node: Node,
    prefix: &[u8],
    group: usize,
    rows: &[ChangeRow],
    collapsed: &HashSet<SharedString>,
) -> Vec<TreeItem> {
    // Like Files: directories first, then files, with byte-stable ordering.
    let mut children = node.children.into_iter().collect::<Vec<_>>();
    children.sort_by(|(a, left), (b, right)| {
        left.children
            .is_empty()
            .cmp(&right.children.is_empty())
            .then(a.cmp(b))
    });
    children
        .into_iter()
        .flat_map(|(part, child)| {
            let mut path = prefix.to_vec();
            if !path.is_empty() {
                path.push(b'/');
            }
            path.extend_from_slice(&part);
            let name = label(&part);
            let leaves = child
                .rows
                .iter()
                .map(|ix| TreeItem::new(rows[*ix].id.clone(), name.clone()))
                .collect::<Vec<_>>();
            if child.children.is_empty() {
                leaves
            } else {
                // Deleting a file while adding children at the same path must not
                // swallow the deleted leaf or turn a directory into a write target.
                let id = directory_id(group, &path);
                let mut descendants = leaves;
                descendants.extend(project(child, &path, group, rows, collapsed));
                vec![
                    TreeItem::new(id.clone(), name)
                        .expanded(!collapsed.contains(&id))
                        .children(descendants),
                ]
            }
        })
        .collect()
}
