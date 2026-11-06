use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, IntoElement, Render, TestAppContext, Window, component::Root, px,
    test::TestWindowExt as _,
};

use super::*;

struct QuestionSizing {
    width: Pixels,
}

impl Render for QuestionSizing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        div().v_flex().w(self.width).bg(tokens.surface).children(
            [("oversized", px(2000.)), ("short", px(24.))].map(|(id, width)| {
                div().h_flex().w_full().min_w_0().justify_end().child(
                    question_surface(
                        div()
                            .v_flex()
                            .min_w_0()
                            .child(div().w(width).max_w_full().min_w_0().h_4()),
                        false,
                        Some(self.width),
                        &tokens,
                    )
                    .id(id)
                    .test_support(),
                )
            }),
        )
    }
}

/// This probes the production sizing recipe with a deterministic intrinsic
/// child. Rich Markdown is separately tested for hugging, wrapping, source
/// preservation and containment: a max-width does not require prose to fill it.
#[gpui_kit::test]
fn quiet_question_recipe_applies_both_width_tiers_without_stretching_short_content(
    cx: &mut TestAppContext,
) {
    octarium_test_support::app::init_sessions_app(cx);
    let retained = Rc::new(RefCell::new(None));
    let capture = retained.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| QuestionSizing { width: px(728.) });
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = retained.borrow_mut().take().unwrap();
    cx.simulate_resize(gpui_kit::size(px(1000.), px(600.)));
    for appearance in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx)
        });
        for (width, ratio) in [
            (728., 0.74),
            (639., 0.78),
            (641., 0.74),
            (296., 0.78),
            (728., 0.74),
        ] {
            view.update(cx, |view, cx| {
                view.width = px(width);
                cx.notify();
            });
            for _ in 0..3 {
                cx.update(|window, cx| window.render_frame(cx));
                cx.run_until_parked();
            }
            cx.update(|window, cx| {
                let long = window.find("oversized").bounds();
                let short = window.find("short").bounds();
                let tokens = MaterialTokens::current(cx);
                let scale = window.scale_factor();
                let quads = window.painted_quads();
                for card in [long, short] {
                    assert!(
                        quads.iter().any(|quad| {
                            quad.background.as_solid().is_some_and(|color| {
                                color == tokens.question_surface && color.a == 1.
                            }) && (quad.bounds.origin.x.as_f32() / scale - card.left().as_f32())
                                .abs()
                                <= 1.
                                && (quad.bounds.origin.y.as_f32() / scale - card.top().as_f32())
                                    .abs()
                                    <= 1.
                                && (quad.bounds.size.width.as_f32() / scale
                                    - card.size.width.as_f32())
                                .abs()
                                    <= 1.
                                && (quad.bounds.size.height.as_f32() / scale
                                    - card.size.height.as_f32())
                                .abs()
                                    <= 1.
                        }),
                        "short and long user cards must paint the dedicated contrast surface"
                    );
                }
                assert!(
                    (long.size.width - px(width * ratio)).abs() <= px(1.),
                    "{appearance:?}/{width}: {:?} must reach the independent {ratio} cap",
                    long.size.width,
                );
                assert_eq!(long.right(), px(width));
                assert_eq!(short.right(), px(width));
                assert!(short.size.width < px(width * 0.5));
            });
        }
    }
}
