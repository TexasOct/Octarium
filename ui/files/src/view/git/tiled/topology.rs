//! The branch tree and its immutable merge-base comparisons.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_api::git::{
    GitBranchNode, GitBranchTopology, GitCommit, GitCommitTarget, GitGraphQuery, GitObservation,
};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ModernStyled, space};

use super::{
    FilesModel, GitCopy, GitTile, TileControls, branch_name, head, icon_action, read_button, tr,
};
use crate::git::reader::GitAction;

pub(super) fn query() -> GitAction {
    GitAction::Graph(GitGraphQuery {
        filter: Default::default(),
        limit: 100,
        cursor: None,
        topology: true,
    })
}

fn ancestry<'a>(
    topology: &'a GitBranchTopology,
    node: &'a GitBranchNode,
) -> Vec<&'a GitBranchNode> {
    let mut path = vec![node];
    while let Some(parent) = path
        .last()
        .and_then(|n| n.parent.as_ref())
        .and_then(|parent| {
            topology
                .nodes
                .iter()
                .find(|n| &n.branch.reference == parent)
        })
    {
        if path.contains(&parent) {
            break;
        }
        path.push(parent);
    }
    path.reverse();
    path
}

fn target(
    obs: &GitObservation<GitBranchTopology>,
    commit: GitCommit,
    range_base: Option<String>,
) -> GitCommitTarget {
    GitCommitTarget {
        service: obs.service.clone(),
        workspace: obs.workspace.clone(),
        repository: obs.repository.clone(),
        commit,
        range_base,
    }
}

fn status(copy: GitCopy, node: &GitBranchNode) -> String {
    tr(
        copy,
        match (node.ahead, node.behind) {
            (None, _) => MessageId::GitTopologyUnrelated,
            (Some(0), _) if node.parent.is_some() => MessageId::GitTopologyMerged,
            (Some(_), Some(behind)) if behind > 0 => MessageId::GitTopologyDiverged,
            _ => MessageId::GitTopologyActive,
        },
    )
}

