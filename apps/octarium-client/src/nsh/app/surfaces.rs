use nsh_core::prelude::*;
use octarium_domain::settings::fonts::FontTarget;
use octarium_ui_settings::view::{SettingsPage, panel::SettingsPanel};
use octarium_ui_syntax::service::SyntaxService;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

use super::Locale;
use crate::nsh::{
    ui::{
        pages::workspace::{
            workspace_area, workspace_inspector_for_handoff, workspace_landing, workspace_tiles,
            workspace_visible,
        },
        shell::{layout::Layout, sidebar, titlebar},
    },
    window::ViewState,
};

#[cfg(feature = "gpui")]
use crate::nsh::ui::shell::material;

pub(super) fn style_workspace_frame(frame: View, compact: Memo<bool>) -> View {
    let vibrancy = style::vibrancy_active();
    frame
        .bg(style::surface_fill(style::SurfaceRole::Canvas))
        .border_color(style::surface_edge(style::SurfaceRole::Canvas))
        .style_when(move || !compact.get(), |s| s.shadow_xs())
        .style_when(
            move || !compact.get() && vibrancy(),
            |s| s.shadow(style::canvas_shadows()),
        )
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
    let first_send_navigation = state.clone();
    effect(move || {
        if settings_open.get() {
            first_send_navigation.abandon_first_send();
        }
    });
    let archive_open = signal(false);
    provide_context(sidebar::archive::ArchiveModal(archive_open));
    let host_manager = sidebar::hosts::HostManager::new();
    if state.connection.is_some() {
        provide_context(host_manager);
    }
    let image_overlay = octarium_ui_text::image::ImageOverlayHost::install();
    // Window material is a GPUI-host effect: the AppKit host draws the shell solid.
    #[cfg(feature = "gpui")]
    let surface_mode = material::mount(settings.material_preferences());
    #[cfg(not(feature = "gpui"))]
    let surface_mode = computed(|| style::SurfaceMode::Solid);
    let preferences = settings.material_preferences();
    style::install_surface_mode(surface_mode, computed(move || preferences.get().intensity));
    let shell_background = view()
        .absolute()
        .inset_0()
        .bg(style::surface_fill(style::SurfaceRole::Shell));
    let dark = settings.is_dark();
    let workspace_opacity = computed(move || style::canvas_opacity(surface_mode.get(), dark.get()));
    provide_context(octarium_ui_terminal::view::TerminalBackgroundOpacity(
        workspace_opacity,
    ));
    let ui_family = settings.font_family(FontTarget::Ui);
    let native_ui_family = settings.resolved_ui_font_family();
    use octarium_i18n::message::MessageId;
    use octarium_ui_surface::{Page, PageDescriptor, PageId, Registry, Surface};
    const WORKSPACE: PageId = PageId("octarium.workspace/main");
    let mut pages = Registry::default();
    let settings_page = settings.clone();
    pages
        .register_window(move || SettingsPage(settings_page.clone()))
        .expect("unique settings page");
    let file_family = settings.font_family(FontTarget::File);
    let terminal_family = settings.font_family(FontTarget::Terminal);
    let compact = layout.compact;
    let workspace_visible = workspace_visible(&state, settings_open);
    let draft_visible =
        crate::nsh::ui::pages::workspace_draft::draft_visible(&state, settings_open);
    let area_visible = computed(move || workspace_visible.get() || draft_visible.get());
    let handoff = state.clone();
    let early_header = computed(move || {
        draft_visible
            .get()
            .then(|| handoff.first_send_header_leaf())
            .flatten()
    });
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
                        .style_when(
                            move || selected.get() || !workspace_visible.get(),
                            |s| s.hidden(),
                        );
                let frame = octarium_ui_surface::dock::frame_scoped(compact, move || {
                    let dock_visible = computed(move || workspace_visible.get() && selected.get());
                    // One clip, one center lane, one Inspector. Neither editor is
                    // reparented when the draft hands off to the session.
                    view()
                        .flex_row()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .style_when(
                            move || !selected.get() && !draft_visible.get(),
                            |s| s.hidden(),
                        )
                        .child(
                            view()
                                .test_id("workspace-center-lane")
                                .relative()
                                .flex_1()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .child(view().absolute().inset_0().child(workspace_tiles(
                                    workspace_state.clone(),
                                    workspace_layout.clone(),
                                    native_ui_family,
                                    (dock_visible, Some(early_header)),
                                    (file_family, terminal_family),
                                    copy,
                                    syntax.clone(),
                                )))
                                .child(
                                    octarium_ui_surface::window::retained_page(move || {
                                        !draft_visible.get()
                                    })
                                    .pt(move || {
                                        px(if early_header.get().is_some() {
                                            dimension::PANE_HEADER + dimension::BORDER
                                        } else {
                                            0.0
                                        })
                                    })
                                    .child(
                                        crate::nsh::ui::pages::workspace_draft::page(
                                            workspace_state.clone(),
                                            copy,
                                            native_ui_family,
                                            workspace_layout.inset,
                                        ),
                                    ),
                                ),
                        )
                        .child(workspace_inspector_for_handoff(
                            workspace_state.clone(),
                            workspace_layout.clone(),
                            dock_visible,
                            copy,
                        ))
                        .into_element()
                });
                style_workspace_frame(frame, compact)
                    .child(landing)
                    .into_element()
            },
        )
        .expect("unique workspace page");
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
                .style_when(
                    move || compact.get(),
                    |s| {
                        // The outer shell already reserves the bottom safe area.
                        s.pb(|| {
                            (nsh_core::element::keyboard_height() - safe_area().bottom)
                                .max(Points::ZERO)
                        })
                    },
                )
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
                    let navigation_overlay = panel_layout.navigation_overlay_open;
                    let scrim_layout = panel_layout.clone();
                    let scrim_state = panel_state.clone();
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
                                            .bg(style::surface_fill(style::SurfaceRole::Popover))
                                            .border_r(px(dimension::BORDER))
                                            .border_color(style::surface_edge(
                                                style::SurfaceRole::Popover,
                                            ))
                                            .rounded_r(px(style::shape::PANE))
                                            .shadow(style::popover_shadows())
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
                            .pl(move || {
                                px(if navigation_visible.get() {
                                    0.0
                                } else {
                                    gap.get()
                                })
                            })
                            .child(
                                style_workspace_frame(
                                    octarium_ui_surface::dock::frame(compact),
                                    compact,
                                )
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
                        .child(workspace_area(&panel_layout, area_visible).child({
                            pages
                                .mount(Surface::Window, WORKSPACE)
                                .expect("registered workspace page")
                        }))
                        .child(when(
                            move || {
                                compact.get() && navigation_overlay.get() && !settings_open.get()
                            },
                            move || {
                                let layout = scrim_layout.clone();
                                let state = scrim_state.clone();
                                let blocked = state.clone();
                                octarium_ui_surface::window::overlay_scrim(
                                    move || {
                                        copy.with(|i18n| {
                                            i18n.borrow_mut().tr(
                                                octarium_i18n::message::MessageId::ShellHideSidebar,
                                                &[],
                                            )
                                        })
                                    },
                                    move || layout.dismiss_navigation(&state),
                                )
                                .element_ref(&octarium_ui_theme::occlusion::region(|| true))
                                .test_id("compact-navigation-scrim")
                                .disabled(move || blocked.navigation_blocked())
                                .z_index(2)
                            },
                        ))
                }),
        )
        .child(sidebar::archive::modal(
            modal_state.clone(),
            archive_open,
            copy,
        ))
        .child(sidebar::hosts::modal(modal_state, host_manager, copy))
        .child(image_overlay.view())
}
