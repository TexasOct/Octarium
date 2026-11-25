use nsh_core::prelude::*;
use octarium_domain::settings::fonts::FontTarget;
use octarium_ui_settings::view::{SettingsPage, panel::SettingsPanel};
use octarium_ui_syntax::service::SyntaxService;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

use super::Locale;
use crate::nsh::{
    ui::{
        pages::{
            workspace::{
                opening_inspector_space, workspace_area, workspace_inspector, workspace_landing,
                workspace_tiles, workspace_visible,
            },
            workspace_draft::draft_area,
        },
        shell::{layout::Layout, material, sidebar, titlebar},
    },
    window::ViewState,
};

pub(super) fn style_workspace_frame(frame: View, compact: Memo<bool>) -> View {
    frame
        .border(px(0.0))
        .style_when(move || !compact.get(), |s| s.shadow_xs())
}

pub(super) fn mount(
    state: ViewState,
    layout: Layout,
    settings: SettingsPanel,
    copy: Locale,
    syntax: Option<SyntaxService>,
) -> View {
    let layout_for_measure = layout.clone();
    let settings_open = settings.is_open();
    let archive_open = signal(false);
    provide_context(sidebar::archive::ArchiveModal(archive_open));
    let image_overlay = octarium_ui_text::image::ImageOverlayHost::install();
    let (shell_background, workspace_opacity) =
        material::mount(settings.material_preferences(), settings.is_dark());
    let workspace_fill = move || style::tint(ColorRole::Pane, workspace_opacity.get());
    let ui_family = settings.font_family(FontTarget::Ui);
    let native_ui_family = settings.resolved_ui_font_family();
    use octarium_i18n::message::MessageId;
    use octarium_ui_surface::{Page, PageDescriptor, PageId, Registry, Surface};
    const DRAFT: PageId = PageId("octarium.workspace/draft");
    const WORKSPACE: PageId = PageId("octarium.workspace/main");
    let mut pages = Registry::default();
    let draft_state = state.clone();
    pages
        .register_factory(
            Surface::Window,
            PageDescriptor {
                id: DRAFT,
                title: MessageId::WorkspaceDraftTitle,
                icon: "plus",
            },
            move || {
                crate::nsh::ui::pages::workspace_draft::page(
                    draft_state.clone(),
                    copy,
                    native_ui_family,
                )
                .into_element()
            },
        )
        .expect("unique draft page");
    let settings_page = settings.clone();
    pages
        .register_window(move || SettingsPage(settings_page.clone()))
        .expect("unique settings page");
    let file_family = settings.font_family(FontTarget::File);
    let terminal_family = settings.font_family(FontTarget::Terminal);
    let compact = layout.compact;
    let workspace_visible = workspace_visible(&state, settings_open);
    let workspace_state = state.clone();
    let workspace_layout = layout.clone();
    pages
        .register_factory(
            Surface::Window,
            PageDescriptor {
                id: WORKSPACE,
                title: MessageId::ShellSelectWorkspace,
                icon: "folder",
            },
            move || {
                let syntax = syntax.clone();
                let workspace_state = workspace_state.clone();
                let workspace_layout = workspace_layout.clone();
                let model = workspace_state.model;
                let selected = computed(move || model.with(|m| m.selected.is_some()));
                let landing =
                    workspace_landing(workspace_state.clone(), workspace_layout.clone(), copy)
                        .style_when(move || selected.get(), |s| s.hidden());
                let frame = octarium_ui_surface::dock::frame_scoped(compact, move || {
                    // Construct the retained hosts while the frame's native clip is in scope.
                    octarium_ui_surface::window::retained_page(move || !selected.get())
                        .flex_row()
                        .child(workspace_tiles(
                            workspace_state.clone(),
                            workspace_layout.clone(),
                            native_ui_family,
                            workspace_visible,
                            (file_family, terminal_family),
                            copy,
                            syntax.clone(),
                        ))
                        .child(workspace_inspector(
                            workspace_state.clone(),
                            workspace_layout.clone(),
                            copy,
                        ))
                        .child(opening_inspector_space(&workspace_state, &workspace_layout))
                        .into_element()
                });
                style_workspace_frame(frame, compact)
                    .bg(workspace_fill)
                    .child(landing)
                    .into_element()
            },
        )
        .expect("unique workspace page");
    let draft_page = pages
        .mount(Surface::Window, DRAFT)
        .expect("registered draft page");
    let gap = layout.gap;
    let modal_state = state.clone();
    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(nsh_core::element::AdaptiveColor::TRANSPARENT)
        .text_color(style::color(ColorRole::Text))
        .modern_type(typography::UI)
        .font_family(move || ui_family.get())
        .p_safe_area()
        .child(shell_background)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| layout_for_measure.measured(bounds))
                .child(titlebar::titlebar(
                    state.clone(),
                    layout.clone(),
                    settings.clone(),
                    copy,
                ))
                .child({
                    let panel_layout = layout.clone();
                    let panel_state = state;
                    let compact = panel_layout.compact;
                    let navigation_visible = panel_layout.navigation_visible;
                    let navigation_width = panel_layout.navigation_width;
                    // Sidebar and WorkspaceArea are siblings. WorkspaceArea owns
                    // the shared workspace frame; overlays restyle the same nodes.
                    view()
                        .relative()
                        .flex_row()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(
                            view()
                                .relative()
                                .flex_col()
                                .flex_none()
                                .w(move || px(navigation_width.get()))
                                .h_full()
                                .min_h(px(0.0))
                                .style_when(
                                    move || compact.get(),
                                    |s| {
                                        s.absolute()
                                            .top(px(0.0))
                                            .bottom(px(0.0))
                                            .left(px(0.0))
                                            .z_index(3)
                                            .bg(style::color(ColorRole::Inset))
                                            .border_r(px(dimension::BORDER))
                                            .border_color(style::color(ColorRole::InputBorder))
                                            .rounded_r(px(style::shape::PANE))
                                            .shadow_md()
                                    },
                                )
                                .style_when(
                                    move || !settings_open.get() || !navigation_visible.get(),
                                    |s| s.hidden(),
                                )
                                .child(settings.sidebar())
                                .child(panel_layout.drawer_handle(
                                    octarium_ui_surface::drawer::resize::DrawerSide::Left,
                                    panel_state.clone(),
                                    copy,
                                )),
                        )
                        .child(
                            octarium_ui_surface::window::retained_page(move || {
                                !settings_open.get()
                            })
                            .pt(move || px(gap.get()))
                            .pb(move || px(gap.get()))
                            .pr(move || px(gap.get()))
                            .pl(move || px(if navigation_visible.get() { 0.0 } else { gap.get() }))
                            .child(
                                octarium_ui_surface::dock::frame(compact)
                                    .bg(workspace_fill)
                                    .child(
                                        pages
                                            .mount(Surface::Window, SettingsPage::DESCRIPTOR.id)
                                            .expect("registered settings page"),
                                    ),
                            ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .flex_none()
                                .h_full()
                                .style_when(move || settings_open.get(), |s| s.hidden())
                                .child(sidebar::navigation(
                                    panel_state.clone(),
                                    layout.clone(),
                                    settings_open,
                                    copy,
                                )),
                        )
                        // Sessions list intentionally unmounted: no column or
                        // list-data projection is part of the message window.
                        .child(
                            draft_area(&panel_state, settings_open)
                                .pt(move || px(gap.get()))
                                .pb(move || px(gap.get()))
                                .pr(move || px(gap.get()))
                                .pl(move || px(if navigation_visible.get() { 0.0 } else { gap.get() }))
                                .child(
                                    octarium_ui_surface::dock::frame(compact)
                                        .bg(workspace_fill)
                                        .child(draft_page),
                                ),
                        )
                        .child(
                            workspace_area(&panel_state, &panel_layout, settings_open).child({
                                pages
                                    .mount(Surface::Window, WORKSPACE)
                                    .expect("registered workspace page")
                            }),
                        )
                }),
        )
        .child(sidebar::archive::modal(modal_state, archive_open, copy))
        .child(image_overlay.view())
}
