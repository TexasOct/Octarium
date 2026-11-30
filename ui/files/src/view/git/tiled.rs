//! Workspace-scoped Inspector content. Host code owns only tile geometry and focus.
use std::{rc::Rc, time::Duration};

use nsh_base::{SelectItem, SelectValue, input};
use nsh_core::{
    element::{Painter, canvas},
    prelude::*,
};
use octarium_api::git::{GitCommitTarget, GitGraphCursor, GitGraphFilter, GitGraphQuery};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

use super::{FilesModel, GitCopy, Submit, commit_detail, head, read_button, tr};
use crate::git::{
    graph::{LaneRow, compute_graph_layout},
    reader::{GitAction, GitIntent, GitScope},
};

#[derive(Clone, PartialEq, Eq)]
pub struct GitTile {
    pub scope: GitScope,
    pub target: Option<GitCommitTarget>,
}

pub type Open = Rc<dyn Fn(GitScope, Option<GitCommitTarget>)>;
#[derive(Clone)]
pub struct OpenGitTile(pub Open);

pub fn icon_action(icon: &str, copy: GitCopy, label: MessageId) -> nsh_base::ButtonElement {
    style::icon_action_with_hint(icon, move || tr(copy, label))
        .accessibility_label(move || Some(tr(copy, label).into()))
}

#[derive(Clone)]
pub struct TileControls {
    pub open: Open,
    pub toggle_maximized: Rc<dyn Fn()>,
    pub close: Rc<dyn Fn()>,
}

