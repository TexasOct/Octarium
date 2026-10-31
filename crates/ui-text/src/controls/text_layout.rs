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

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, TestAppContext,
    TestSupportExt as _, VisualTestContext, Window, component::StyledExt as _, div, point, px, rgb,
    size, test::TestWindowExt as _,
};

use crate::theme::{MaterialTokens, typography};

const MARKER: u32 = 0x20f0b0;

struct ProseFrameFixture {
    document: crate::TextDocument,
    width: f32,
}

#[gpui_kit::test]
fn ordinary_body_and_interface_controls_keep_their_ratio_at_both_zoom_levels(
    cx: &mut TestAppContext,
) {
    crate::init_themed_app(cx);
    let source = "正文与控件保持比例。Read **this body** with `inline code`.\n\n```rust\nlet value = 1;\n```\n\n| 名称 | 数量 |\n| --- | --- |\n| source | 1 |\n";
    let (_, cx) = cx.add_window_view(|window, cx| {
        let fixture = cx.new(|_| ProseFrameFixture {
            document: crate::TextDocument::new("body-interface-zoom", source.into()),
            width: 400.,
        });
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    cx.simulate_resize(size(px(600.), px(1000.)));
    draw(cx);
    let replacements = crate::markdown::document_state_replacements();
    let mut family = None;
    for rem in [14., 16., 20., 14.] {
        cx.update(|window, cx| {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
            window.set_rem_size(px(rem));
        });
        crate::markdown::clear_text_root_observations();
        draw(cx);
        let roots = crate::markdown::text_root_observations();
        let body = roots
            .iter()
            .find(|root| root.text_style.font_size.to_pixels(root.rem_size) == px(rem))
            .expect("the actual Markdown text root must scale its 14px default with UI rem");
        let font = body.text_style.font_size.to_pixels(body.rem_size);
        let leading = body
            .text_style
            .line_height
            .to_pixels(body.text_style.font_size, body.rem_size);
        assert_eq!(
            leading,
            typography::BODY_MEDIUM.line_height * (px(rem) / typography::DEFAULT_INTERFACE_REM)
        );
        let control = typography::INTERFACE_PRIMARY.size.to_pixels(body.rem_size);
        assert!(
            control < font,
            "zoom must never make a control label larger than body text"
        );
        assert!((control / font - 13. / 16.).abs() < 0.001);
        let file_label = typography::FILE_TREE_LABEL.size.to_pixels(body.rem_size);
        assert!(
            (file_label / font - 13. / 14.).abs() < 0.001,
            "file identities stay one size step below ordinary body text at every zoom"
        );
        let dock = typography::DOCK_TITLE.size.to_pixels(body.rem_size);
        assert!(
            (dock / font - 13. / 14.).abs() < 0.001,
            "tab titles stay one size step quieter than ordinary body text"
        );
        if let Some(family) = &family {
            assert_eq!(&body.text_style.font_family, family);
        } else {
            family = Some(body.text_style.font_family.clone());
        }
        assert_eq!(
            crate::markdown::document_state_replacements(),
            replacements,
            "zoom changes geometry, not the retained document or source"
        );
        assert_eq!(copy_all(cx), source);
    }
}

impl Render for ProseFrameFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        div()
            .w(px(self.width))
            .min_w_0()
            .child(self.document.render_markdown(
                &tokens,
                "Menlo".into(),
                None,
                typography::BODY_MEDIUM,
            ))
    }
}

#[gpui_kit::test]
fn retained_prose_text_roots_equal_the_actual_document_frame_width(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|_| ProseFrameFixture {
            document: crate::TextDocument::new("session-message-prose", mixed_cjk_code().into()),
            width: 1200.,
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(2400.), px(2400.)));
    for width in [1200., 912., 640., 470., 360.] {
        fixture.update(cx, |fixture, cx| {
            fixture.width = width;
            cx.notify();
        });
        draw(cx);
        crate::markdown::clear_text_root_observations();
        draw(cx);
        cx.update(|window, _| {
            let prose = window.find("session-message-prose").bounds();
            let roots = crate::markdown::text_root_observations();
            assert!(
                !roots.is_empty(),
                "pane {width}: the prose text root must record"
            );
            let inner = roots
                .iter()
                .map(|root| root.content_width)
                .fold(Pixels::ZERO, Pixels::max);
            assert_eq!(
                prose.size.width, inner,
                "pane {width}: observed text width differs from the prose frame"
            );
        });
    }
}

