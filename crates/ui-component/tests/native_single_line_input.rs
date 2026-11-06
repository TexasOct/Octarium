//! Real CoreText glyph coverage against the single-line editor's clip rectangle.
//! TestWindow geometry + native alpha rasters; not a desktop screenshot/IME test.
fn main() {
    #[cfg(target_os = "macos")]
    native::run();
}

#[cfg(target_os = "macos")]
mod native {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, PlatformTextSystem,
        Render, RenderGlyphParams, Styled as _, TestAppContext, TestDispatcher, TextRun, Window,
        component::{
            ActiveTheme as _, Root, Sizable as _, Size, StyledExt as _, Theme,
            input::{Input, InputState},
        },
        div, font, point, px, size,
        test::TestWindowExt as _,
    };
    use octarium_component::input::input;
    use octarium_ui_theme::{
        AppearancePreference, ThemePreset, apply_theme,
        fonts::{self, FontPreferences},
    };

    const SOURCE: &str = "统一日志库设计 Ag 中文";

    struct Fixture {
        state: Entity<InputState>,
        size: Size,
        legacy: bool,
        embedded: bool,
    }

    impl Fixture {
        fn field(&self) -> Input {
            let field = if self.legacy {
                Input::new(&self.state)
            } else {
                input(&self.state)
            };
            field
                .id("name")
                .with_size(self.size)
                .appearance(!self.embedded)
                .border_1()
                .w_full()
        }
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().v_flex().w_96().p_4().child(self.field())
        }
    }

    // Measure nonzero alpha rows from the actual shaped fallback fonts, rather
    // than using font-wide metrics or pretending range_to_bounds is ink bounds.
    fn ink_y(
        window: &Window,
        cx: &gpui_kit::App,
        platform: &dyn PlatformTextSystem,
        line_top: f32,
        line_height: f32,
        text_size: f32,
        scale: f32,
    ) -> (f32, f32) {
        let shaped = window.text_system().shape_line(
            SOURCE.into(),
            px(text_size),
            &[TextRun {
                len: SOURCE.len(),
                font: font(cx.theme().font_family.clone()),
                ..Default::default()
            }],
            None,
        );
        let baseline = line_top
            + (line_height - f32::from(shaped.ascent) - f32::from(shaped.descent)) / 2.
            + f32::from(shaped.ascent);
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                assert!(!glyph.is_emoji);
                let params = RenderGlyphParams {
                    font_id: run.font_id,
                    glyph_id: glyph.id,
                    font_size: px(text_size),
                    subpixel_variant: point(0, 0),
                    scale_factor: scale,
                    is_emoji: false,
                    subpixel_rendering: false,
                    dilation: 0,
                };
                let bounds = platform.glyph_raster_bounds(&params).unwrap();
                let (size, alpha) = platform.rasterize_glyph(&params, bounds).unwrap();
                let width = size.width.0 as usize;
                assert_eq!(alpha.len(), width * size.height.0 as usize);
                let origin = ((baseline + f32::from(glyph.position.y)) * scale).floor();
                for (row, pixels) in alpha.chunks(width.max(1)).enumerate() {
                    if pixels.iter().any(|alpha| *alpha != 0) {
                        let y = (origin + bounds.origin.y.0 as f32 + row as f32) / scale;
                        top = top.min(y);
                        bottom = bottom.max(y + 1. / scale);
                    }
                }
            }
        }
        assert!(
            top.is_finite() && bottom > top,
            "must observe real glyph ink"
        );
        (top, bottom)
    }

    pub fn run() {
        let platform = gpui_kit::platform::current_platform(true);
        let text_system = platform.text_system();
        let mut app = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            Some("native_single_line_input"),
            text_system.clone(),
        );
        app.update(|cx| {
            gpui_kit::init(cx);
            octarium_ui_theme::register_themes(cx);
        });
        let slot = Rc::new(RefCell::new(None));
        let (_, cx) = app.add_window_view(|window, cx| {
            let state = cx.new(|cx| InputState::new(window, cx).default_value(SOURCE));
            let fixture = cx.new(|_| Fixture {
                state,
                size: Size::Medium,
                legacy: false,
                embedded: false,
            });
            *slot.borrow_mut() = Some(fixture.clone());
            Root::new(fixture, window, cx)
        });
        let fixture = slot.borrow_mut().take().unwrap();
        cx.simulate_resize(size(px(800.), px(600.)));
        let mut checks = 0;
        for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
            cx.update(|window, cx| apply_theme(ThemePreset::default(), appearance, window, cx));
            for family in [None, Some("Menlo"), Some("Helvetica Neue")] {
                cx.update(|_, cx| {
                    fonts::apply(
                        FontPreferences {
                            ui: family.map(str::to_owned),
                            ..Default::default()
                        },
                        cx,
                    );
                });
                for rem in [12., 14., 18., 22.] {
                    cx.update(|_, cx| Theme::update(cx, |theme| theme.font_size = px(rem)));
                    for control_size in [Size::XSmall, Size::Small, Size::Medium, Size::Large] {
                        for embedded in [false, true] {
                            fixture.update(cx, |fixture, cx| {
                                fixture.size = control_size;
                                fixture.embedded = embedded;
                                cx.notify();
                            });
                            for _ in 0..3 {
                                cx.update(|window, cx| window.render_frame(cx));
                                cx.run_until_parked();
                            }
                            cx.update(|window, cx| {
                                let view = fixture.read(cx);
                                let frame = window.find("name").bounds();
                                let state = view.state.read(cx);
                                let line = state.range_to_bounds(&(0..SOURCE.len())).unwrap();
                                let text_size = rem * match control_size {
                                    Size::Large => 1.,
                                    Size::XSmall => 0.75,
                                    _ => 0.875,
                                };
                                // Actual caller/recipe style wins over Kit's size padding.
                                let mut field = view.field();
                                let padding = field.style().padding.top.map_or(
                                    control_size.input_py(),
                                    |value| value.to_pixels(frame.size.height.into(), window.rem_size()),
                                );
                                let clip_top = f32::from(frame.top() + padding) + 1.;
                                let clip_bottom = f32::from(frame.bottom() - padding) - 1.;
                                for scale in [1., 2.] {
                                    let (top, bottom) = ink_y(
                                        window, cx, text_system.as_ref(), f32::from(line.top()),
                                        f32::from(line.size.height), text_size, scale,
                                    );
                                    assert!(
                                        top >= clip_top && bottom <= clip_bottom,
                                        "{appearance:?}/{family:?}/{rem}/{control_size:?}/embedded={embedded}/scale={scale}: ink {top}..{bottom}, clip {clip_top}..{clip_bottom}"
                                    );
                                    checks += 1;
                                }
                                assert_eq!(state.value().as_ref(), SOURCE);
                            });
                        }
                    }
                }
            }
        }
        // A real old-default control must fail the same observer, so a broken
        // viewport cannot be hidden by an always-green line/value assertion.
        cx.update(|_, cx| {
            fonts::apply(FontPreferences::default(), cx);
            Theme::update(cx, |theme| theme.font_size = px(14.));
        });
        fixture.update(cx, |fixture, cx| {
            fixture.legacy = true;
            fixture.size = Size::Medium;
            fixture.embedded = false;
            cx.notify();
        });
        for _ in 0..3 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            let view = fixture.read(cx);
            let frame = window.find("name").bounds();
            let line = view
                .state
                .read(cx)
                .range_to_bounds(&(0..SOURCE.len()))
                .unwrap();
            let (top, bottom) = ink_y(
                window,
                cx,
                text_system.as_ref(),
                f32::from(line.top()),
                f32::from(line.size.height),
                14. * 0.875,
                2.,
            );
            assert!(
                top < f32::from(frame.top()) + 9. || bottom > f32::from(frame.bottom()) - 9.,
                "old Medium padding must reproduce the clipped glyph coverage"
            );
        });
        println!(
            "CoreText single-line: {checks} glyph-coverage checks passed; legacy clipping detected"
        );
        app.quit();
        // Base retains a background text-layout cleanup task in App globals.
        // Drop it after windows close but while the test dispatcher can still
        // schedule its receiver; dropping both together can re-enter the
        // channel's event lock during synchronous cancellation.
        app.update(|cx| cx.clear_globals());
        app.run_until_parked();
    }
}
