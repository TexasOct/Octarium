use super::{CARD_GUTTER, CARD_HEADING_HEIGHT, render_card};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window, div, px,
};
use minipi_ui_theme::MaterialTokens;

struct Fixture;

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(render_card(
            MaterialTokens::current(cx),
            "Subagents".into(),
            Some(div().p(px(8.)).child("controls")),
            None,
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
