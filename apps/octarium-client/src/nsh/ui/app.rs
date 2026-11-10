//! Native root composition. Feature state, navigation, editor and style have
//! distinct owners so existing ui-* renderers can replace these adapters in place.
use nsh_core::prelude::*;
use octarium_domain::settings::fonts::FontTarget;

use super::{
    editor::editor_panel,
    files::panel::files_panel,
    git::git_panel,
    sessions::{conversation::conversation, list::list},
    settings::panel::SettingsPanel,
    shell::{
        layout::Layout,
        material, navigation, style,
        style::{ColorRole, ModernStyled, dimension, space, typography},
    },
    state::{Page, ViewState},
    subagents::panel::subagents_panel,
};

#[component]
pub fn App() -> impl IntoElement {
    // NSH's generated development host mounts the same component without the
    // executable's Root::tokens call. Keep both entry paths on the shared theme.
    nsh_core::element::set_tokens(style::tokens());
    let state = ViewState::new();
    let layout = Layout::new(&state);
    let layout_for_header = layout.clone();
    let layout_for_measure = layout.clone();
    let settings = SettingsPanel::new();
    let settings_open = settings.is_open();
    let ui_family = settings.font_family(FontTarget::Ui);
    let native_ui_family = settings.resolved_ui_font_family();
    let file_family = settings.font_family(FontTarget::File);
    let model = state.model;
    let page = state.page;
    let session_composing = state.composing;
    let file_composing = state.file_composing;
    let auxiliary = layout.auxiliary;
    let auxiliary_for_header = layout.clone();
    let composing = computed(move || session_composing.get() || file_composing.get());
    let workspace = computed(move || {
        model.with(|model| {
            model
                .workspaces
                .iter()
                .find(|row| model.selected.as_ref() == Some(&row.key))
                .cloned()
        })
    });
    let reconnect_unavailable = state.connection.is_none();
    let reconnect = state.clone();
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(nsh_core::element::AdaptiveColor::TRANSPARENT)
        .text_color(style::color(ColorRole::Text))
        .modern_type(typography::UI)
        .font_family(move || ui_family.get())
        .p_safe_area()
        .child(material::mount())
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| layout_for_measure.measured(bounds))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .min_h(px(dimension::WINDOW_HEADER))
                        .px(move || px(layout_for_header.gap.get()))
                        .gap(move || px(layout_for_header.gap.get()))
                        .child(
                            style::action()
                                .style_when(
                                    move || {
                                        settings_open.get()
                                            || layout.desktop.get()
                                            || page.get() == Page::Workspaces
                                    },
                                    |s| s.hidden(),
                                )
                                .disabled(move || composing.get())
                                .on_press(move || {
                                    page.set(match page.get() {
                                        Page::Conversation | Page::Editor => Page::Sessions,
                                        Page::Workspaces | Page::Sessions => Page::Workspaces,
                                    })
                                })
                                .child(text(move || {
                                    if matches!(page.get(), Page::Conversation | Page::Editor) {
                                        "Sessions"
                                    } else {
                                        "Workspaces"
                                    }
                                })),
                        )
                        .child(
                            text("Octarium")
                                .modern_type(typography::HEADING)
                                .flex_none()
                                .w(px(dimension::NAVIGATION))
                                .px(px(space::MD))
                                .style_when(move || !layout.desktop.get(), |s| s.hidden()),
                        )
                        .child(
                            text(move || {
                                if settings_open.get() {
                                    return "Appearance".into();
                                }
                                workspace.get().map_or_else(
                                    || "Workspaces".into(),
                                    |workspace| {
                                        format!("{} / {}", workspace.project, workspace.title)
                                    },
                                )
                            })
                            .modern_type(typography::UI)
                            .flex_1()
                            .min_w(px(0.0))
                            .px(px(space::MD)),
                        )
                        .child(
                            style::action()
                                .label("Show sessions")
                                .style_when(move || settings_open.get(), |style| style.hidden())
                                .disabled(move || composing.get())
                                .on_press(move || {
                                    if !composing.get() {
                                        auxiliary.set(None);
                                        page.set(Page::Sessions);
                                    }
                                })
                                .child(text("Sessions")),
                        )
                        .child(
                            style::action()
                                .label("Show workspace editor")
                                .style_when(move || settings_open.get(), |style| style.hidden())
                                .disabled(move || composing.get())
                                .on_press(move || {
                                    if !composing.get() {
                                        auxiliary.set(None);
                                        page.set(Page::Editor);
                                    }
                                })
                                .child(text("Editor")),
                        )
                        .child(super::shell::layout::auxiliary_controls(
                            state.clone(),
                            auxiliary_for_header,
                            settings_open,
                        ))
                        .child(settings.guarded_trigger(move || composing.get())),
                )
                .child(settings.panel())
                .child(when(
                    move || model.with(|model| model.error.is_some()),
                    move || {
                        text(move || model.with(|model| model.error.clone().unwrap_or_default()))
                            .modern_type(typography::UI)
                            .text_color(style::color(ColorRole::Danger))
                            .px(px(space::MD))
                            .py(px(space::XS))
                    },
                ))
                .child({
                    let nav_layout = layout.clone();
                    let panel_layout = layout.clone();
                    let nav_state = state.clone();
                    let panel_state = state;
                    view()
                        .flex_row()
                        .flex_1()
                        .style_when(move || settings_open.get(), |style| style.hidden())
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .gap(move || px(nav_layout.gap.get()))
                        .p(move || px(nav_layout.gap.get()))
                        .child(navigation::navigation(nav_state, nav_layout.clone()))
                        .child(list(panel_state.clone(), nav_layout))
                        .child(conversation(
                            panel_state.clone(),
                            panel_layout.clone(),
                            native_ui_family,
                        ))
                        .child(
                            editor_panel(panel_state.clone(), panel_layout.clone())
                                .font_family(move || file_family.get()),
                        )
                        .child(files_panel(panel_state.clone(), panel_layout.clone()))
                        .child(git_panel(panel_state.clone(), panel_layout.clone()))
                        .child(subagents_panel(panel_state, panel_layout))
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .min_h(px(dimension::CONTROL))
                        .px(px(space::MD))
                        .py(px(space::XS))
                        .gap(px(space::SM))
                        .child(
                            text(move || model.with(|model| model.status.clone()))
                                .modern_secondary()
                                .flex_1()
                                .min_w(px(0.0)),
                        )
                        .child(
                            style::action()
                                .disabled(move || reconnect_unavailable || composing.get())
                                .on_press(move || reconnect.reconnect())
                                .child(text("Reconnect")),
                        ),
                ),
        )
}