pub fn pane<M: FilesModel>(
    model: Signal<M>,
    tile: Memo<Option<GitTile>>,
    submit: Submit,
    active: Memo<bool>,
    maximized: Signal<bool>,
    controls: TileControls,
    copy: GitCopy,
) -> impl IntoElement {
    let scoped = computed(move || {
        let tile = tile.get()?;
        model.with(|m| (m.git().scope.as_ref() == Some(&tile.scope)).then_some(tile))
    });
    let topology_open = signal(false);
    let branch = signal(
        model
            .with_untracked(|m| m.git().graph_filter.clone())
            .and_then(|filter| filter.branch),
    );
    effect(move || {
        if scoped.with(|tile| tile.as_ref().is_some_and(|tile| tile.target.is_some())) {
            topology_open.set(false);
        }
    });
    let detail = computed(move || {
        scoped.with(|tile| tile.as_ref().is_some_and(|tile| tile.target.is_some()))
    });
    let target_ready = computed(move || {
        scoped.with(|tile| {
            tile.as_ref()
                .and_then(|tile| tile.target.as_ref())
                .is_some_and(|target| model.with(|m| m.git().target.as_ref() == Some(target)))
        })
    });
    let read = {
        let submit = submit.clone();
        Rc::new(move |action| {
            let Some(tile) = scoped.get_untracked() else {
                return;
            };
            let generation = model.with_untracked(|m| m.git().generation);
            let _ = submit(GitIntent {
                scope: tile.scope,
                generation,
                action,
            });
        })
    };
    let refresh = read.clone();
    let show_graph = controls.open.clone();
    let maximize = controls.toggle_maximized.clone();
    let restore = controls.toggle_maximized;
    let close = controls.close;
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .px(px(space::SM))
        .h(px(dimension::PANE_HEADER))
        .flex_none()
        .border_b(px(dimension::BORDER))
        .border_color(move || {
            style::color(if active.get() {
                ColorRole::Accent
            } else {
                ColorRole::SoftBorder
            })
        })
        .child(style::icon("git-branch"))
        .child(
            text(move || {
                if topology_open.get() {
                    return format!("Git · {}", tr(copy, MessageId::GitTopology));
                }
                let title = scoped.get().and_then(|tile| tile.target).map_or_else(
                    || tr(copy, MessageId::GitTileGraph),
                    |target| head::short_oid(&target.commit.oid),
                );
                format!("Git · {title}")
            })
            .modern_secondary()
            .truncate()
            .min_w(px(0.0))
            .flex_1(),
        )
        .child(
            icon_action("refresh-cw", copy, MessageId::GitRefresh).on_press(move || {
                if topology_open.get_untracked() {
                    refresh(topology::query());
                    return;
                }
                let action = scoped.get_untracked().and_then(|tile| tile.target).map_or(
                    graph_action(
                        model
                            .with_untracked(|m| m.git().graph_filter.clone())
                            .unwrap_or_default(),
                        None,
                    ),
                    GitAction::Changes,
                );
                refresh(action);
            }),
        )
        .child(when(
            move || !maximized.get(),
            move || {
                let maximize = maximize.clone();
                icon_action("maximize", copy, MessageId::GitTileMaximize)
                    .on_press(move || maximize())
            },
        ))
        .child(when(
            move || maximized.get(),
            move || {
                let restore = restore.clone();
                icon_action("minimize", copy, MessageId::GitTileRestore).on_press(move || restore())
            },
        ))
        .child(icon_action("close", copy, MessageId::GitTileClose).on_press(move || close()));
    let controls_for_topology = controls.open.clone();
    let tabs = view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .px(px(space::SM))
        .h(px(dimension::PANE_HEADER))
        .flex_none()
        .border_b(px(dimension::BORDER))
        .border_color(style::color(ColorRole::SoftBorder))
        .child(
            read_button()
                .selected(move || detail.get())
                .on_press({
                    let open = controls.open.clone();
                    move || {
                        if let Some((scope, target)) = model
                            .with_untracked(|m| m.git().scope.clone().zip(m.git().target.clone()))
                        {
                            open(scope, Some(target));
                        }
                    }
                })
                .disabled(move || model.with(|m| m.git().target.is_none()))
                .child(text(move || tr(copy, MessageId::GitTileCommit)).modern_secondary()),
        )
        .child(
            read_button()
                .selected(move || !detail.get() && !topology_open.get())
                .on_press(move || {
                    topology_open.set(false);
                    if let Some(tile) = scoped.get_untracked() {
                        show_graph(tile.scope, None)
                    }
                })
                .child(text(move || tr(copy, MessageId::GitTileGraph)).modern_secondary()),
        )
        .child(
            read_button()
                .selected(move || topology_open.get())
                .on_press({
                    let read = read.clone();
                    move || {
                        if let Some(tile) = scoped.get_untracked() {
                            (controls_for_topology)(tile.scope, None);
                        }
                        topology_open.set(true);
                        read(topology::query());
                    }
                })
                .child(text(move || tr(copy, MessageId::GitTopology)).modern_secondary()),
        );
    let detail_body = view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || !detail.get(), |s| s.hidden())
        .child(
            view()
                .px(px(space::MD))
                .py(px(space::SM))
                .child(
                    text(move || {
                        scoped
                            .get()
                            .and_then(|tile| tile.target)
                            .map(|t| t.commit.subject)
                            .unwrap_or_default()
                    })
                    .modern_type(style::typography::HEADING),
                )
                .child(
                    text(move || {
                        scoped
                            .get()
                            .and_then(|tile| tile.target)
                            .map(|t| {
                                head::commit_meta(
                                    copy,
                                    &t.commit.oid,
                                    &t.commit.author,
                                    t.commit.committed_at,
                                )
                            })
                            .unwrap_or_default()
                    })
                    .modern_secondary()
                    .tabular_nums(),
                ),
        )
        .child(when(
            move || detail.get() && model.with(|m| m.git().loading),
            move || text(move || tr(copy, MessageId::GitLoading)).modern_secondary(),
        ))
        .child(
            style::quiet_scroll()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || !target_ready.get(), |s| s.hidden())
                .child(commit_detail(
                    model,
                    submit,
                    computed(move || !target_ready.get() || model.with(|m| m.git().loading)),
                    copy,
                    true,
                )),
        );
    let hide_graph = computed(move || detail.get() || topology_open.get());
    let graph_body = graph(
        model,
        scoped,
        hide_graph,
        read,
        controls.open.clone(),
        copy,
        branch,
    );
    let topology_body = topology::panel(model, scoped, topology_open, controls.open, branch, copy);
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .style_when(move || scoped.get().is_none(), |s| s.hidden())
        .test_id("workspace-git-tile")
        .child(header)
        .child(tabs)
        .child(when(
            move || model.with(|m| m.git().error.is_some()),
            move || {
                text(move || model.with(|m| m.git().error.clone().unwrap_or_default()))
                    .modern_secondary()
            },
        ))
        .child(detail_body)
        .child(graph_body)
        .child(topology_body)
}

