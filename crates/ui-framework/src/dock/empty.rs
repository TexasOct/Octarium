//! Empty centers keep creation with the same retained action owners as tabs.
use super::*;
use gpui_kit::InteractiveElement as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestSupportExt as _, div, px,
};
use minipi_ui_theme::{self as theme, MaterialTokens};

pub fn center_placeholder_card(
    title: impl Into<gpui_kit::SharedString>,
    content: impl IntoElement,
    cx: &App,
) -> gpui_kit::Div {
    let tokens = MaterialTokens::current(cx);
    div().size_full().p(theme::spacing::SM).child(
        div()
            .id("workspace-empty-state")
            .test_support()
            .size_full()
            .rounded(theme::shape::PANEL)
            .bg(tokens.surface)
            .flex()
            .items_center()
            .justify_center()
            .p(theme::spacing::SM)
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .max_w(px(360.))
                    .min_w_0()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .mb(theme::spacing::SM)
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .text_color(tokens.on_surface_variant)
                            .child(title.into()),
                    )
                    .child(content),
            ),
    )
}

pub(super) struct DockSurface {
    area: Entity<DockArea>,
    actions: DockActions,
    _subscription: gpui_kit::Subscription,
}
impl DockSurface {
    pub(super) fn new(
        area: Entity<DockArea>,
        actions: DockActions,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&area, |_, _, cx| cx.notify());
        Self {
            area,
            actions,
            _subscription: subscription,
        }
    }
}
impl Render for DockSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let area = self.area.read(cx);
        let center_only = [
            DockPlacement::Left,
            DockPlacement::Right,
            DockPlacement::Bottom,
        ]
        .into_iter()
        .all(|placement| area.is_empty(placement, cx));
        let target = (center_only && area.is_empty(DockPlacement::Center, cx))
            .then(|| {
                super::skin::center_tabs_node(area).or_else(|| {
                    area.layout(DockPlacement::Center)
                        .map(|tree| tree.root().id())
                })
            })
            .flatten();
        div()
            .size_full()
            .relative()
            .child(self.area.clone())
            .when_some(target, |view, target| {
                view.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(self.actions.render_empty(target, cx)),
                )
            })
    }
}
