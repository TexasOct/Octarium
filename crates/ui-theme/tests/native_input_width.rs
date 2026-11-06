//! CoreText regression for mixed Chinese/Latin Textarea soft wrapping.
//! Uses real font measurement in TestWindow; no desktop window is opened.
fn main() {
    #[cfg(target_os = "macos")]
    native::run();
}

#[cfg(target_os = "macos")]
mod native {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, Styled as _, TestAppContext, TestDispatcher, TestSupportExt as _, Window,
        component::{
            Root, Sizable as _, StyledExt as _,
            input::{Textarea, TextareaState},
        },
        div, px, size,
        test::TestWindowExt as _,
    };
    use octarium_ui_theme::fonts::{self, FontPreferences, FontTarget};

    const SOURCE: &str = "继续添加UI层面的一些新的设置，针对UI面板、terminal、file三个不同的部分，我们需要为其提供统一和各自的默认字体配置，其中各自的优先级最高，然后是统一，最后是系统默认，我们的可配置值都可以是缺省的，请开始完善";
    struct Fixture {
        editor: Entity<TextareaState>,
        width: f32,
        raw_system: bool,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("frame")
                .test_support()
                .w(px(self.width))
                .v_flex()
                .border_1()
                .font_family(if self.raw_system {
                    ".SystemUIFont".into()
                } else {
                    fonts::reading_family(cx)
                })
                .child(
                    Textarea::new(&self.editor)
                        .small()
                        .w_full()
                        .min_w_0()
                        .min_h(px(92.))
                        .max_h(px(240.))
                        .items_start()
                        .pl(px(12.))
                        .pr(px(2.))
                        .appearance(false)
                        .bordered(false),
                )
        }
    }
    pub fn run() {
        let platform = gpui_kit::platform::current_platform(true);
        let mut app = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            Some("native_input_width"),
            platform.text_system(),
        );
        app.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let (_, cx) = app.add_window_view(|window, cx| {
            let editor = cx.new(|cx| TextareaState::new(window, cx));
            let fixture = cx.new(|_| Fixture {
                editor,
                width: 660.,
                raw_system: false,
            });
            *slot.borrow_mut() = Some(fixture.clone());
            Root::new(fixture, window, cx)
        });
        let fixture = slot.borrow_mut().take().unwrap();
        cx.simulate_resize(size(px(1600.), px(1200.)));
        let editor = fixture.read_with(cx, |fixture, _| fixture.editor.clone());
        let choices = [
            ("default", FontPreferences::default()),
            (
                "shared Menlo",
                FontPreferences {
                    unified: Some("Menlo".into()),
                    ..Default::default()
                },
            ),
            (
                "UI overrides shared",
                FontPreferences {
                    unified: Some("Menlo".into()),
                    ui: Some("Helvetica Neue".into()),
                    ..Default::default()
                },
            ),
            ("reset", FontPreferences::default()),
        ];
        for source in [SOURCE.to_owned(), "中文".repeat(100), "x".repeat(240)] {
            editor.update_in(cx, |editor, window, cx| {
                editor.set_value(source.clone(), window, cx)
            });
            for (label, preferences) in &choices {
                cx.update(|_, cx| fonts::apply(preferences.clone(), cx));
                for width in [660., 360., 848., 660.] {
                    fixture.update(cx, |fixture, cx| {
                        fixture.width = width;
                        cx.notify();
                    });
                    for _ in 0..4 {
                        cx.update(|window, cx| window.render_frame(cx));
                        cx.run_until_parked();
                    }
                    cx.update(|window, cx| {
                        let frame = window.find("frame").bounds();
                        let state = editor.read(cx);
                        assert_eq!(state.value().as_ref(), source);
                        let mut right = frame.left();
                        for (offset, ch) in source.char_indices() {
                            let bounds = state
                                .range_to_bounds(&(offset..offset + ch.len_utf8()))
                                .unwrap();
                            right = right.max(bounds.right());
                        }
                        println!(
                            "CoreText input {label}/{width}: right clearance {:?}",
                            frame.right() - right
                        );
                        assert!(
                            right <= frame.right() - px(16.),
                            "{label}/{width}: glyphs reach {right:?}, frame {frame:?}"
                        );
                        assert_eq!(
                            fonts::family(FontTarget::File, cx),
                            fonts::family(FontTarget::Terminal, cx)
                        );
                    });
                }
            }
        }
        // Same real editor, source and geometry without the compatibility path.
        // This block used to assert the opposite: under Kit's pinned gpui-pre
        // 0.3.7 the per-character wrapper undermeasured `.SystemUIFont` runs, so
        // the raw system font overflowed the input's right padding and
        // `fonts::reading_family` compensated for it. gpui-pre 0.3.10 measures
        // the same run correctly (about 40px of clearance at 848pt), so the
        // control now guards the fixed behaviour: if upstream reintroduces the
        // under-measurement, the clearance drops under 16px and this fails.
        editor.update_in(cx, |editor, window, cx| {
            editor.set_value(SOURCE, window, cx)
        });
        fixture.update(cx, |fixture, cx| {
            fixture.width = 848.;
            fixture.raw_system = true;
            cx.notify();
        });
        for _ in 0..4 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            let frame = window.find("frame").bounds();
            let state = editor.read(cx);
            let mut right = frame.left();
            for (offset, ch) in SOURCE.char_indices() {
                let bounds = state
                    .range_to_bounds(&(offset..offset + ch.len_utf8()))
                    .unwrap();
                right = right.max(bounds.right());
            }
            println!(
                "CoreText raw system/848: right clearance {}",
                frame.right() - right
            );
            assert!(
                right <= frame.right() - px(16.),
                "raw system-font run must keep the safe right clearance: \
                 glyphs reach {right:?}, frame {frame:?}"
            );
        });
        // gpui-pre 0.3.10's `TestAppContext::quit` never returns while the live
        // Textarea still has a pending timer registered, so it hangs teardown
        // after every assertion above has passed. This binary's verdict is its
        // assertions, so let `run` returning end the process instead of quit.
    }
}
