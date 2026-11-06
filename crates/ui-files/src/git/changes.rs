//! Retained, virtualized status tree. Kit owns navigation/disclosure; this view
//! only projects captured Git paths and delegates leaf commands to GitPane.
#[cfg(test)]
mod tests;
mod tree;

use std::{
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, WeakEntity, Window,
    base::actions::Confirm,
    component::{
        Disableable as _, Icon, IconName, StyledExt as _,
        list::ListItem,
        tree::{Tree, TreeEntry, TreeEvent, TreeState},
    },
    div,
    prelude::FluentBuilder as _,
    rems,
};
use octarium_api::git::{GitChange, GitPath};
use octarium_domain::{settings::locale::SupportedLocale, workspace::WorkspaceFileId};
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_theme::{MaterialTokens, typography};

use super::{GitPane, model};

#[derive(Clone)]
pub(super) struct ChangeRow {
    pub id: SharedString,
    pub label: String,
    pub path: GitPath,
    pub file: Option<WorkspaceFileId>,
    pub disk_file: Option<WorkspaceFileId>,
    pub staged: bool,
    pub change: GitChange,
    pub conflict: bool,
    pub mutable: bool,
}
impl ChangeRow {
    pub fn group(&self) -> usize {
        if self.conflict {
            0
        } else if !self.staged {
            1
        } else {
            2
        }
    }
}

pub(super) struct ChangeTree {
    pub pane: Option<WeakEntity<GitPane>>,
    tree: Entity<TreeState>,
    rows: Vec<ChangeRow>,
    lookup: Rc<BTreeMap<SharedString, ChangeRow>>,
    collapsed: HashSet<SharedString>,
    busy: bool,
    empty: MessageId,
    locale: SupportedLocale,
    _subscription: Subscription,
}
impl ChangeTree {
    pub fn new(cx: &mut Context<Self>) -> Self {
        octarium_component::shortcuts::init(cx);
        let tree = cx.new(|cx| TreeState::new(cx));
        let subscription = cx.subscribe(&tree, |view, _, event, _| match event {
            TreeEvent::Expanded(id) => {
                view.collapsed.remove(id);
            }
            TreeEvent::Collapsed(id) => {
                view.collapsed.insert(id.clone());
            }
        });
        Self {
            pane: None,
            tree,
            rows: Vec::new(),
            lookup: Rc::default(),
            collapsed: HashSet::new(),
            busy: false,
            empty: MessageId::GitLoading,
            locale: SupportedLocale::EnUs,
            _subscription: subscription,
        }
    }
    pub fn sync(
        &mut self,
        rows: Vec<ChangeRow>,
        busy: bool,
        empty: MessageId,
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        self.lookup = Rc::new(
            rows.iter()
                .map(|row| (row.id.clone(), row.clone()))
                .collect(),
        );
        self.rows = rows;
        self.busy = busy;
        self.empty = empty;
        self.locale = locale;
        self.project(cx);
    }
    fn project(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .tree
            .read(cx)
            .selected_item()
            .map(|item| item.id.clone());
        let items = tree::items(&self.rows, &self.collapsed, self.locale);
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            // Do not reopen a collapsed parent merely to restore selection.
            let ix = selected.and_then(|id| tree.index_of(&id));
            tree.set_selected_index(ix, cx);
        });
        cx.notify();
    }
    pub fn set_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        self.locale = locale;
        self.project(cx);
    }
    #[cfg(test)]
    pub(super) fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tree.update(cx, |tree, cx| tree.focus(window, cx));
    }
    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let row = self
            .tree
            .read(cx)
            .selected_item()
            .and_then(|item| self.lookup.get(&item.id))
            .cloned();
        if let Some(row) = row {
            if let Some(pane) = &self.pane {
                let _ = pane.update(cx, |pane, cx| pane.open_row(&row, window, cx));
            }
            cx.stop_propagation();
        } else {
            cx.propagate();
        }
    }
}
impl Render for ChangeTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let presentation = RowPresentation {
            lookup: self.lookup.clone(),
            pane: self.pane.clone(),
            busy: self.busy,
            locale: self.locale,
        };
        let locale = self.locale;
        div()
            .id("git-changes-tree")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .capture_action(cx.listener(Self::confirm))
            .child(if self.rows.is_empty() {
                div()
                    .id("git-empty")
                    .test_support()
                    .p_3()
                    .text_sm()
                    .text_color(MaterialTokens::current(cx).on_surface_variant)
                    .child(I18n::new(locale).tr(self.empty, &[]))
                    .into_any_element()
            } else {
                Tree::new(&self.tree, move |_, entry, selected, window, cx| {
                    presentation.render(entry, selected, window, cx)
                })
                .into_any_element()
            })
    }
}

