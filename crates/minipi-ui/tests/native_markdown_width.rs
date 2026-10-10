//! CoreText containment under the shipped Markdown typography. The private
//! adapter tests separately assert that the production text root inherits it.
//! Native font measurement uses TestWindow; no desktop window is constructed.

fn main() {
    #[cfg(target_os = "macos")]
    native::run();
    #[cfg(not(target_os = "macos"))]
    println!("native_markdown_width: CoreText check applies only to macOS");
}

#[cfg(target_os = "macos")]
mod native {
    use gpui_kit::base::{TextView, TextViewStyle};
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Background, Context, Entity, InteractiveElement as _, IntoElement,
        ParentElement as _, Pixels, Render, Styled as _, TestAppContext, TestDispatcher,
        TestSupportExt as _, VisualTestContext, Window, div, px, rgb, size,
    };
    use minipi_ui::theme::typography;
    use std::{cell::RefCell, rc::Rc};

    const TEXT_MARKER: u32 = 0x20f0b0;
    const CODE_MARKER: u32 = 0xf020b0;
    const ORIGINAL: &str = include_str!("fixtures/stream_original_overflow.md");
    const MINIMAL: &str = "`x` 、mrworker、mrsequential、diskvd、lockd、lockc、pbc、pbd、viewd，以及已经编译出来的 mrcoordinator、mrsequential、mrworker、wc.so";

    struct Fixture {
        source: String,
        width: f32,
        forced_width: Option<f32>,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("native-markdown-fixture")
                .test_support()
                .w(px(self.width))
                .min_w_0()
                .text_bg(rgb(TEXT_MARKER))
                .font_family(typography::MARKDOWN_FONT_FAMILY)
                .text_size(typography::BODY_MEDIUM.size)
                .line_height(typography::BODY_MEDIUM.line_height)
                .child(
                    div().w(px(self.forced_width.unwrap_or(self.width))).child(
                        TextView::markdown("native-document", self.source.clone())
                            .style(
                                TextViewStyle::default()
                                    .with_code_background(rgb(CODE_MARKER).into())
                                    .with_inline_code(gpui_kit::HighlightStyle {
                                        background_color: Some(rgb(CODE_MARKER).into()),
                                        ..Default::default()
                                    }),
                            )
                            .w_full()
                            .min_w_0(),
                    ),
                )
        }
    }

    pub(super) fn run() {
        // MacPlatform requires the process main thread; Rust's ordinary test
        // harness starts test bodies on worker threads.
        let platform = gpui_kit::platform::current_platform(true);
        let mut app = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            Some("native_markdown_width"),
            platform.text_system(),
        );
        app.update(gpui_kit::init);
        let original = ORIGINAL.strip_suffix('\n').expect("fixture final newline");
        assert_eq!(original.len(), 3096);
        assert_eq!(original.chars().count(), 1988);
        assert!(!original.contains('\n'));
        let sources = [
            ("original", original.to_owned()),
            ("minimal", MINIMAL.to_owned()),
            ("plain-control", original.replace('`', "")),
            (
                "mixed-punctuation",
                "中文，abc、def；XYZ。`code` 后续文本：测试（abcd）以及 123。".repeat(12),
            ),
        ];
        for (label, source) in sources {
            let (fixture, cx) = mount(&mut app, source);
            cx.simulate_resize(size(px(2400.), px(2400.)));
            for width in [848., 836., 576., 406., 296., 848.] {
                fixture.update(cx, |fixture, cx| {
                    fixture.width = width;
                    cx.notify();
                });
                draw(cx);
                let (right, bound, text_runs, code_runs) = painted_right(cx);
                assert!(text_runs > 0, "{label}/{width}: no ordinary text runs");
                if label != "plain-control" {
                    assert!(code_runs > 0, "{label}/{width}: no code spans");
                }
                if label == "original" {
                    assert!(
                        code_runs >= 52,
                        "{label}/{width}: missing inline-code spans"
                    );
                }
                assert!(
                    right <= bound + px(1.),
                    "{label}/{width}: runs reach {right:?} past {bound:?}"
                );
                println!(
                    "CoreText {label}/{width}: text={text_runs} code={code_runs}, excess={:?}",
                    right - bound
                );
            }
        }
        // A genuine overwide layout must trip the same paint observation.
        let (fixture, cx) = mount(&mut app, original.to_owned());
        cx.simulate_resize(size(px(2400.), px(2400.)));
        fixture.update(cx, |fixture, cx| {
            fixture.width = 320.;
            fixture.forced_width = Some(704.);
            cx.notify();
        });
        draw(cx);
        let (right, bound, text_runs, code_runs) = painted_right(cx);
        assert!(
            text_runs > 0 && code_runs > 0 && right > bound + px(1.),
            "overwide control must overflow"
        );
        println!(
            "CoreText overwide control detected: excess={:?}",
            right - bound
        );
        app.quit();
    }

    fn mount(
        app: &mut TestAppContext,
        source: String,
    ) -> (Entity<Fixture>, &mut VisualTestContext) {
        let captured = Rc::new(RefCell::new(None));
        let save = captured.clone();
        let (_, cx) = app.add_window_view(move |window, cx| {
            let fixture = cx.new(|_| Fixture {
                source,
                width: 848.,
                forced_width: None,
            });
            *save.borrow_mut() = Some(fixture.clone());
            Root::new(fixture, window, cx)
        });
        let fixture = captured.borrow_mut().take().expect("fixture mounted");
        (fixture, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        for _ in 0..4 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
    }

    fn painted_right(cx: &mut VisualTestContext) -> (Pixels, Pixels, usize, usize) {
        cx.update(|window, _| {
            let region = window.find("native-markdown-fixture").bounds();
            let scale = window.scale_factor();
            let roles = [
                Background::from(rgb(TEXT_MARKER)),
                Background::from(rgb(CODE_MARKER)),
            ];
            let quads: Vec<_> = window
                .painted_quads()
                .into_iter()
                .filter(|quad| {
                    let top = quad.bounds.top().as_f32() / scale;
                    roles.contains(&quad.background)
                        && top >= region.top().as_f32()
                        && top < region.bottom().as_f32()
                })
                .collect();
            let right = quads
                .iter()
                .map(|quad| px(quad.bounds.right().as_f32() / scale))
                .fold(Pixels::ZERO, Pixels::max);
            let text_runs = quads
                .iter()
                .filter(|quad| quad.background == roles[0])
                .count();
            let code_runs = quads
                .iter()
                .filter(|quad| quad.background == roles[1])
                .count();
            (right, region.right(), text_runs, code_runs)
        })
    }
}