mod topology;

const ROW: f32 = 32.0;
const STEP: f32 = 10.0;
const MAX_LANES: usize = 16;

type Read = Rc<dyn Fn(GitAction)>;

fn graph<M: FilesModel>(
    model: Signal<M>,
    tile: Memo<Option<GitTile>>,
    detail: Memo<bool>,
    read: Read,
    open: Open,
    copy: GitCopy,
    branch: Signal<Option<String>>,
) -> impl IntoElement {
    let initial = model
        .with_untracked(|m| m.git().graph_filter.clone())
        .unwrap_or_default();
    let linear = signal(initial.first_parent);
    let search = signal(initial.search.unwrap_or_default());
    let settled_search = signal(search.get_untracked());
    let search_revision = signal(0u64);
    let asked = signal(None::<(u64, GitGraphCursor)>);
    let desired = computed(move || GitGraphFilter {
        branch: branch.get(),
        search: Some(settled_search.get().trim().to_owned()).filter(|text| !text.is_empty()),
        first_parent: linear.get(),
    });
    let last_query = signal(None);
    let graph_ready =
        computed(move || model.with(|m| m.git().graph_filter.as_ref() == Some(&desired.get())));
    let scroll = element_ref();
    effect({
        let read = read.clone();
        move || {
            let query = desired.get();
            let scope = tile.with(|tile| tile.as_ref().map(|t| t.scope.clone()));
            if detail.get() || scope.is_none() || model.with(|m| m.git().loading) {
                return;
            }
            let identity = (scope, query.clone());
            if last_query.get_untracked().as_ref() != Some(&identity) {
                last_query.set(Some(identity));
                if !graph_ready.get_untracked() {
                    asked.set(None);
                    scroll.scroll_to_offset(px(0.0), false);
                    read(graph_action(query, None));
                }
            }
        }
    });
    let rows = computed(move || {
        if !graph_ready.get() {
            return vec![];
        }
        model.with(|m| {
            let Some(snapshot) = &m.git().graph else {
                return vec![];
            };
            let commits = &snapshot.value.commits;
            // A filtered list omits intermediate edges: do not draw a rail
            // through an ancestor that the current search has hidden.
            let mut layout_input = commits.clone();
            let query = desired.get();
            if query.search.is_some() {
                let visible = commits
                    .iter()
                    .map(|commit| commit.oid.as_str())
                    .collect::<std::collections::HashSet<_>>();
                for commit in &mut layout_input {
                    commit.parents.retain(|oid| visible.contains(oid.as_str()));
                }
            }
            compute_graph_layout(&layout_input, query.first_parent)
                .into_iter()
                .zip(commits.iter().cloned())
                .map(|(rail, commit)| {
                    let target = GitCommitTarget {
                        workspace: snapshot.workspace.clone(),
                        service: snapshot.service.clone(),
                        repository: snapshot.repository.clone(),
                        commit,
                        range_base: None,
                    };
                    (Rc::new(rail), target)
                })
                .collect::<Vec<_>>()
        })
    });
    let graph_width = computed(move || {
        rows.with(|rows| {
            let lanes = rows
                .iter()
                .flat_map(|(row, _)| {
                    std::iter::once(row.lane)
                        .chain(row.rails.iter().chain(&row.parents).map(|entry| entry.0))
                })
                .max()
                .unwrap_or(0);
            (lanes.min(MAX_LANES - 1) + 1) as f32 * STEP
        })
    });
    let can_page = computed(move || {
        graph_ready.get()
            && model.with(|m| {
                let git = m.git();
                !git.loading
                    && git.graph_error.is_none()
                    && git
                        .graph
                        .as_ref()
                        .is_some_and(|page| page.value.next.is_some())
            })
    });
    let load_older = {
        let read = read.clone();
        move || {
            if !can_page.get_untracked() {
                return;
            }
            if let Some((revision, cursor)) = model.with_untracked(|m| {
                let graph = m.git().graph.as_ref()?;
                Some((graph.revision, graph.value.next.clone()?))
            }) && asked.get_untracked().as_ref() != Some(&(revision, cursor.clone()))
            {
                asked.set(Some((revision, cursor.clone())));
                read(graph_action(desired.get_untracked(), Some(cursor)));
            }
        }
    };
    let scroll_older = load_older.clone();
    let list = virtual_list(
        move || rows.with(Vec::len),
        move |position| {
            let open = open.clone();
            let row = computed(move || rows.with(|rows| rows.get(position.index()).cloned()));
            view().min_w(px(0.0)).child(each(
                move || row.get().into_iter().collect::<Vec<_>>(),
                |(_, t)| t.commit.oid.clone(),
                move |entry, _| {
                    let open = open.clone();
                    read_button()
                        .h(px(ROW))
                        .w_full()
                        .min_w(px(0.0))
                        .selected(move || {
                            model.with(|m| m.git().target.as_ref() == Some(&entry.get().1))
                        })
                        .on_press(move || {
                            let Some(tile) = tile.get_untracked() else {
                                return;
                            };
                            let target = entry.get_untracked().1;
                            if model.with_untracked(|m| {
                                !m.git().loading && m.git().knows_commit(&target)
                            }) {
                                open(tile.scope, Some(target));
                            }
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(space::SM))
                                .w_full()
                                .min_w(px(0.0))
                                .child(
                                    canvas(move || {
                                        let (row, target) = entry.get();
                                        paint(
                                            &row,
                                            target.commit.parents.len() > 1,
                                            head::is_head(model, &target.commit.oid),
                                        )
                                    })
                                    .w(move || px(graph_width.get()))
                                    .h(px(ROW))
                                    .flex_none(),
                                )
                                .child(
                                    text(move || entry.get().1.commit.subject)
                                        .truncate()
                                        .min_w(px(0.0))
                                        .flex_1()
                                        .modern_secondary(),
                                )
                                .child(
                                    text(move || entry.get().1.commit.author)
                                        .truncate()
                                        .max_w(px(92.0))
                                        .modern_secondary(),
                                )
                                .child(
                                    text(move || head::short_oid(&entry.get().1.commit.oid))
                                        .tabular_nums()
                                        .modern_secondary(),
                                ),
                        )
                },
            ))
        },
    )
    .element_ref(&scroll)
    .estimated_item_size(px(ROW))
    .load_more_threshold(0.5)
    .on_load_more(move || {
        if !detail.get_untracked() && tile.get_untracked().is_some() {
            scroll_older();
        }
    })
    .keys(move || {
        rows.with(|rows| {
            rows.iter()
                .map(|(_, t)| t.commit.oid.clone())
                .collect::<Vec<_>>()
        })
    })
    .flex_1()
    .min_h(px(0.0));
    let yield_keyboard = use_context::<octarium_ui_theme::occlusion::KeyboardYield>();
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || detail.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .px(px(space::SM))
                .child(
                    style::settings_select()
                        .items(move || {
                            let mut items = vec![SelectItem::new(
                                "",
                                tr(copy, MessageId::GitGraphAllBranches),
                            )];
                            model.with(|m| {
                                if let Some(page) = &m.git().graph {
                                    items.extend(page.value.branches.iter().map(|b| {
                                        SelectItem::new(
                                            b.reference.clone(),
                                            branch_name(&b.reference),
                                        )
                                    }));
                                }
                            });
                            items
                        })
                        .value(move || {
                            SelectValue::Controlled(Some(branch.get().unwrap_or_default().into()))
                        })
                        .accessibility_label(move || Some(tr(copy, MessageId::GitBranches).into()))
                        .on_change(move |value: &Option<SharedString>| {
                            branch.set(
                                value
                                    .as_ref()
                                    .map(ToString::to_string)
                                    .filter(|value| !value.is_empty()),
                            );
                        }),
                )
                .child(
                    input()
                        .label(move || tr(copy, MessageId::GitGraphSearch))
                        .placeholder(move || tr(copy, MessageId::GitGraphSearch))
                        .value(move || search.get())
                        .on_focus(move || {
                            if let Some(yield_keyboard) = &yield_keyboard {
                                (yield_keyboard.0)();
                            }
                        })
                        .on_change(move |value: &str| {
                            let value = value[..value.floor_char_boundary(256)].to_owned();
                            search.set(value.clone());
                            let revision = search_revision.get_untracked().wrapping_add(1);
                            search_revision.set(revision);
                            set_timeout(Duration::from_millis(175), move || {
                                if search_revision.try_get() == Some(revision) {
                                    settled_search.try_set(value);
                                }
                            });
                        })
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(
                    icon_action("git-branch", copy, MessageId::GitTileGraph)
                        .selected(move || !linear.get())
                        .on_press(move || linear.set(false)),
                )
                .child(
                    icon_action("list", copy, MessageId::GitTileLinear)
                        .selected(move || linear.get())
                        .on_press(move || linear.set(true)),
                )
                .child(
                    icon_action("chevron-down", copy, MessageId::GitGraphMore)
                        .disabled(move || !can_page.get())
                        .on_press(load_older),
                ),
        )
        .child(when(
            move || rows.with(Vec::is_empty) && model.with(|m| m.git().graph_error.is_none()),
            move || {
                text(move || {
                    tr(
                        copy,
                        if model.with(|m| m.git().loading) {
                            MessageId::GitLoading
                        } else if can_page.get() {
                            MessageId::GitGraphContinueSearch
                        } else {
                            MessageId::GitEmptyLog
                        },
                    )
                })
                .modern_secondary()
            },
        ))
        .child(when(
            move || model.with(|m| m.git().graph_error.is_some()),
            move || {
                text(move || model.with(|m| m.git().graph_error.clone().unwrap_or_default()))
                    .modern_secondary()
            },
        ))
        .child(list)
}

