use crate::controls::copy;
use crate::*;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    dock::{BasePanel, Panel, PanelEvent, PanelState},
};
use gpui_kit::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use minipi_domain::session::subagents::observation::ObservationIdentity;
use minipi_domain::workspace::{AGENT_PANEL_NAME, SUBAGENTS_PANEL_NAME, WorkspacePanelPayload};
use minipi_i18n::message::MessageId;

/// The panes' outer gutter in the preview (`.panes { padding: 8px }`), shared
/// with the Files navigator's card so both dock panels keep one edge.
const CARD_GUTTER: gpui_kit::Pixels = theme::spacing::SM;
/// `.files-heading`'s height: the docked cards share one title row.
const CARD_HEADING_HEIGHT: gpui_kit::Pixels = px(32.);
/// The shared 8 px container radius, matching the host Dock and drawer.
const CARD_RADIUS: gpui_kit::Pixels = theme::shape::APPEARANCE_PANEL;

/// The docked panel's rounded card: an 8 px gutter and radius with one 32 px
/// heading row, matching the host's shared container shape.
fn render_card(
    tokens: theme::MaterialTokens,
    heading: SharedString,
    leading: Option<Div>,
    body: gpui_kit::AnyElement,
) -> Div {
    div()
        .v_flex()
        .size_full()
        .min_h_0()
        .min_w_0()
        .p(CARD_GUTTER)
        .child(
            div()
                .id("subagents-card")
                .test_support()
                .v_flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                // The docked surface paints this same pane fill, so the card and
                // the retained content cannot show a seam behind its clip.
                .bg(tokens.surface)
                .border_1()
                .border_color(tokens.outline_variant)
                .rounded(CARD_RADIUS)
                .child(
                    div()
                        .id("subagents-card-heading")
                        .test_support()
                        .h_flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap(theme::spacing::SM)
                        .px(theme::spacing::SM)
                        .h(CARD_HEADING_HEIGHT)
                        .text_size(theme::typography::LABEL_MEDIUM.size)
                        .text_color(tokens.on_surface)
                        .child(
                            div()
                                .flex_none()
                                .w(px(16.))
                                .text_color(tokens.primary)
                                .child(Icon::new(IconName::Bot).size(px(14.))),
                        )
                        .child(
                            div()
                                .id("subagents-card-title")
                                .test_support()
                                .min_w_0()
                                .truncate()
                                .aria_label(heading.clone())
                                .child(heading),
                        ),
                )
                .children(leading.map(|leading| leading.flex_shrink_0()))
                .child(div().flex_1().min_h_0().min_w_0().child(body)),
        )
}

pub struct SubagentDockPanel {
    id: SessionId,
    surface: Entity<SubagentsSurface>,
    owner: BrowserActions,
    browser: Option<Entity<SubagentsBrowser>>,
    agent: Option<(ObservationIdentity, String)>,
}
impl SubagentDockPanel {
    pub(crate) fn host_payload(&self, cx: &App) -> Result<WorkspacePanelPayload, String> {
        let surface = self.surface.read(cx);
        if surface.host_session_id() != &self.id
            || surface.host_agent_identity() != self.agent.as_ref().map(|(identity, _)| identity)
        {
            return Err("Subagents panel does not match its retained surface".into());
        }
        Ok(self.agent.as_ref().map_or_else(
            || WorkspacePanelPayload::Subagents(self.id.clone()),
            |(identity, _)| WorkspacePanelPayload::Agent {
                session_id: self.id.clone(),
                identity: identity.clone(),
            },
        ))
    }
    pub fn agent_label(&self) -> Option<&str> {
        self.agent.as_ref().map(|(_, label)| label.as_str())
    }
    pub fn set_agent_label(&mut self, label: String, cx: &mut Context<Self>) {
        if let Some((_, current)) = &mut self.agent
            && *current != label
        {
            *current = label;
            cx.notify();
        }
    }
    pub fn new(
        id: SessionId,
        surface: Entity<SubagentsSurface>,
        owner: BrowserActions,
        browser: Option<Entity<SubagentsBrowser>>,
        agent: Option<(ObservationIdentity, String)>,
    ) -> Self {
        Self {
            id,
            surface,
            owner,
            browser,
            agent,
        }
    }
}
impl EventEmitter<PanelEvent> for SubagentDockPanel {}
impl Focusable for SubagentDockPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.surface.read(cx).focus_handle(cx)
    }
}
impl BasePanel for SubagentDockPanel {
    fn panel_name(&self) -> &'static str {
        if self.agent.is_some() {
            AGENT_PANEL_NAME
        } else {
            SUBAGENTS_PANEL_NAME
        }
    }
    fn set_active(&mut self, active: bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.agent.is_some() {
            self.surface
                .update(cx, |surface, cx| surface.set_agent_active(active, cx));
        }
    }
    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.agent.is_some() {
            self.surface
                .update(cx, |surface, cx| surface.set_agent_active(false, cx));
        }
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn dump(&self, _: &App) -> PanelState {
        minipi_ui::panel::encode_panel_state(&self.agent.as_ref().map_or_else(
            || WorkspacePanelPayload::Subagents(self.id.clone()),
            |(identity, _)| WorkspacePanelPayload::Agent {
                session_id: self.id.clone(),
                identity: identity.clone(),
            },
        ))
    }
}
impl Panel for SubagentDockPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .child(Icon::new(IconName::Bot).size(px(14.)))
            .child(self.heading())
    }
}
impl SubagentDockPanel {
    fn heading(&self) -> String {
        self.agent.as_ref().map_or_else(
            || copy(MessageId::SubagentsTitle),
            |(_, label)| label.clone(),
        )
    }
}
impl Render for SubagentDockPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::MaterialTokens::current(cx);
        let leading = (self.agent.is_none() && self.browser.is_none()).then(|| {
            div().p(theme::spacing::SM).child(placement_controls(
                &self.id,
                SubagentPlacement::Dock,
                self.owner.clone(),
                cx,
            ))
        });
        let body = self.browser.clone().map_or_else(
            || self.surface.clone().into_any_element(),
            IntoElement::into_any_element,
        );
        render_card(tokens, self.heading().into(), leading, body)
    }
}