struct SecondaryRequestFixture {
    prose: crate::TextDocument,
    tool: crate::TextDocument,
    width: f32,
    tool_only: bool,
}

impl Render for SecondaryRequestFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let mut secondary = tokens;
        secondary.on_surface = tokens.on_surface_variant;
        let tool_text = crate::theme::TypeToken {
            size: px(12.),
            line_height: px(20.),
        };
        div()
            .id("secondary-request-fixture")
            .v_flex()
            .w(px(self.width))
            .children((!self.tool_only).then(|| {
                self.prose
                    .render_markdown(&tokens, "Menlo".into(), None, typography::BODY_MEDIUM)
            }))
            .child(
                self.tool
                    .render_markdown(&secondary, "Menlo".into(), None, tool_text),
            )
    }
}

#[gpui_kit::test]
fn production_request_tool_text_paints_secondary_to_prose_and_copies_source(
    cx: &mut TestAppContext,
) {
    crate::init_themed_app(cx);
    let source = "Readable **output** with `inline code`.\n";
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|_| SecondaryRequestFixture {
            prose: crate::TextDocument::new("primary-prose", source.into()),
            tool: crate::TextDocument::new("secondary-tool", source.into()),
            width: 400.,
            tool_only: false,
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().unwrap();
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [400., 1200.] {
            cx.simulate_resize(size(px(width * 2.), px(1600.)));
            crate::markdown::clear_text_root_observations();
            fixture.update(cx, |f, cx| {
                f.width = width;
                f.tool_only = false;
                cx.notify();
            });
            draw(cx);
            let roots = crate::markdown::text_root_observations();
            let tokens = cx.update(|_, cx| MaterialTokens::current(cx));
            assert!(
                roots
                    .iter()
                    .any(
                        |root| root.text_style.font_size.to_pixels(root.rem_size) == px(14.)
                            && root.text_style.color == tokens.on_surface
                    ),
                "assistant prose retains its primary body text"
            );
            assert!(
                roots
                    .iter()
                    .any(
                        |root| root.text_style.font_size.to_pixels(root.rem_size) == px(12.)
                            && root.text_style.color == tokens.on_surface_variant
                    ),
                "rich tool output paints smaller secondary text"
            );
            fixture.update(cx, |f, cx| {
                f.tool_only = true;
                cx.notify();
            });
            draw(cx);
            assert_eq!(copy_all(cx), source);
        }
    }
}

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
    root: crate::markdown::TextRoot,
}

/// The production Markdown entry point in one fixed-width, marked container.
struct TextFixture {
    source: String,
    width: f32,
    overwide: Option<f32>,
    shape_request: Option<ShapeRequest>,
    shaped: Rc<RefCell<Option<crate::markdown::ShapedText>>>,
}