fn graph_action(filter: GitGraphFilter, cursor: Option<GitGraphCursor>) -> GitAction {
    GitAction::Graph(GitGraphQuery {
        filter,
        cursor,
        topology: false,
        limit: 100,
    })
}

fn branch_name(full_ref: &str) -> String {
    full_ref
        .strip_prefix("refs/heads/")
        .or_else(|| full_ref.strip_prefix("refs/remotes/"))
        .unwrap_or(full_ref)
        .to_owned()
}

fn paint(row: &LaneRow, merge: bool, head: bool) -> Painter {
    let x = |lane: usize| (lane.min(MAX_LANES - 1) as f32 + 0.5) * STEP;
    let center = ROW / 2.0;
    let ink = |index| {
        let color: AdaptiveColor = style::color(style::git_lane(index)).into();
        if dark() { color.dark } else { color.light }
    };
    let mut p = Painter::new().line_width(1.3);
    for &(lane, color) in &row.rails {
        p = p
            .stroke_color(ink(color))
            .begin_path()
            .move_to(x(lane), 0.)
            .line_to(x(lane), ROW)
            .stroke();
    }
    let origin = x(row.lane);
    if row.incoming {
        p = p
            .stroke_color(ink(row.color))
            .begin_path()
            .move_to(origin, 0.)
            .line_to(origin, center)
            .stroke();
    }
    for &(lane, color) in &row.parents {
        let dest = x(lane);
        p = p
            .stroke_color(ink(color))
            .begin_path()
            .move_to(origin, center);
        p = if lane == row.lane {
            p.line_to(dest, ROW)
        } else {
            p.bezier_curve_to(
                Point::new(px(origin), px(center + 8.)),
                Point::new(px(dest), px(ROW - 8.)),
                Point::new(px(dest), px(ROW)),
            )
        }
        .stroke();
    }
    let node = |p: Painter, radius| {
        p.begin_path()
            .arc(origin, center, radius, 0., std::f32::consts::TAU)
    };
    // Mask the underlying edge so merge nodes read as hollow rings.
    let background: AdaptiveColor = style::color(ColorRole::Overlay).into();
    let fill = if merge {
        if dark() {
            background.dark
        } else {
            background.light
        }
    } else {
        ink(row.color)
    };
    p = node(p.fill_color(fill), 3.1).fill();
    if merge || head {
        p = node(p.stroke_color(ink(row.color)), if head { 4.6 } else { 3.1 }).stroke();
    }
    p
}
