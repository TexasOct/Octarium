//! Focused text-layout observation and containment tests for the Markdown
//! text seam.
//!
//! These tests exercise the production Markdown adapter rather than a whole
//! column or background wrapper. They read the width and resolved typography a
//! text root actually received through the app-owned probe, then check the
//! painted run quads — including inline-code chip backgrounds that override the
//! inherited text background — stay inside the resolved inner width. A narrow
//! control forces a wider definite width onto the same text path, so the check
//! is shown to detect real overflow instead of passing by construction.
//!
//! The panel fixture binds the Markdown root to the shared reading-column
//! foundation: the observed text width must equal the column's resolved text
//! width for the real pane.

use super::{activate, message, summary};
use crate::theme::{MaterialTokens, typography};
use crate::ui::sessions::resource::SessionResource;
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, TestAppContext,
    TestSupportExt as _, VisualTestContext, Window, div, point, px, rgb, size,
};
use std::{cell::RefCell, rc::Rc};

const MARKER: u32 = 0x20f0b0;

fn plain_cjk() -> String {
    "前面在聊 6.5840 的 Lab 3。当前状态：3A 测试能过，但 -race 下 TestManyElections3A 会报数据竞争。".repeat(3)
}

fn mixed_cjk_code() -> String {
    "前面在聊 6.5840 的 Lab 3。`go test -run 3A ./raft1/` 约 13.8s，`-race` 下 `TestManyElections3A` 会报数据竞争，见 raft.go:362-366 与 `votedFor`。".repeat(3)
}

fn cjk_list() -> String {
    "- 前面在聊 6.5840 的 Lab 3 `go test -run 3A ./raft1/` 约 13.8s\n- `-race` 下 `TestManyElections3A` 会报数据竞争 `raft.go:362-366`\n".repeat(3)
}

fn cjk_quote() -> String {
    "> 前面在聊 6.5840 的 Lab 3 `go test -run 3A ./raft1/` 约 13.8s `-race` 下 `TestManyElections3A` 会报数据竞争\n> raft.go:362-366 与 `votedFor`。\n".repeat(3)
}

fn long_url() -> String {
    format!("https://example.com/{}", "verylongsegment".repeat(20))
}

/// The inline-code chip and code-surface background role the Markdown adapter
/// uses for a code span, so chip quads can be checked alongside ordinary runs.
fn code_background(tokens: &MaterialTokens) -> gpui_kit::Background {
    gpui_kit::Background::from(tokens.surface_container_low)
}

fn text_background() -> gpui_kit::Background {
    gpui_kit::Background::from(rgb(MARKER))
}

/// Painted text-run quads inside `region` whose background is one of `roles`.
///
/// This covers every run style the adapter paints as a box: ordinary and link
/// runs inherit the fixture's text background, and an inline-code span overrides
/// it with the code surface. A check limited to the inherited background alone
/// would miss a chip that reached past the text boundary.
fn run_quads(
    window: &Window,
    region: Bounds<Pixels>,
    roles: &[gpui_kit::Background],
) -> Vec<Bounds<Pixels>> {
    let scale = window.scale_factor();
    let top = region.top().as_f32() * scale;
    let bottom = region.bottom().as_f32() * scale;
    window
        .painted_quads()
        .into_iter()
        .filter(|quad| {
            roles.contains(&quad.background)
                && quad.bounds.top().as_f32() >= top
                && quad.bounds.top().as_f32() < bottom
        })
        .map(|quad| {
            let logical = |value: f32| px(value / scale);
            Bounds {
                origin: point(
                    logical(quad.bounds.left().as_f32()),
                    logical(quad.bounds.top().as_f32()),
                ),
                size: size(
                    logical(quad.bounds.size.width.as_f32()),
                    logical(quad.bounds.size.height.as_f32()),
                ),
            }
        })
        .collect()
}

/// A one-shot request to shape plain text with an observed text root.
///
/// The shaping call runs inside a prepaint phase, so the requested text and
/// root are handed to a zero-size canvas for the next frame.
struct ShapeRequest {
    text: String,
    root: super::super::markdown::TextRoot,
}