struct RowPresentation {
    lookup: Rc<BTreeMap<SharedString, ChangeRow>>,
    pane: Option<WeakEntity<GitPane>>,
    busy: bool,
    locale: SupportedLocale,
}
impl RowPresentation {
    fn render(
        &self,
        entry: &TreeEntry,
        selected: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> ListItem {
        let row = self.lookup.get(&entry.item().id);
        let pane = &self.pane;
        let busy = self.busy;
        let locale = self.locale;
        let tokens = MaterialTokens::current(cx);
        let id = entry.item().id.clone();
        let label = entry.item().label.clone();
        let group = entry.depth() == 0;
        let text = |id| I18n::new(locale).tr(id, &[]);
        let accessible = row
            .map(|row| format!("{} — {}", row.label, text(model::description(row.change))))
            .unwrap_or_else(|| label.to_string());
        let item = ListItem::new(id.clone())
            .selected(selected)
            .px_2()
            .py_0()
            .min_w_0()
            .h(typography::INTERFACE_CONTROL_HEIGHT)
            .accessibility_label(accessible.clone())
            .tooltip(move |window, cx| {
                octarium_component::overlay::tooltip(accessible.clone()).build(window, cx)
            });
        let mut content = div()
            .h_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .h_flex()
                    .min_w_0()
                    .flex_shrink_1()
                    // A grouping heading is not a filesystem ancestor. Only
                    // real path components indent, by half a rem per level.
                    // Compress this gutter first in narrow panes, keeping
                    // filenames and commands usable.
                    .child(
                        div()
                            .w(rems(entry.depth().saturating_sub(1) as f32 * 0.5))
                            .flex_shrink_1(),
                    )
                    .child(
                        div()
                            .w_3()
                            .h_4()
                            .flex_shrink_0()
                            .children(entry.is_folder().then(|| {
                                Icon::new(if entry.is_expanded() {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(typography::INTERFACE_ICON)
                                .text_color(tokens.on_surface_variant)
                            })),
                    ),
            )
            .when(!group, |content| {
                content.child(
                    div()
                        .id(format!("git-change-icon-{id}"))
                        .test_support()
                        .size(typography::INTERFACE_ICON)
                        .flex_shrink_0()
                        .children(crate::navigator::tree_icon_element(
                            &label,
                            row.is_none(),
                            entry.is_expanded(),
                            window,
                            cx,
                        )),
                )
            })
            .child(
                div()
                    .id(format!("git-change-name-{id}"))
                    .test_support()
                    .flex_1()
                    .min_w(rems(1.5))
                    .truncate()
                    .text_size(if group {
                        typography::INTERFACE_SECONDARY.size
                    } else {
                        typography::FILE_TREE_LABEL.size
                    })
                    .line_height(typography::FILE_TREE_LABEL.line_height)
                    .text_color(if group {
                        tokens.on_surface_variant
                    } else {
                        tokens.on_surface
                    })
                    .when(group, |name| name.font_medium())
                    .when_some(
                        row.and_then(|row| model::tone(row.change, row.conflict)),
                        |name, tone| name.text_color(tone.color(&tokens)),
                    )
                    .child(label),
            );
        if let Some(row) = row {
            let open_row = row.clone();
            let action_row = row.clone();
            let open_pane = pane.clone();
            let mutation = pane.clone();
            content = content
                .child(
                    div()
                        .id(format!("git-change-status-{id}"))
                        .test_support()
                        .w_3()
                        .flex_shrink_0()
                        .text_center()
                        .text_size(typography::INTERFACE_SECONDARY.size)
                        .line_height(typography::INTERFACE_SECONDARY.line_height)
                        .text_color(
                            model::tone(row.change, row.conflict)
                                .map(|tone| tone.color(&tokens))
                                .unwrap_or(tokens.on_surface_variant),
                        )
                        .child(model::symbol(row.change)),
                )
                .child(
                    octarium_component::controls::icon_action(
                        format!("open-{id}"),
                        IconName::File,
                        text(if row.file.is_some() {
                            MessageId::GitOpenFile
                        } else {
                            MessageId::GitUnsupportedPath
                        }),
                    )
                    .flex_shrink_0()
                    .disabled(row.file.is_none())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(pane) = &open_pane {
                            let _ =
                                pane.update(cx, |pane, cx| pane.open_row(&open_row, window, cx));
                        }
                    }),
                )
                .child(
                    octarium_component::controls::icon_action(
                        format!("mutate-{id}"),
                        if row.staged {
                            IconName::Minus
                        } else {
                            IconName::Plus
                        },
                        text(if !row.mutable {
                            MessageId::GitUnsupportedMutation
                        } else if row.staged {
                            MessageId::GitUnstage
                        } else {
                            MessageId::GitStage
                        }),
                    )
                    .flex_shrink_0()
                    .disabled(busy || !row.mutable)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(pane) = &mutation {
                            let _ = pane
                                .update(cx, |pane, cx| pane.mutate_row(&action_row, window, cx));
                        }
                    }),
                );
        }
        item.child(content)
    }
}