impl Render for TextFixture {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        let view = crate::markdown::render("session-message-prose", &self.source, &tokens, mono)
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
                        let shaped_text = crate::markdown::shape_text_lines(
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
    crate::init_themed_app(cx);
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
            crate::markdown::clear_text_root_observations();
            draw(cx);
            let roots = crate::markdown::text_root_observations();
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
        crate::markdown::clear_text_root_observations();
        draw(cx);
        let root = crate::markdown::text_root_observations()
            .into_iter()
            .max_by(|a, b| {
                a.content_width
                    .as_f32()
                    .total_cmp(&b.content_width.as_f32())
            })
            .expect("a text root records");
        assert_eq!(
            root.text_style.font_size.to_pixels(root.rem_size),
            typography::BODY_MEDIUM.size * (root.rem_size / typography::DEFAULT_INTERFACE_REM),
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
fn original_screenshot_paragraph_reflows_and_copies_without_source_changes(
    cx: &mut TestAppContext,
) {
    let stored = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ui-theme/tests/fixtures/markdown_width_source.md"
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
            crate::markdown::clear_text_root_observations();
            draw(cx);
            let roots = crate::markdown::text_root_observations();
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

struct HeadingFixture {
    document: crate::TextDocument,
    body: crate::theme::TypeToken,
}

impl Render for HeadingFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(600.))
            .text_size(px(40.))
            .line_height(px(60.))
            .child(self.document.render_markdown(
                &MaterialTokens::current(cx),
                "Menlo".into(),
                None,
                self.body,
            ))
    }
}

#[gpui_kit::test]
fn proportional_headings_render_all_levels_and_mapped_nested_paths(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|_| HeadingFixture {
            document: crate::TextDocument::new("heading-scale", "# Heading".into()),
            body: typography::BODY_MEDIUM,
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(900.), px(1400.)));
    // Tool output has a smaller font but deliberately retains 20px leading.
    for (body_size, body_height) in [(14., 20.), (12., 20.), (18., 25.)] {
        let scale = if body_size == 14. && body_height == 20. {
            cx.update(|window, _| window.rem_size() / typography::DEFAULT_INTERFACE_REM)
        } else {
            1.
        };
        for level in 1..=6 {
            let expected_size = body_size * scale * [24., 20., 18., 16., 15., 14.][level - 1] / 14.;
            let expected_height =
                body_height * scale * [32., 28., 26., 24., 22., 20.][level - 1] / 20.;
            for kind in [
                "ordinary",
                "reference",
                "html",
                "nested-reference",
                "nested-html",
            ] {
                let label = match kind {
                    "reference" | "nested-reference" => "[Heading][target]",
                    "html" | "nested-html" => "Heading <b>literal</b>",
                    _ => "Heading",
                };
                let heading = format!("{} {label}\n", "#".repeat(level));
                let source = if kind.starts_with("nested") {
                    format!("- outer\n  - inner\n\n    {heading}\n[target]: https://example.com\n")
                } else {
                    format!("{heading}\n[target]: https://example.com\n")
                };
                fixture.update(cx, |f, cx| {
                    f.body = crate::theme::TypeToken {
                        size: px(body_size),
                        line_height: px(body_height),
                    };
                    f.document = crate::TextDocument::new("heading-scale", source.clone().into());
                    cx.notify();
                });
                crate::markdown::clear_text_root_observations();
                draw(cx);
                if kind == "ordinary" {
                    let height = cx.update(|window, _| {
                        window.find("heading-scale-markdown-0").bounds().size.height
                    });
                    // Base 0.8.1's non-final heading gap follows its resolved
                    // heading font size (0.35em), not a fixed 0.3rem inset.
                    assert!(
                        (f32::from(height) - expected_height - expected_size * 0.35).abs() < 1.1,
                        "{kind} H{level} body={body_size}/{body_height}: {height:?} expected {expected_height}"
                    );
                } else {
                    let roots = crate::markdown::text_root_observations();
                    assert!(
                        roots.iter().any(|root| {
                            let size =
                                f32::from(root.text_style.font_size.to_pixels(root.rem_size));
                            let height = f32::from(
                                root.text_style
                                    .line_height
                                    .to_pixels(root.text_style.font_size, root.rem_size),
                            );
                            (size - expected_size).abs() < 0.01
                                && (height - expected_height).abs() < 0.01
                        }),
                        "{kind} H{level} body={body_size}/{body_height}: missing resolved heading {expected_size}/{expected_height}"
                    );
                }
                assert_eq!(copy_all(cx), source, "{kind} H{level} source Copy");
            }
        }
    }
}

#[gpui_kit::test]
fn retained_heading_body_change_reflows_chunks_without_reparsing(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let source = (1..=30)
        .map(|i| format!("# Heading {i}\n\nBody text for chunk {i}.\n\n"))
        .collect::<String>();
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|_| HeadingFixture {
            document: crate::TextDocument::new("heading-reflow", source.into()),
            body: typography::BODY_MEDIUM,
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(900.), px(1400.)));
    draw(cx);
    let before = crate::markdown::chunk_geometry_for("heading-reflow").unwrap();
    let replacements = crate::markdown::document_state_replacements();
    let fragments = crate::markdown::fragment_builds_for("heading-reflow");
    assert!(before.heights.len() > 1);
    fixture.update(cx, |f, cx| {
        f.body = crate::theme::TypeToken {
            size: px(18.),
            line_height: px(25.),
        };
        cx.notify();
    });
    draw(cx);
    let after = crate::markdown::chunk_geometry_for("heading-reflow").unwrap();
    assert_ne!(before.key_fingerprint, after.key_fingerprint);
    assert_ne!(before.heights[0], after.heights[0]);
    assert!(after.current[0]);
    assert_eq!(replacements, crate::markdown::document_state_replacements());
    assert_eq!(
        fragments,
        crate::markdown::fragment_builds_for("heading-reflow")
    );
    fixture.update(cx, |f, cx| {
        f.body = typography::BODY_MEDIUM;
        cx.notify();
    });
    draw(cx);
    let restored = crate::markdown::chunk_geometry_for("heading-reflow").unwrap();
    assert_eq!(before.key_fingerprint, restored.key_fingerprint);
    assert_eq!(before.heights[0], restored.heights[0]);
}