/// The production Markdown entry point in one fixed-width, marked container.
struct TextFixture {
    source: String,
    width: f32,
    overwide: Option<f32>,
    shape_request: Option<ShapeRequest>,
    shaped: Rc<RefCell<Option<super::super::markdown::ShapedText>>>,
}

impl Render for TextFixture {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        let view =
            super::super::markdown::render("session-message-prose", &self.source, &tokens, mono)
                .into_any_element();
        div()
            .id("text-fixture")
            .test_support()
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .text_bg(rgb(MARKER))
            .child(match self.overwide {
                // Perturb the target text path: give the Markdown root a wider
                // definite width than the visible container it lives in.
                Some(wide) => div().w(px(wide)).child(view).into_any_element(),
                None => view,
            })
            .children(self.shape_request.as_ref().map(|request| {
                let shaped = self.shaped.clone();
                let text = request.text.clone();
                let root = request.root.clone();
                gpui_kit::canvas(
                    move |_bounds, window, cx| {
                        let shaped_text = super::super::markdown::shape_text_lines(
                            &text,
                            &root,
                            root.content_width,
                            window,
                            cx,
                        );
                        *shaped.borrow_mut() = Some(shaped_text);
                    },
                    |_, (), _, _| {},
                )
                .into_any_element()
            }))
    }
}

fn setup_fixture<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    width: f32,
) -> (Entity<TextFixture>, &'a mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source = source.to_owned();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|_| TextFixture {
            source,
            width,
            overwide: None,
            shape_request: None,
            shaped: Rc::new(RefCell::new(None)),
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().expect("fixture mounted");
    draw(cx);
    (fixture, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// The panel-mounted production Markdown, whose pane width and reading column
/// are the real ones.
struct PanelHost {
    resource: Entity<SessionResource>,
    panel: Option<Entity<super::SessionPanel>>,
    pane_width: f32,
}

impl Render for PanelHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().h_flex().child(
            div()
                .id("text-layout-pane")
                .test_support()
                .w(px(self.pane_width))
                .h_full()
                .min_w_0()
                .text_bg(rgb(MARKER))
                .children(self.panel.clone()),
        )
    }
}

