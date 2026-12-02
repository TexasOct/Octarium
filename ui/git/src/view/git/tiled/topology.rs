//! The branch tree and its immutable merge-base comparisons.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_api::git::{
    GitBranchNode, GitBranchTopology, GitCommit, GitCommitTarget, GitGraphQuery, GitObservation,
};
use octarium_i18n::message::MessageId;
use octarium_ui_component::badge::BadgeTone;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

use super::{
    GitCopy, GitModel, GitTile, TileControls, branch_name, head, icon_action, labels, read_button,
    tr,
};
use crate::reader::GitAction;

/// The branch rail starts at this width and never shrinks below the minimum
/// while the pane still has room for a detail beside it.
const RAIL_DEFAULT: f32 = 310.0;
const RAIL_MIN: f32 = 180.0;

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

pub(super) fn panel<M: GitModel>(
    model: Signal<M>,
    tile: Memo<Option<GitTile>>,
    visible: Signal<bool>,
    controls: TileControls,
    graph_branch: Signal<Option<String>>,
    copy: GitCopy,
) -> impl IntoElement {
    let selected = signal(None::<String>);
    let entries = computed(move || model.with(|m| m.git().topology.clone()));
    // The branch rail and its detail form one resizable split; the ratio is the
    // reader's choice until the pane is too narrow to honour it.
    let rail_size = signal(Size::new(Points(0.0), Points(0.0)));

    let rail_ratio = signal(None::<f32>);
    let blocked = computed(move || model.with(|m| m.composing()));
    let split = computed(move || {
        let size = rail_size.get();
        let seam = if size.width.0 > 0.0 {
            dimension::RESIZE_HANDLE.min(size.width.0)
        } else {
            0.0
        };
        let available = (size.width.0 - seam).max(0.0);
        let min = RAIL_MIN.min(available * 0.5);
        let default = (RAIL_DEFAULT / available.max(1.0)).clamp(0.25, 0.75);
        let rail = (available * rail_ratio.get().unwrap_or(default)).clamp(min, available - min);
        octarium_ui_surface::dock::splitter::SplitterLayout {
            bounds: [rail, 0.0, seam, size.height.0],
            available,
            ratio: rail / available.max(1.0),
        }
    });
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
        let baseline = obs.value.baseline.clone();
        let mut tree = view().flex_col().gap(px(space::XS)).p(px(space::SM));
        for node in rows {
            let reference = node.branch.reference.clone();
            let role = labels::branch_role(&reference);
            let label = branch_name(&reference);
            let current = node.branch.current;
            let state = status(copy, node);
            let state_chip = state.clone();
            let tone = status_tone(node);
            let is_baseline = Some(&reference) == baseline.as_ref();
            let depth = ancestry(&obs.value, node).len().saturating_sub(1);
            let ahead = node.ahead.unwrap_or(0);
            let behind = node.behind.unwrap_or(0);
            let tip = head::short_oid(&node.tip.oid).to_owned();
            let upstream = node
                .branch
                .upstream
                .clone()
                .map(|upstream| (labels::branch_role(&upstream), branch_name(&upstream)));
            let worktree = obs
                .value
                .worktrees
                .iter()
                .find(|w| w.branch.as_deref() == Some(reference.as_str()) && !w.bare && !w.detached)
                .map(|w| (w.path.to_string_lossy().into_owned(), w.main));
            let chosen = {
                let reference = reference.clone();
                computed(move || match selected.get().as_deref() {
                    Some(picked) => picked == reference.as_str(),
                    None => is_baseline,
                })
            };
            let mut card = view()
                .flex_col()
                .gap(px(space::XS))
                .w_full()
                .min_w(px(0.0))
                .px(px(space::SM))
                .py(px(space::XS))
                .rounded(px(style::shape::CONTROL))
                .border(px(dimension::BORDER))
                .border_color(move || {
                    if chosen.get() {
                        style::tint(role, 0.40)
                    } else {
                        style::color(ColorRole::SoftBorder)
                    }
                })
                .bg(move || {
                    if chosen.get() {
                        style::tint(role, 0.10)
                    } else {
                        style::color(ColorRole::Inset)
                    }
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::XS))
                        .min_w(px(0.0))
                        .child(octarium_ui_component::badge::dot(move || role))
                        .child(
                            text(label)
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .modern_type(style::typography::TAB)
                                .text_color(style::color(ColorRole::Text)),
                        )
                        .child(when(
                            move || current,
                            move || {
                                labels::status_chip(
                                    move || tr(copy, MessageId::GitHeadTag),
                                    BadgeTone::Accent,
                                )
                            },
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .flex_wrap()
                        .gap(px(space::XS))
                        .min_w(px(0.0))
                        .child(text(move || state.clone()).flex_none().modern_secondary())
                        .child(
                            text(move || format!("↑{ahead} · ↓{behind}"))
                                .flex_none()
                                .tabular_nums()
                                .modern_secondary(),
                        )
                        .child(divergence_bar(ahead, behind))
                        .child(
                            text(move || tip.clone())
                                .flex_none()
                                .tabular_nums()
                                .modern_secondary()
                                .text_color(style::color(ColorRole::Quiet)),
                        ),
                );
            if let Some((upstream_role, upstream_label)) = upstream {
                card = card.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::XS))
                        .min_w(px(0.0))
                        .child(labels::branch_chip(
                            move || upstream_label.clone(),
                            move || upstream_role,
                        )),
                );
            }
            if let Some((path, main)) = worktree {
                card = card.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::XXS))
                        .min_w(px(0.0))
                        .child(
                            style::icon("worktree")
                                .size(px(dimension::FILE_TREE_ICON))
                                .flex_none()
                                .text_color(style::color(ColorRole::Quiet)),
                        )
                        .child(
                            text(move || path.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .modern_secondary(),
                        )
                        .child(when(
                            move || main,
                            move || {
                                labels::status_chip(
                                    move || tr(copy, MessageId::GitMainWorktree),
                                    BadgeTone::Neutral,
                                )
                            },
                        ))
                        .child(when(
                            move || !main,
                            move || {
                                labels::status_chip(
                                    move || tr(copy, MessageId::GitWorktrees),
                                    BadgeTone::Neutral,
                                )
                            },
                        )),
                );
            }
            tree = tree.child(
                view()
                    .flex_row()
                    .items_center()
                    .min_w(px(0.0))
                    .child(style::git_tree_guides(depth))
                    .child(
                        read_button()
                            .flex_1()
                            .min_w(px(0.0))
                            .px(px(space::XXS))
                            .justify_start()
                            .on_press(move || selected.set(Some(reference.clone())))
                            .child(card),
                    )
                    .child(
                        view()
                            .flex_none()
                            .px(px(space::XXS))
                            .child(labels::status_chip(move || state_chip.clone(), tone)),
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
        let role = labels::branch_role(&reference);
        let copy_name = name.clone();
        let state = status(copy, node);
        let tone = status_tone(node);
        let ahead = node.ahead.unwrap_or(0);
        let behind = node.behind.unwrap_or(0);
        let tip_oid = node.tip.oid.clone();
        let mut chain = view()
            .flex_row()
            .items_center()
            .gap(px(space::XXS))
            .flex_wrap();
        for (index, entry) in ancestry(&obs.value, node).into_iter().enumerate() {
            if index > 0 {
                chain = chain.child(
                    style::icon("chevron-right")
                        .size(px(dimension::COMPACT_ICON))
                        .text_color(style::color(ColorRole::Quiet)),
                );
            }
            let entry_reference = entry.branch.reference.clone();
            let entry_label = branch_name(&entry_reference);
            let entry_role = labels::branch_role(&entry_reference);
            chain = chain.child(
                read_button()
                    .flex_none()
                    .px(px(space::XXS))
                    .justify_start()
                    .on_press(move || selected.set(Some(entry_reference.clone())))
                    .child(labels::branch_chip(
                        move || entry_label.clone(),
                        move || entry_role,
                    )),
            );
        }
        let mut timeline = view().flex_col().gap(px(space::XXS));
        let count = node.commits.len();
        for (index, commit) in node.commits.iter().rev().enumerate() {
            let is_tip = commit.oid == tip_oid;
            timeline = timeline.child(timeline_row(
                target(&obs, commit.clone(), None),
                navigate.clone(),
                copy,
                is_tip,
                index == 0,
                index + 1 == count,
            ));
        }
        let mut detail = view()
            .flex_col()
            .gap(px(space::SM))
            .p(px(space::MD))
            .min_w(px(0.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(space::XS))
                    .px(px(space::MD))
                    .py(px(space::SM))
                    .rounded(px(style::shape::CARD))
                    .border(px(dimension::BORDER))
                    .border_color(style::tint(role, 0.32))
                    .bg(style::color(ColorRole::Inset))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(space::XS))
                            .min_w(px(0.0))
                            .child(octarium_ui_component::badge::dot(move || role))
                            .child(
                                text(name)
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .modern_type(style::typography::HEADING)
                                    .text_color(style::color(ColorRole::Text)),
                            )
                            .child(labels::status_chip(move || state.clone(), tone))
                            .child(
                                icon_action("copy", copy, MessageId::GitCopyBranch).on_press(
                                    move || {
                                        drop(nsh_core::element::set_clipboard(copy_name.clone()));
                                    },
                                ),
                            )
                            .child(
                                icon_action("git-branch", copy, MessageId::GitTopologyFilter)
                                    .on_press(move || {
                                        graph_branch.set(Some(reference.clone()));
                                        visible.set(false);
                                    }),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(space::XS))
                            .flex_wrap()
                            .child(
                                text(move || format!("↑{ahead} · ↓{behind}"))
                                    .tabular_nums()
                                    .modern_secondary(),
                            )
                            .child(divergence_bar(ahead, behind))
                            .child(
                                text(move || head::short_oid(&tip_oid).to_owned())
                                    .modern_secondary()
                                    .tabular_nums(),
                            ),
                    ),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(space::XS))
                    .child(text(move || tr(copy, MessageId::GitTopologyBase)).modern_secondary())
                    .child(chain),
            );
        if let Some(base) = &node.base {
            let cumulative = target(&obs, node.tip.clone(), Some(base.oid.clone()));
            let open_range = navigate.clone();
            detail = detail
                .child(text(move || tr(copy, MessageId::GitTopologyBase)).modern_secondary())
                .child(commit_row(
                    target(&obs, base.clone(), None),
                    navigate.clone(),
                    copy,
                ))
                .child(
                    read_button()
                        .w_full()
                        .justify_start()
                        .px(px(space::SM))
                        .py(px(space::XS))
                        .on_press(move || open_range(cumulative.clone()))
                        .child(
                            text(move || tr(copy, MessageId::GitTopologyCompare))
                                .modern_secondary(),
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
                    .child(
                        style::icon("worktree")
                            .flex_none()
                            .text_color(style::color(ColorRole::Quiet)),
                    )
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
        detail = detail.child(
            view()
                .flex_col()
                .gap(px(space::XXS))
                .child(text(move || tr(copy, MessageId::GitTileLinear)).modern_secondary())
                .child(timeline),
        );
        Some(detail)
    });
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .gap(px(space::SM))
                .px(px(space::SM))
                .py(px(space::XS))
                .bg(style::color(ColorRole::Chrome))
                .border_b(px(dimension::BORDER))
                .border_color(style::color(ColorRole::SoftBorder))
                .child(
                    text(move || tr(copy, MessageId::GitTopology))
                        .flex_none()
                        .modern_type(style::typography::TAB)
                        .text_color(style::color(ColorRole::Text)),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::XXS))
                        .child(
                            style::icon("git-branch")
                                .size(px(dimension::COMPACT_ICON))
                                .text_color(style::color(ColorRole::Quiet)),
                        )
                        .child(
                            text(move || {
                                entries
                                    .with(|obs| obs.as_ref().map_or(0, |obs| obs.value.nodes.len()))
                                    .to_string()
                            })
                            .tabular_nums()
                            .modern_secondary(),
                        ),
                )
                .child(view().flex_1()),
        )
        .child(when(
            move || model.with(|m| m.git().topology_error.is_some()),
            move || {
                text(move || model.with(|m| m.git().topology_error.clone().unwrap_or_default()))
                    .modern_secondary()
                    .p(px(space::SM))
            },
        ))
        .child(when(
            move || entries.with(|obs| obs.as_ref().is_some_and(|obs| obs.value.nodes.is_empty())),
            move || {
                text(move || tr(copy, MessageId::GitNoBranches))
                    .modern_secondary()
                    .p(px(space::SM))
            },
        ))
        .child(
            view()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .on_layout(move |frame: &Bounds<Points>| {
                    if rail_size.get_untracked() != frame.size {
                        rail_size.set(frame.size);
                    }
                })
                .child(
                    view()
                        .test_id("git-topology-rail")
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(move || px(split.get().bounds[0]))
                        .overflow_hidden()
                        .child(
                            style::quiet_scroll()
                                .test_id("git-topology-branches")
                                .flex_1()
                                .min_h(px(0.0))
                                .child(list),
                        ),
                )
                .child(
                    view()
                        .absolute()
                        .left(move || {
                            let layout = split.get();
                            px(layout.bounds[0] + layout.bounds[2])
                        })
                        .right(px(0.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .overflow_hidden()
                        .child(style::quiet_scroll().flex_1().min_h(px(0.0)).child(details)),
                )
                .child(octarium_ui_surface::dock::splitter::hairline_splitter(
                    nsh_core::geometry::Axis::Horizontal,
                    split,
                    blocked,
                    move || tr(copy, MessageId::WorkspaceResizePane),
                    move || rail_ratio.set(None),
                    move |ratio| rail_ratio.set(Some(ratio)),
                )),
        )
}

fn status_tone(node: &GitBranchNode) -> BadgeTone {
    match (node.ahead, node.behind) {
        (None, _) => BadgeTone::Neutral,
        (Some(0), _) if node.parent.is_some() => BadgeTone::Success,
        (Some(_), Some(behind)) if behind > 0 => BadgeTone::Warning,
        _ => BadgeTone::Accent,
    }
}

fn divergence_bar(ahead: u64, behind: u64) -> View {
    let total = ahead.saturating_add(behind).max(1) as f32;
    const WIDTH: f32 = 72.0;
    let ahead_width = (ahead as f32 / total * WIDTH).max(if ahead > 0 { 2.0 } else { 0.0 });
    let behind_width = (behind as f32 / total * WIDTH).max(if behind > 0 { 2.0 } else { 0.0 });
    view()
        .flex_none()
        .flex_shrink(1.0)
        .flex_row()
        .w(px(WIDTH))
        .h(px(3.0))
        .rounded_full()
        .overflow_hidden()
        .bg(style::color(ColorRole::SoftBorder))
        .child(
            view()
                .flex_none()
                .h_full()
                .w(px(ahead_width))
                .bg(style::color(ColorRole::Success)),
        )
        .child(
            view()
                .flex_none()
                .h_full()
                .w(px(behind_width))
                .bg(style::color(ColorRole::Warning)),
        )
}

fn timeline_row(
    target: GitCommitTarget,
    open: Rc<dyn Fn(GitCommitTarget)>,
    copy: GitCopy,
    tip: bool,
    first: bool,
    last: bool,
) -> impl IntoElement {
    let title = target.commit.subject.clone();
    let meta = target.commit.clone();
    let oid = head::short_oid(&target.commit.oid).to_owned();
    view()
        .flex_row()
        .items_stretch()
        .gap(px(space::XS))
        .min_w(px(0.0))
        .child(
            view()
                .relative()
                .flex_none()
                .w(px(14.0))
                .child(when(
                    move || !first,
                    move || {
                        view()
                            .absolute()
                            .top(px(0.0))
                            .left(px(6.0))
                            .w(px(dimension::BORDER))
                            .h(px(14.0))
                            .bg(style::color(ColorRole::SoftBorder))
                    },
                ))
                .child(when(
                    move || !last,
                    move || {
                        view()
                            .absolute()
                            .top(px(14.0))
                            .bottom(px(0.0))
                            .left(px(6.0))
                            .w(px(dimension::BORDER))
                            .bg(style::color(ColorRole::SoftBorder))
                    },
                ))
                .child(
                    view()
                        .absolute()
                        .top(px(10.0))
                        .left(px(2.5))
                        .size(px(9.0))
                        .rounded_full()
                        .bg(style::color(if tip {
                            ColorRole::Accent
                        } else {
                            ColorRole::Chrome
                        }))
                        .border(px(1.5))
                        .border_color(style::color(if tip {
                            ColorRole::Accent
                        } else {
                            ColorRole::Quiet
                        })),
                ),
        )
        .child(
            read_button()
                .flex_1()
                .min_w(px(0.0))
                .justify_start()
                .px(px(space::XS))
                .py(px(space::XS))
                .on_press(move || open(target.clone()))
                .child(
                    view()
                        .flex_col()
                        .min_w(px(0.0))
                        .gap(px(space::XXS))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(space::XS))
                                .min_w(px(0.0))
                                .child(
                                    text(title)
                                        .min_w(px(0.0))
                                        .flex_1()
                                        .truncate()
                                        .text_color(style::color(ColorRole::Body)),
                                )
                                .child(when(
                                    move || tip,
                                    move || {
                                        labels::status_chip(
                                            move || tr(copy, MessageId::GitHeadTag),
                                            BadgeTone::Accent,
                                        )
                                    },
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(space::XS))
                                .child(text(move || oid.clone()).tabular_nums().modern_secondary())
                                .child(
                                    text(move || {
                                        head::commit_meta(
                                            copy,
                                            &meta.oid,
                                            &meta.author,
                                            meta.committed_at,
                                        )
                                    })
                                    .min_w(px(0.0))
                                    .truncate()
                                    .modern_secondary()
                                    .tabular_nums(),
                                ),
                        ),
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
        .justify_start()
        .min_w(px(0.0))
        .px(px(space::SM))
        .py(px(space::XS))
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
