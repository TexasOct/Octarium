use std::collections::BTreeMap;

use gpui_kit::{SharedString, component::tree::TreeItem};
use octarium_api::git::GitCommitFile;
#[derive(Default)]
struct Node {
    children: BTreeMap<Vec<u8>, Node>,
    file: Option<usize>,
}
pub(super) fn file_id(index: usize, file: &GitCommitFile) -> SharedString {
    format!("commit-file-{index}-{:?}", file.path.as_bytes()).into()
}
pub(super) fn items(files: &[GitCommitFile]) -> Vec<TreeItem> {
    let mut root = Node::default();
    for (ix, file) in files.iter().enumerate() {
        let mut node = &mut root;
        for part in file.path.as_bytes().split(|b| *b == b'/') {
            node = node.children.entry(part.to_vec()).or_default();
        }
        node.file = Some(ix);
    }
    fn project(node: Node, prefix: &[u8], files: &[GitCommitFile]) -> Vec<TreeItem> {
        node.children
            .into_iter()
            .map(|(part, child)| {
                let mut path = prefix.to_vec();
                if !path.is_empty() {
                    path.push(b'/');
                }
                path.extend_from_slice(&part);
                let label = String::from_utf8_lossy(&part)
                    .replace('\n', "\\n")
                    .replace('\t', "\\t");
                if child.children.is_empty() {
                    let ix = child.file.expect("leaf has a changed file");
                    TreeItem::new(file_id(ix, &files[ix]), label)
                } else {
                    let mut children = Vec::new();
                    // A file→directory change has both a deleted 'foo' and added
                    // 'foo/bar'. Keep the original file as an explicit child.
                    if let Some(ix) = child.file {
                        children.push(TreeItem::new(
                            file_id(ix, &files[ix]),
                            format!(
                                "{label} [{}]",
                                super::super::model::symbol(files[ix].change)
                            ),
                        ));
                    }
                    children.extend(project(child, &path, files));
                    TreeItem::new(format!("commit-dir-{:?}", path), label)
                        .expanded(true)
                        .children(children)
                }
            })
            .collect()
    }
    project(root, b"", files)
}
