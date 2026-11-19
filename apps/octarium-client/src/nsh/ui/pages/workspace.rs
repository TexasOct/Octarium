//! Workspace landing, pane layout and retained native hosts.
mod inspector;
use std::{cell::RefCell, rc::Rc};

pub(in crate::nsh) use inspector::workspace_inspector;
use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ModernStyled, dimension, space, typography};

use crate::nsh::{
    ui::{dock::pane_card, hosts::terminal as terminal_hosts, shell::layout::Layout},
    window::{ViewState, pane::projection::Pane},
};

pub(in crate::nsh) fn workspace_landing(
    state: ViewState,
    layout: Layout,
    settings_open: Signal<bool>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> View {
    use octarium_i18n::message::MessageId;
    let model = state.model;
    let add = state.clone();
    let select = state.clone();
    let tr = move |id| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(space::XL))
        .style_when(
            move || {
                settings_open.get()
                    || model.with(|m| m.selected.is_some())
                    || state
                        .page
                        .with(|page| *page != crate::nsh::window::Page::Workspace)
            },
            |s| s.hidden(),
        )
        .child(
            view()
                .flex_col()
                .w_full()
                .max_w(px(dimension::READING_MAX))
                .gap(px(space::MD))
                .child(text(move || tr(MessageId::ShellNoWorkspace)).modern_type(typography::UI))
                .child(text(move || tr(MessageId::ShellNoWorkspaceDetail)).modern_secondary())
                .child(each(
                    move || model.with(|m| m.workspaces.clone()),
                    |row| row.key.clone(),
                    move |row, _| {
                        let select = select.clone();
                        let workspace_layout = layout.clone();
                        style::label_action("folder")
                            .on_press(move || {
                                select.select_workspace(row.get_untracked().key);
                                workspace_layout.open_session(&select);
                            })
                            .child(text(move || row.get().title))
                    },
                ))
                .child(
                    style::label_action("plus")
                        .on_press(move || {
                            add.add_project(
                                tr(MessageId::NavigatorAddProjectFolder),
                                tr(MessageId::NavigatorAddProject),
                            )
                        })
                        .child(text(move || tr(MessageId::NavigatorAddProject))),
                ),
        )
}

/// Equality-filter the shell visibility facts before they reach native ancestor
/// styles. A draft edit publishes the model, not a new workspace appearance.
pub(in crate::nsh) fn workspace_area(
    state: &ViewState,
    layout: &Layout,
    settings_open: Signal<bool>,
) -> View {
    let model = state.model;
    let page = state.page;
    let no_workspace = computed(move || {
        model.with(|m| m.selected.is_none())
            || page.with(|page| *page != crate::nsh::window::Page::Workspace)
    });
    let gap = layout.gap;
    octarium_ui_surface::window::retained_page(move || settings_open.get() || no_workspace.get())
        .relative()
        .flex_row()
        .px(move || px(gap.get()))
        .py(move || px(gap.get()))
}

/// One permanent relative parent; splitting never reparents a native editor.
pub(in crate::nsh) fn workspace_tiles(
    state: ViewState,
    layout: Layout,
    ui_family: Memo<Option<String>>,
    file_family: Memo<String>,
    terminal_family: Memo<String>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    syntax: Option<octarium_ui_syntax::service::SyntaxService>,
) -> impl IntoElement {
    use crate::nsh::ui::dock::projection as tiles;
    let size = signal((0.0, 0.0));
    // Internal seams reserve only the divider stroke, not the shell's outer inset.
    let gap = computed(|| dimension::BORDER);
    let projection = tiles::projection(state.clone(), size, gap, dimension::SPLIT_PANE_MIN);
    let card_layout = layout.clone();
    let drag_root = element_ref();
    let mut root = view()
        .element_ref(&drag_root)
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            size.set((bounds.size.width.0, bounds.size.height.0))
        })
        .child(tiles::retained(state.clone(), projection, move |leaf| {
            let pane = Pane::new(&leaf);
            pane_card(leaf, card_layout.clone(), pane, ui_family, copy).into_element()
        }));
    root = root.child(crate::nsh::ui::hosts::file::retained(
        state.clone(),
        projection,
        file_family,
        copy,
        syntax,
    ));
    root = root.child(terminal_hosts::retained(
        state.clone(),
        projection,
        terminal_family,
        copy,
    ));
    let host_state = state.clone();
    let host_layout = layout.clone();
    let retained = state.clone();
    root = root.child(crate::nsh::ui::hosts::session::readings(
        retained,
        move |hosts| {
            let placement_state = host_state.clone();
            let leaf = computed(move || {
                hosts.with(|hosts| {
                    hosts
                        .iter()
                        .find_map(|host| placement_state.host_leaf(&host.id))
                })
            });
            let rect = computed(move || {
                let leaf = leaf.get()?;
                projection.with(|p| {
                    p.leaves
                        .iter()
                        .find(|(known, _)| *known == leaf)
                        .map(|(_, rect)| *rect)
                })
            });
            let reading_state = host_state.clone();
            let reading_visible = computed(move || {
                let Some(leaf) = leaf.get() else {
                    return false;
                };
                let owner = reading_state.for_leaf(leaf.0);
                rect.get().is_some()
                    && owner.session_surface.get()
                    && owner.selected_host().is_some_and(|selected| {
                        hosts.with(|hosts| hosts.iter().any(|host| host.id == selected.id))
                    })
            });
            let visible = computed(move || {
                rect.get().is_some()
                    && (reading_visible.get()
                        || hosts
                            .with(|hosts| hosts.iter().any(|host| host.composer.composing().get())))
            });
            let mut layout = host_layout.clone();
            layout.conversation_visible = visible;
            let focus = element_ref();
            let focus_state = host_state.clone();
            focus.on_focus_in(move || {
                if let Some(host) = hosts.with_untracked(|hosts| {
                    hosts
                        .iter()
                        .find(|host| focus_state.can_focus_host(host))
                        .cloned()
                }) {
                    focus_state.focus_host(&host);
                }
            });
            let clip_state = host_state.clone();
            octarium_ui_surface::dock::retained_tile_body(
                &focus,
                move || {
                    let rect = rect.get().unwrap_or_default();
                    [rect.x, rect.y, rect.width, rect.height]
                },
                move || visible.get(),
            )
            .min_w(px(0.0))
            .min_h(px(0.0))
            .child(octarium_ui_theme::native::clip_scope(
                focus,
                || 0.0,
                move || {
                    crate::nsh::ui::conversation_view::conversation_reading(
                        clip_state.clone(),
                        layout.clone(),
                        reading_visible,
                        hosts,
                        true,
                        ui_family,
                        copy,
                    )
                    .into_element()
                },
            ))
            .into_element()
        },
    ));
    root.child(tiles::handles(state.clone(), projection, gap, copy))
        .child(crate::nsh::window::drag::overlay(
            state,
            drag_root,
            projection,
            gap,
            size.read_only(),
        ))
}