/// The browser's Dock shell has no owning session or observation resource.
pub struct WorkspaceBrowserPanel {
    browser: Entity<SubagentsBrowser>,
    focus: FocusHandle,
}
impl WorkspaceBrowserPanel {
    pub fn new(browser: Entity<SubagentsBrowser>, cx: &mut Context<Self>) -> Self {
        Self {
            browser,
            focus: cx.focus_handle(),
        }
    }
}
impl EventEmitter<PanelEvent> for WorkspaceBrowserPanel {}
impl Focusable for WorkspaceBrowserPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for WorkspaceBrowserPanel {
    fn panel_name(&self) -> &'static str {
        minipi_domain::workspace::SUBAGENTS_BROWSER_PANEL_NAME
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn dump(&self, _: &App) -> PanelState {
        minipi_ui::panel::encode_panel_state(&WorkspacePanelPayload::SubagentsBrowser)
    }
}
impl Panel for WorkspaceBrowserPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        copy(MessageId::SubagentsTitle)
    }
}
impl Render for WorkspaceBrowserPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_card(
            theme::MaterialTokens::current(cx),
            copy(MessageId::SubagentsTitle).into(),
            None,
            self.browser.clone().into_any_element(),
        )
        .track_focus(&self.focus)
    }
}

#[cfg(test)]
mod tests {
    use super::{CARD_GUTTER, CARD_HEADING_HEIGHT, render_card};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, Window, div, px,
    };
    use minipi_ui::theme::MaterialTokens;

    struct Fixture;

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(render_card(
                MaterialTokens::current(cx),
                "Subagents".into(),
                Some(div().p(px(8.)).child("controls")),
                div().into_any_element(),
            ))
        }
    }

    #[gpui_kit::test]
    fn docked_panel_body_sits_in_the_shared_card_chrome(cx: &mut TestAppContext) {
        crate::test_support::app::init_themed_app(cx);
        let (_, cx) = cx.add_window_view(|window, cx| {
            gpui_kit::component::Root::new(cx.new(|_| Fixture), window, cx)
        });
        for _ in 0..3 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
        cx.update(|window, _| {
            let card = window.find("subagents-card").bounds();
            let heading = window.find("subagents-card-heading").bounds();
            let title = window.find("subagents-card-title");
            assert_eq!(title.label(), Some("Subagents"));
            assert_eq!(card.left(), CARD_GUTTER);
            assert_eq!(heading.left(), card.left() + px(1.));
            assert_eq!(heading.size.height, CARD_HEADING_HEIGHT);
            assert_eq!(heading.size.width, card.size.width - px(2.));
        });
    }
}
