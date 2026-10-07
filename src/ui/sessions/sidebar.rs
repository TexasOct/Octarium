use crate::ui::app::AppView;
use crate::ui::shell::chrome::{
    ChromeHeader, ChromePlacement, MACOS_TRAFFIC_LIGHT_INSET, render_windows_controls,
};
use gpui_kit::prelude::FluentBuilder as _;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, Selectable as _, StyledExt as _, TITLE_BAR_HEIGHT};
use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _,
    Window, div,
};

use crate::i18n::message::MessageId;
use crate::theme::{self, MaterialTokens};

impl AppView {
    pub(in crate::ui) fn render_left_navigator(
        &mut self,
        window: &mut Window,
        placement: ChromePlacement,
        workspace_navigator: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let tokens = MaterialTokens::current(cx);
        let appearance_panel = self
            .appearance
            .appearance_panel_open
            .then(|| self.render_appearance_panel(cx));
        let navigation_header = div()
            .h_flex()
            .min_h(TITLE_BAR_HEIGHT)
            .gap(theme::spacing::SM)
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .when(
                cfg!(target_os = "windows")
                    && placement.owns_windows_controls(ChromeHeader::Sessions),
                |header| header.py_0(),
            )
            .bg(tokens.outer_canvas)
            .when(
                placement.reserves_macos_inset(ChromeHeader::Sessions),
                |header| header.pl(MACOS_TRAFFIC_LIGHT_INSET).pr_0(),
            )
            .child(self.render_window_drag_region(ChromeHeader::Sessions, cx))
            .child(
                Button::new("appearance")
                    .ghost()
                    .compact()
                    .icon(IconName::Palette)
                    .accessibility_label(self.locale.i18n.tr(MessageId::SessionAppearance, &[]))
                    .tooltip(self.locale.i18n.tr(MessageId::SessionAppearance, &[]))
                    .selected(self.appearance.appearance_panel_open)
                    .toggled(self.appearance.appearance_panel_open)
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.appearance.appearance_panel_open =
                            !view.appearance.appearance_panel_open;
                        cx.notify();
                    })),
            )
            .when_some(
                render_windows_controls(
                    window,
                    tokens,
                    placement.owns_windows_controls(ChromeHeader::Sessions),
                ),
                |header, controls| header.pr_0().child(controls),
            );

        div()
            .size_full()
            .v_flex()
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .border_r_1()
            .border_color(tokens.outline_variant)
            .child(navigation_header)
            .when_some(appearance_panel, |sidebar, panel| {
                sidebar.child(
                    div()
                        .px(theme::spacing::MD)
                        .pt(theme::spacing::SM)
                        .child(panel),
                )
            })
            .child(
                div()
                    .id("workspace-project-list")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().child(workspace_navigator)),
            )
    }
}

pub(in crate::ui) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}
