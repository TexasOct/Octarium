//! The inspector region (Modern C09/C10): one auxiliary surface beside the
//! principal destination. Files and Subagents are the primary header choices;
//! Git remains available from the header's options menu. It owns geometry and its leading divider;
//! each segment's body is its feature's pane, and the choice is the layout's presentation
//! state, never a resource owner. Closing is the titlebar toggle.
use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, dimension};

use crate::nsh::{
    ui::shell::{
        layout::{AuxiliaryPage, Layout},
        menu,
    },
    window::ViewState,
};

/// The region and its segmented header. The caller appends the three
/// segment bodies as children; each hides itself unless its segment is shown.
pub(crate) fn inspector(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> View {
    let open = layout.inspector_open();
    let overlay = layout.inspector_overlay;
    let width = layout.inspector_width;
    let handle = layout.drawer_handle(
        crate::nsh::ui::shell::layout::Drawer::Inspector,
        state.clone(),
        copy,
    );
    view()
        .element_ref(&octarium_ui_theme::occlusion::region(move || {
            overlay.get() && open.get()
        }))
        .relative()
        .flex_col()
        .flex_none()
        .w(move || px(width.get()))
        .h(move || {
            if overlay.get() {
                nsh_core::geometry::Length::Auto
            } else {
                relative(1.0).into()
            }
        })
        .min_h(px(0.0))
        .bg(style::color(ColorRole::Pane))
        .border_l(px(dimension::BORDER))
        .border_color(style::color(ColorRole::SoftBorder))
        .overflow_hidden()
        .style_when(
            move || overlay.get(),
            |s| {
                s.absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .right(px(0.0))
                    .z_index(2)
                    .bg(style::color(ColorRole::Inset))
                    .border_color(style::color(ColorRole::InputBorder))
            },
        )
        .style_when(move || !open.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .flex_none()
                .items_center()
                .h(px(dimension::PANE_HEADER))
                .px(px(dimension::INSPECTOR_HEADER_INSET_X))
                .gap(px(dimension::SEGMENTED_GROUP_GAP))
                .child(segment(
                    state.clone(),
                    layout.clone(),
                    AuxiliaryPage::Files,
                    "file-text",
                    MessageId::FilePanelHeading,
                    copy,
                ))
                .child(segment(
                    state.clone(),
                    layout.clone(),
                    AuxiliaryPage::Subagents,
                    "bot",
                    MessageId::SubagentsTitle,
                    copy,
                ))
                .child(view().flex_1().min_w(px(0.0)))
                .child({
                    let blocked = state.composition_blocked();
                    let selected = layout.auxiliary;
                    menu::panel_menu(
                        "ellipsis",
                        move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::WorkspacePanelOptions, &[])
                            })
                        },
                        move || blocked.get(),
                        move || selected.get() == Some(AuxiliaryPage::Git),
                        move || {
                            let opening = layout.clone();
                            let guard = state.clone();
                            let caption = copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::ShellInspectorGit, &[])
                            });
                            vec![
                                menu::choice(
                                    "git-branch",
                                    caption,
                                    selected.get_untracked() == Some(AuxiliaryPage::Git),
                                )
                                .on_select(move || {
                                    opening.show_auxiliary(&guard, AuxiliaryPage::Git);
                                })
                                .into_element(),
                            ]
                        },
                    )
                }),
        )
        .child(handle)
}

/// One segment: icon and localized label, selected while its body shows.
/// Choosing a segment never closes the card; the titlebar toggle does.
fn segment(
    state: ViewState,
    layout: Layout,
    choice: AuxiliaryPage,
    icon: &'static str,
    label: MessageId,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let shown = match choice {
        AuxiliaryPage::Files => layout.files_visible,
        AuxiliaryPage::Subagents => layout.subagents_visible,
        AuxiliaryPage::Git => layout.git_visible,
    };
    let composing = state.composition_blocked();
    let tr = move || copy.with(|i18n| i18n.borrow_mut().tr(label, &[]));
    style::segmented_option(icon)
        .selected(move || shown.get())
        .disabled(move || composing.get())
        .accessibility_label(move || Some(tr().into()))
        .on_press(move || layout.show_auxiliary(&state, choice))
        .child(text(tr))
}

#[cfg(test)]
mod tests;
