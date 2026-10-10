use crate::ui::app::AppView;
use crate::ui::shell::chrome::{
    ChromeHeader, ChromePlacement, MACOS_TRAFFIC_LIGHT_INSET, render_windows_controls,
};
use gpui_kit::prelude::FluentBuilder as _;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::theme::{self, MaterialTokens};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::TITLE_BAR_HEIGHT;
use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _,
    Window, div,
};

impl AppView {
    pub(in crate::ui) fn render_left_navigator(
        &mut self,
        window: &mut Window,
        placement: ChromePlacement,
        workspace_navigator: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let tokens = MaterialTokens::current(cx);
        let navigation_header = div()
            .h_flex()
            .min_h(TITLE_BAR_HEIGHT)
            .gap(theme::spacing::SM)
            .px(theme::spacing::SM)
            // Top-only inset: the list below carries the matching gap so the
            // controls sit equally far from the window edge and from the list.
            .pt(theme::spacing::SM)
            .bg(tokens.outer_canvas)
            .when(
                placement.reserves_macos_inset(ChromeHeader::Sessions),
                |header| header.pl(MACOS_TRAFFIC_LIGHT_INSET).pr_0(),
            )
            .child(self.render_window_drag_region(ChromeHeader::Sessions, cx))
            .child(self.render_rail_controls(cx))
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
            // The rail insets its header and list by `spacing::SM`; rows add
            // their own `spacing::XS` margin, so row cards sit `spacing::MD`
            // from the window edge, matching the workspace prototype.
            .px(theme::spacing::SM)
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(navigation_header)
            .child(
                div()
                    .id("workspace-project-list")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .pt(theme::spacing::SM)
                    .child(div().size_full().child(workspace_navigator)),
            )
    }

    /// Appearance and language controls. They live in the left rail, and move to
    /// the conversation header while that rail is collapsed.
    pub(in crate::ui) fn render_rail_controls(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::SM)
            .child(self.render_appearance_control(cx))
            .child(self.render_locale_selector(cx))
    }
}

pub(in crate::ui) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}
