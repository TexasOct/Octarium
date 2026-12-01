//! Header and empty content for a single Dock pane.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, dimension};

use crate::nsh::{
    ui::{
        conversation::conversation,
        shell::layout::{CompactPage, Layout},
    },
    window::{ViewState, pane::projection::Pane},
};

/// Leaf-local headers and honest empty states; native bodies are flat siblings.
pub(in crate::nsh::ui) fn pane_card(
    state: ViewState,
    layout: Layout,
    pane: Pane,
    presentation: (Memo<bool>, Memo<bool>),
    ui_family: Memo<Option<String>>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let (chrome, interactive) = presentation;
    let focus = element_ref();
    let activate = state.clone();
    state.leaf_focus.update(|refs| {
        refs.insert(state.leaf_id(), focus);
    });
    focus.on_focus_in(move || {
        if interactive.get_untracked() {
            activate.activate();
        }
    });
    let layout = layout.for_pane(&state, &pane);
    let header_hidden = layout.compact_editor();
    let back_layout = layout.clone();
    let back_state = state.clone();
    let back_copy = copy;
    let slot = state.git_tile;
    let id = state.leaf_id();
    let tile = computed(move || {
        slot.get()
            .filter(|(owner, _)| *owner == id)
            .map(|(_, tile)| tile)
    });
    let inspector = state.clone();
    view()
        .focusable(move || interactive.get())
        .style_when(move || !chrome.get(), |s| s.hidden())
        .element_ref(&focus)
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        // The workspace frame paints one reading background across all split panes.
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .test_id("workspace-pane-header")
                .style_when(
                    move || header_hidden.get() || tile.get().is_some(),
                    |s| s.hidden(),
                )
                .w_full()
                .flex_none()
                .pointer_events(move || {
                    if interactive.get() {
                        PointerEvents::Auto
                    } else {
                        PointerEvents::None
                    }
                })
                .border_b(px(dimension::BORDER))
                .border_color(style::color(ColorRole::SoftBorder))
                .child(when(
                    move || {
                        back_layout.compact.get()
                            && back_layout.compact_page.get() == CompactPage::Session
                    },
                    move || {
                        let state = back_state.clone();
                        let disabled = state.clone();
                        let layout = back_layout.clone();
                        view().flex_none().pl(px(dimension::TAB_INSET_Y)).child(
                            octarium_ui_component::button::icon_button(
                                octarium_ui_component::button::ButtonTone::Ghost,
                                octarium_ui_component::button::ButtonSize::Default,
                                "chevron-left",
                            )
                            .disabled_style(|s| s.opacity(1.0))
                                .accessibility_label(move || {
                                    Some(
                                        back_copy
                                            .with(|i18n| {
                                                i18n.borrow_mut().tr(
                                                    octarium_i18n::message::MessageId::ShellBack,
                                                    &[],
                                                )
                                            })
                                            .into(),
                                    )
                                })
                                .disabled(move || {
                                    !interactive.get() || disabled.navigation_blocked()
                                })
                                .on_press(move || layout.back(&state)),
                        )
                    },
                ))
                .child(view().flex_1().min_w(px(0.0)).child(super::tabs::tabs(
                    state.clone(),
                    layout.clone(),
                    pane,
                    interactive,
                    copy,
                ))),
        )
        .child(when(
            move || tile.get().is_some(),
            move || {
                use octarium_ui_files::view::git::{
                    Submit,
                    tiled::{TileControls, pane},
                };
                let connection = inspector.connection.clone();
                let submit: Submit = Rc::new(move |intent| {
                    connection
                        .as_ref()
                        .ok_or_else(|| "Git connection unavailable".to_owned())?
                        .git_intent(intent)
                });
                let toggle = inspector.clone();
                let close = inspector.clone();
                let workspace_navigation = inspector.clone();
                let workspace_model = inspector.model;
                pane(
                    inspector.model,
                    tile,
                    submit,
                    inspector.is_active(),
                    inspector.git_maximized,
                    TileControls {
                        open: inspector.git_tile_opener(),
                        worktree_workspace: Rc::new(move |source, path| {
                            workspace_model.with(|model| {
                                let mut rows = model.workspaces.iter().filter(|row| {
                                    row.key.backend == source.backend
                                        && row.project_id.as_path() == path
                                });
                                let row = rows.next()?;
                                (row.key != *source && rows.next().is_none())
                                    .then(|| row.key.clone())
                            })
                        }),
                        open_workspace: Rc::new(move |key| {
                            workspace_navigation.select_workspace(key)
                        }),
                        toggle_maximized: Rc::new(move || {
                            if !toggle.navigation_blocked() {
                                toggle.activate();
                                toggle.git_maximized.update(|value| *value = !*value);
                            }
                        }),
                        close: Rc::new(move || close.close_git_tile(id)),
                    },
                    copy,
                )
            },
        ))
        .child({
            let selected = state.clone();
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(
                    move || {
                        !interactive.get()
                            || tile.get().is_some()
                            || selected.selected_host().is_some()
                    },
                    |s| s.hidden(),
                )
                .child(conversation(
                    state,
                    layout,
                    computed(|| false),
                    None,
                    ui_family,
                    copy,
                ))
        })
}