pub(super) fn panel<M: FilesModel>(
    model: Signal<M>,
    tile: Memo<Option<GitTile>>,
    visible: Signal<bool>,
    controls: TileControls,
    graph_branch: Signal<Option<String>>,
    copy: GitCopy,
) -> impl IntoElement {
    let selected = signal(None::<String>);
    let entries = computed(move || model.with(|m| m.git().topology.clone()));
    let open = controls.open;
    let lookup = controls.worktree_workspace;
    let open_workspace = controls.open_workspace;
    let navigate: Rc<dyn Fn(GitCommitTarget)> = Rc::new(move |target| {
        if let Some(tile) = tile.get_untracked() {
            open(tile.scope, Some(target));
        }
    });
    let list = dynamic(move || {
        let obs = entries.get()?;
        let mut rows = obs.value.nodes.iter().collect::<Vec<_>>();
        rows.sort_by_key(|node| {
            ancestry(&obs.value, node)
                .iter()
                .map(|n| &n.branch.reference)
                .collect::<Vec<_>>()
        });
        let mut tree = view().flex_col().gap(px(space::XS));
        for node in rows {
            let key = node.branch.reference.clone();
            let active_key = key.clone();
            let default = obs.value.baseline.clone();
            let label = branch_name(&key);
            let badges = format!(
                "{}{}",
                if node.branch.current { "HEAD · " } else { "" },
                status(copy, node)
            );
            let counts = node
                .ahead
                .zip(node.behind)
                .map(|(ahead, behind)| format!("+{ahead} / -{behind}"))
                .unwrap_or_default();
            tree = tree.child(
                view()
                    .flex_row()
                    .items_center()
                    .child(style::git_tree_guides(
                        ancestry(&obs.value, node).len().saturating_sub(1),
                    ))
                    .child(
                        read_button()
                            .w_full()
                            .min_w(px(0.0))
                            .selected(move || {
                                selected.get().or_else(|| default.clone()).as_ref()
                                    == Some(&active_key)
                            })
                            .on_press(move || selected.set(Some(key.clone())))
                            .child(
                                view()
                                    .flex_col()
                                    .min_w(px(0.0))
                                    .child(text(label).truncate())
                                    .child(
                                        text(format!("{badges} · {counts}"))
                                            .modern_secondary()
                                            .tabular_nums(),
                                    ),
                            ),
                    ),
            );
        }
        Some(tree)
    });
    let details = dynamic(move || {
        let obs = entries.get()?;
        let reference = selected
            .get()
            .filter(|name| obs.value.nodes.iter().any(|n| &n.branch.reference == name))
            .or_else(|| obs.value.baseline.clone())?;
        let node = obs
            .value
            .nodes
            .iter()
            .find(|n| n.branch.reference == reference)?;
        let name = branch_name(&reference);
        let copy_name = name.clone();
        let mut breadcrumbs = view().flex_row().gap(px(space::XS));
        for entry in ancestry(&obs.value, node) {
            let name = entry.branch.reference.clone();
            breadcrumbs = breadcrumbs.child(
                read_button()
                    .on_press({
                        let name = name.clone();
                        move || selected.set(Some(name.clone()))
                    })
                    .child(text(branch_name(&name)).modern_secondary()),
            );
        }
        let mut detail = view()
            .flex_col()
            .gap(px(space::SM))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(space::XS))
                    .child(
                        text(name)
                            .modern_type(style::typography::HEADING)
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        icon_action("copy", copy, MessageId::GitCopyBranch).on_press(move || {
                            let _ = nsh_core::element::set_clipboard(copy_name.clone());
                        }),
                    )
                    .child(
                        icon_action("git-branch", copy, MessageId::GitTopologyFilter).on_press(
                            move || {
                                graph_branch.set(Some(reference.clone()));
                                visible.set(false);
                            },
                        ),
                    ),
            )
            .child(text(status(copy, node)).modern_secondary())
            .child(breadcrumbs);
        if let Some(base) = &node.base {
            detail = detail
                .child(text(move || tr(copy, MessageId::GitTopologyBase)).modern_secondary())
                .child(commit_row(
                    target(&obs, base.clone(), None),
                    navigate.clone(),
                    copy,
                ));
            let cumulative = target(&obs, node.tip.clone(), Some(base.oid.clone()));
            let open_range = navigate.clone();
            detail = detail.child(
                read_button()
                    .on_press(move || open_range(cumulative.clone()))
                    .child(
                        text(move || tr(copy, MessageId::GitTopologyCompare)).modern_secondary(),
                    ),
            );
        }
        for worktree in obs.value.worktrees.iter().filter(|w| {
            w.branch.as_deref() == Some(node.branch.reference.as_str()) && !w.bare && !w.detached
        }) {
            let workspace = obs.workspace.clone();
            let path = worktree.path.clone();
            let label = path.to_string_lossy().into_owned();
            let lookup = lookup.clone();
            let open_workspace = open_workspace.clone();
            let current = worktree.exists && worktree.prunable.is_none();
            let destination =
                computed(move || current.then(|| lookup(&workspace, &path)).flatten());
            detail = detail.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(space::XS))
                    .child(style::icon("worktree"))
                    .child(
                        text(label)
                            .modern_secondary()
                            .min_w(px(0.0))
                            .flex_1()
                            .truncate(),
                    )
                    .child(when(
                        move || destination.get().is_some(),
                        move || {
                            let open_workspace = open_workspace.clone();
                            icon_action("external-link", copy, MessageId::GitOpenLinkedWorkspace)
                                .on_press(move || {
                                    if tile.get_untracked().is_some()
                                        && let Some(key) = destination.get()
                                    {
                                        open_workspace(key);
                                    }
                                })
                        },
                    )),
            );
        }
        for commit in node.commits.iter().rev() {
            detail = detail.child(commit_row(
                target(&obs, commit.clone(), None),
                navigate.clone(),
                copy,
            ));
        }
        Some(detail)
    });
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(when(
            move || model.with(|m| m.git().loading && m.git().topology.is_none()),
            move || text(move || tr(copy, MessageId::GitLoading)).modern_secondary(),
        ))
        .child(when(
            move || model.with(|m| m.git().topology_error.is_some()),
            move || {
                text(move || model.with(|m| m.git().topology_error.clone().unwrap_or_default()))
                    .modern_secondary()
            },
        ))
        .child(when(
            move || entries.with(|obs| obs.as_ref().is_some_and(|obs| obs.value.limited)),
            move || text(move || tr(copy, MessageId::GitTopologyLimited)).modern_secondary(),
        ))
        .child(when(
            move || entries.with(|obs| obs.as_ref().is_some_and(|obs| obs.value.nodes.is_empty())),
            move || text(move || tr(copy, MessageId::GitNoBranches)).modern_secondary(),
        ))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(space::SM))
                .child(
                    style::quiet_scroll()
                        .min_h(px(0.0))
                        .w(px(270.0))
                        .min_w(px(120.0))
                        .flex_shrink(1.0)
                        .child(list),
                )
                .child(
                    style::quiet_scroll()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(details),
                ),
        )
}

fn commit_row(
    target: GitCommitTarget,
    open: Rc<dyn Fn(GitCommitTarget)>,
    copy: GitCopy,
) -> impl IntoElement {
    let title = target.commit.subject.clone();
    let meta = target.commit.clone();
    read_button()
        .w_full()
        .min_w(px(0.0))
        .on_press(move || open(target.clone()))
        .child(
            view()
                .flex_col()
                .min_w(px(0.0))
                .child(text(title).truncate())
                .child(
                    text(move || {
                        head::commit_meta(copy, &meta.oid, &meta.author, meta.committed_at)
                    })
                    .modern_secondary()
                    .tabular_nums()
                    .truncate(),
                ),
        )
}