fn setup_panel(cx: &mut TestAppContext) -> (Entity<PanelHost>, &mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| PanelHost {
            resource: cx.new(|_| SessionResource::new(summary("Text layout probe"))),
            panel: None,
            pane_width: 1200.,
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().expect("panel host mounted");
    let panel = host.update_in(cx, |host, window, cx| {
        let session_id = host.resource.read(cx).session_id().clone();
        let panel =
            cx.new(|cx| super::SessionPanel::new(session_id, host.resource.clone(), window, cx));
        host.panel = Some(panel.clone());
        cx.notify();
        panel
    });
    activate(&panel, true, cx);
    cx.simulate_resize(size(px(2400.), px(2400.)));
    (host, cx)
}

fn set_pane(host: &Entity<PanelHost>, width: f32, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.pane_width = width;
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn production_text_runs_stay_within_the_resolved_inner_width(cx: &mut TestAppContext) {
    let sources = [
        ("plain", plain_cjk()),
        ("mixed", mixed_cjk_code()),
        ("list", cjk_list()),
        ("quote", cjk_quote()),
        ("url", long_url()),
    ];
    for (kind, source) in &sources {
        let (fixture, cx) = setup_fixture(cx, source, 400.);
        let tokens = cx.update(|_, cx| MaterialTokens::current(cx));
        for width in [1200., 640., 470., 360.] {
            fixture.update(cx, |fixture, cx| {
                fixture.width = width;
                cx.notify();
            });
            draw(cx);
            crate::ui::sessions::panel::markdown::clear_text_root_observations();
            draw(cx);
            let roots = crate::ui::sessions::panel::markdown::text_root_observations();
            assert!(!roots.is_empty(), "{kind}/{width}: a text root must record");
            let inner = roots
                .iter()
                .map(|root| root.content_width)
                .fold(Pixels::ZERO, Pixels::max);
            assert!(inner > Pixels::ZERO, "{kind}/{width}: zero text width");
            assert!(
                inner <= px(width) + px(1.),
                "{kind}/{width}: text root measured {inner:?} wider than the pane"
            );
            cx.update(|window, _| {
                let region = window.find("text-fixture").bounds();
                let quads = run_quads(
                    window,
                    region,
                    &[text_background(), code_background(&tokens)],
                );
                assert!(!quads.is_empty(), "{kind}/{width}: text runs must paint");
                for quad in quads {
                    assert!(
                        quad.right() <= region.right() + px(1.),
                        "{kind}/{width}: a run reaches {:?} past the bound {:?}",
                        quad.right(),
                        region.right()
                    );
                    assert!(
                        quad.left() >= region.left() - px(1.),
                        "{kind}/{width}: a run starts left of the bound"
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
fn inherited_typography_wraps_at_the_observed_width(cx: &mut TestAppContext) {
    let source = plain_cjk();
    let (fixture, cx) = setup_fixture(cx, &source, 1200.);
    let mut lines_at = Vec::new();
    for width in [1200., 360.] {
        fixture.update(cx, |fixture, cx| {
            fixture.width = width;
            cx.notify();
        });
        draw(cx);
        crate::ui::sessions::panel::markdown::clear_text_root_observations();
        draw(cx);
        let root = crate::ui::sessions::panel::markdown::text_root_observations()
            .into_iter()
            .max_by(|a, b| {
                a.content_width
                    .as_f32()
                    .total_cmp(&b.content_width.as_f32())
            })
            .expect("a text root records");
        assert_eq!(
            root.text_style.font_size.to_pixels(root.rem_size),
            typography::BODY_MEDIUM.size,
            "width {width}: body font size reaches the text root"
        );
        assert_eq!(
            root.rem_size,
            px(16.),
            "width {width}: rem scale reaches the text root"
        );
        // Shaping runs in a prepaint phase inside a zero-size canvas on the
        // next frame, using the root the previous frame recorded.
        fixture.update(cx, |fixture, cx| {
            *fixture.shaped.borrow_mut() = None;
            fixture.shape_request = Some(ShapeRequest {
                text: source.clone(),
                root: root.clone(),
            });
            cx.notify();
        });
        draw(cx);
        let shaped = fixture
            .update(cx, |fixture, _| fixture.shaped.borrow_mut().take())
            .expect("the shaping canvas records line widths");
        assert!(
            shaped.line_count >= 1,
            "width {width}: shaped at least one line"
        );
        assert!(
            shaped.widest <= root.content_width + px(1.),
            "width {width}: shaped line {:?} past content width {:?}",
            shaped.widest,
            root.content_width
        );
        lines_at.push((width, shaped.line_count));
    }
    assert!(
        lines_at[0].1 < lines_at[1].1,
        "the inherited typography must wrap to more lines in the narrow pane: {lines_at:?}"
    );
}

#[gpui_kit::test]
fn overwide_text_root_control_overflows_and_is_detected(cx: &mut TestAppContext) {
    let source = mixed_cjk_code();
    let (fixture, cx) = setup_fixture(cx, &source, 320.);
    let tokens = cx.update(|_, cx| MaterialTokens::current(cx));
    // Sanity: without the perturbation every run stays inside the bound.
    let contained = cx.update(|window, _| {
        let region = window.find("text-fixture").bounds();
        run_quads(
            window,
            region,
            &[text_background(), code_background(&tokens)],
        )
        .into_iter()
        .all(|quad| quad.right() <= region.right() + px(1.))
    });
    assert!(contained, "control fixture starts contained");
    // Perturb the target path: a definite width more than twice the bound.
    fixture.update(cx, |fixture, cx| {
        fixture.overwide = Some(704.);
        cx.notify();
    });
    draw(cx);
    let overflowed = cx.update(|window, _| {
        let region = window.find("text-fixture").bounds();
        run_quads(
            window,
            region,
            &[text_background(), code_background(&tokens)],
        )
        .into_iter()
        .any(|quad| quad.right() > region.right() + px(1.))
    });
    assert!(
        overflowed,
        "the over-wide control must actually overflow; otherwise the containment check is ineffective"
    );
}

#[gpui_kit::test]
fn production_selection_copy_and_incremental_settle_preserve_source(cx: &mut TestAppContext) {
    let first = mixed_cjk_code();
    let (fixture, cx) = setup_fixture(cx, &first, 480.);
    assert_eq!(copy_all(cx), first);
    let settled = format!("{first}\n\n补充：`votedFor` 需要加锁，见 raft.go:362-366。");
    fixture.update(cx, |fixture, cx| {
        fixture.source = settled.clone();
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy_all(cx), settled);
}

fn copy_all(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("<unset>".to_owned()))
    });
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    })
}

#[gpui_kit::test]
fn panel_prose_text_roots_use_the_reading_column_text_width(cx: &mut TestAppContext) {
    let (host, cx) = setup_panel(cx);
    let resource = host.read_with(cx, |host, _| host.resource.clone());
    resource.update(cx, |resource, cx| {
        resource.conversation_mut().timeline = vec![message(&mixed_cjk_code())];
        cx.notify();
    });
    for pane_width in [1200., 912., 640., 470., 360.] {
        set_pane(&host, pane_width, cx);
        crate::ui::sessions::panel::markdown::clear_text_root_observations();
        draw(cx);
        cx.update(|window, _| {
            let pane = window.find("text-layout-pane").bounds();
            let prose = window.find("session-message-prose").bounds();
            let expected = super::super::layout::ReadingColumn::for_pane(pane.size.width);
            let roots = crate::ui::sessions::panel::markdown::text_root_observations();
            assert!(
                !roots.is_empty(),
                "pane {pane_width}: the prose text root must record"
            );
            let inner = roots
                .iter()
                .map(|root| root.content_width)
                .fold(Pixels::ZERO, Pixels::max);
            assert_eq!(
                prose.size.width, inner,
                "pane {pane_width}: observed text width differs from the prose frame"
            );
            assert!(
                inner <= expected.text_width() + px(1.),
                "pane {pane_width}: text measured {inner:?} past column text width {:?}",
                expected.text_width()
            );
        });
    }
}

#[gpui_kit::test]
fn original_screenshot_paragraph_reflows_and_copies_without_source_changes(
    cx: &mut TestAppContext,
) {
    let stored = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/stream_original_overflow.md"
    ));
    let source = stored.strip_suffix('\n').expect("fixture final newline");
    assert_eq!(source.len(), 3096);
    assert_eq!(source.chars().count(), 1988);
    assert!(!source.contains('\n'));
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        let (fixture, cx) = setup_fixture(cx, source, 848.);
        cx.simulate_resize(size(px(2400.), px(2400.)));
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::default(), appearance, window, cx)
        });
        let tokens = cx.update(|_, cx| MaterialTokens::current(cx));
        for width in [848., 836., 576., 406., 296., 848.] {
            fixture.update(cx, |fixture, cx| {
                fixture.width = width;
                cx.notify();
            });
            draw(cx);
            super::super::markdown::clear_text_root_observations();
            draw(cx);
            let roots = super::super::markdown::text_root_observations();
            assert!(!roots.is_empty());
            for root in roots {
                assert_eq!(root.content_width, px(width));
                assert_eq!(
                    root.text_style.font_family.as_ref(),
                    typography::MARKDOWN_FONT_FAMILY
                );
                assert_eq!(
                    root.text_style.font_size.to_pixels(root.rem_size),
                    typography::BODY_MEDIUM.size
                );
            }
            cx.update(|window, _| {
                let region = window.find("text-fixture").bounds();
                let mut quads = run_quads(window, region, &[text_background()]);
                let code_quads = run_quads(window, region, &[code_background(&tokens)]);
                assert!(!quads.is_empty(), "ordinary text runs must paint");
                assert!(
                    code_quads.len() >= 52,
                    "all 52 inline-code spans must paint"
                );
                quads.extend(code_quads);
                assert!(
                    quads
                        .iter()
                        .all(|quad| quad.right() <= region.right() + px(1.)),
                    "{appearance:?}/{width}: painted overflow"
                );
            });
            assert_eq!(copy_all(cx), source, "{appearance:?}/{width}: Source Copy");
        }
    }
}
