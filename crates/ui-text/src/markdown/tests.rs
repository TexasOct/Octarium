use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext,
    Window,
    base::{SelectionFormat, TextView, TextViewState},
    component::StyledExt as _,
    div, point,
    prelude::FluentBuilder as _,
    px,
    test::TestWindowExt as _,
};

use super::{LinkPolicy, has_markdown_structure, link_policy};

const TEXT_BACKGROUND: u32 = 0x20f0b0;

mod selection_lists;
mod table_copy;
mod table_graphemes;

struct Harness {
    state: Entity<TextViewState>,
    source: String,
    width: f32,
    plain: bool,
    production: bool,
    production_id: String,
    repeat: bool,
}

impl Render for Harness {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        let view = if self.production {
            super::render(
                self.production_id.clone(),
                &self.source,
                &tokens,
                mono.clone(),
            )
            .into_any_element()
        } else {
            super::rich_text(
                TextView::new(&self.state),
                &tokens,
                mono.clone(),
                super::definitions(&self.source),
            )
            .selection_format(if self.plain {
                SelectionFormat::Plain
            } else {
                SelectionFormat::Source
            })
            .into_any_element()
        };
        div()
            .id("markdown-fixture")
            .test_support()
            .when(!self.production, |root| {
                root.capture_action(super::copy_selection)
            })
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .text_bg(gpui_kit::rgb(TEXT_BACKGROUND))
            .child(
                div()
                    .id("document-a")
                    .test_support()
                    .min_w_0()
                    .w_full()
                    .child(view),
            )
            .children(self.repeat.then(|| {
                div()
                    .id("document-b")
                    .test_support()
                    .min_w_0()
                    .w_full()
                    .child(super::render("probe", "other `row`", &tokens, mono))
            }))
    }
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    width: f32,
) -> (Entity<Harness>, &'a mut VisualTestContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source = source.to_owned();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let harness = cx.new(|cx| Harness {
            state: cx.new(|cx| TextViewState::markdown(&source, cx)),
            source,
            width,
            plain: false,
            production: false,
            production_id: "probe".to_owned(),
            repeat: false,
        });
        *capture.borrow_mut() = Some(harness.clone());
        gpui_kit::component::Root::new(harness, window, cx)
    });
    let harness = captured.borrow_mut().take().unwrap();
    draw(cx);
    (harness, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn copy_all(harness: &Entity<Harness>, cx: &mut VisualTestContext) -> String {
    let state = harness.read_with(cx, |h, _| h.state.clone());
    cx.update(|window, cx| {
        let focus = state.read(cx).focus_handle().clone();
        focus.focus(window, cx);
    });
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

fn production(harness: &Entity<Harness>, cx: &mut VisualTestContext) {
    harness.update(cx, |h, cx| {
        h.production = true;
        cx.notify();
    });
    draw(cx);
}

fn copy_production_at(
    position: gpui_kit::Point<gpui_kit::Pixels>,
    cx: &mut VisualTestContext,
) -> String {
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("<unset>".to_owned()))
    });
    cx.simulate_click(position, gpui_kit::Modifiers::default());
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

fn replace(harness: &Entity<Harness>, source: &str, cx: &mut VisualTestContext) {
    harness.update(cx, |h, cx| {
        h.source = source.to_owned();
        h.state.update(cx, |state, cx| state.set_text(source, cx));
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn quiet_code_and_table_styles_follow_light_and_dark_tokens(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx, "initial", 400.);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
            let tokens = crate::theme::MaterialTokens::current(cx);
            let typography = crate::theme::typography::BODY_MEDIUM;
            let style = super::text_style(&tokens, "Menlo".into(), typography);
            let code = style.code_block();
            assert_eq!(tokens.surface_container.a, 1.);
            assert_eq!(code.background, Some(tokens.surface_container.into()));
            assert_ne!(code.background, Some(tokens.surface_container_low.into()));
            assert_eq!(code.border_widths.left, Some(px(0.).into()));
            assert_eq!(code.border_widths.top, Some(px(0.).into()));
            assert_eq!(
                code.corner_radii.top_left,
                Some(crate::theme::shape::SURFACE.into())
            );
            assert!(code.box_shadow.as_ref().is_none_or(Vec::is_empty));
            let mut retained = super::render_code(
                "quiet-code-style",
                &super::CodeContent {
                    value: "-old\n+new".into(),
                    language: Some("diff".to_owned()),
                },
                &tokens,
                "Menlo".into(),
                typography,
                None,
            );
            assert_eq!(retained.style().background, code.background);
            assert_eq!(retained.style().border_widths, code.border_widths);
            assert_eq!(retained.style().corner_radii, code.corner_radii);
            assert_eq!(retained.style().text, code.text);
            assert_eq!(style.table().overflow.x, Some(gpui_kit::Overflow::Scroll));
            assert_eq!(style.table().border_widths.left, Some(px(0.).into()));
            assert_eq!(style.table().corner_radii.top_left, Some(px(0.).into()));
            assert_eq!(style.table().background, Some(tokens.surface.into()));
            assert_eq!(tokens.surface_container.a, 1.);
            assert_eq!(
                style.table_head().background,
                Some(tokens.surface_container.into())
            );
            assert_ne!(style.table_head().background, style.table().background);
            assert_eq!(style.table_cell().border_widths.right, Some(px(0.).into()));
            assert_eq!(style.table_cell().margin.right, Some((-px(1.)).into()));
        });
    }
}

#[gpui_kit::test]
fn quiet_diff_and_table_render_and_copy_exact_source_across_themes(cx: &mut TestAppContext) {
    let source = "~~~diff\n-old\t \n+new 中文 😀\n~~~\n\n| Item | Before | After |\n|:---|---:|---:|\n| count | 10 | 12 |\n";
    let (h, cx) = setup(cx, source, 400.);
    assert_eq!(copy_all(&h, cx), source);
    production(&h, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [360., 880.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(900.)));
            h.update(cx, |h, cx| {
                h.width = width;
                cx.notify();
            });
            draw(cx);
            let focus = cx.update(|window, cx| {
                let tokens = crate::theme::MaterialTokens::current(cx);
                let quads = window.painted_quads();
                let surface = quads
                    .iter()
                    .find(|quad| {
                        quad.background == tokens.surface_container.into()
                            && quad.corner_radii.top_left.as_f32() > 0.
                    })
                    .expect("real code must paint its opaque rounded inset");
                assert_eq!(surface.background.as_solid().unwrap().a, 1.);
                assert_eq!(surface.border_widths.left.as_f32(), 0.);
                assert_eq!(surface.border_widths.top.as_f32(), 0.);
                assert!(
                    quads.iter().any(|quad| {
                        quad.border_color == tokens.outline_variant
                            && quad.border_widths.bottom.as_f32() > 0.
                            && quad.border_widths.left.as_f32() == 0.
                            && quad.border_widths.top.as_f32() == 0.
                    }),
                    "{appearance:?}/{width}: real language header keeps only its separator"
                );
                let leaf = window.within("document-a").find("probe-markdown-0");
                assert_eq!(leaf.label(), Some("-old\t \n+new 中文 😀"));
                assert!(leaf.bounds().right() <= px(width + 1.));
                leaf.bounds().origin + point(px(40.), px(10.))
            });
            assert_eq!(copy_production_at(focus, cx), source);
        }
    }
}

#[gpui_kit::test]
fn maintained_parser_formats_inline_headings_breaks_and_code(cx: &mut TestAppContext) {
    let source = "# **Title** with `code`\n\n中文 **strong** *emphasis* ~~strike~~ and ``a`b``.\nsoft line  \nhard line\\\nlast\n\n~~~rust\n  fn main() {\n\tprintln!(\"中文\");\n  }\n~~~\n\n> **quoted**\n\n---\n";
    let (h, cx) = setup(cx, source, 400.);
    assert_eq!(copy_all(&h, cx), source);
    h.update(cx, |h, cx| {
        h.plain = true;
        cx.notify();
    });
    draw(cx);
    let plain = copy_all(&h, cx);
    assert!(plain.contains("Title with code"), "{plain:?}");
    assert!(
        plain.contains("中文 strong emphasis strike and a`b. soft line\nhard line\nlast"),
        "{plain:?}"
    );
    assert!(
        plain.contains("  fn main() {\n\tprintln!(\"中文\");\n  }"),
        "{plain:?}"
    );
    assert!(!plain.contains("**"), "{plain:?}");
    assert!(!plain.contains("~~~"), "{plain:?}");
}

#[gpui_kit::test]
fn list_parser_preserves_ordinals_nesting_multiline_and_tasks(cx: &mut TestAppContext) {
    let source = "7. **first** `item`\n   continuation\n\n   second paragraph\n\n   12. nested **twelve**\n   13. nested thirteen\n8. second\n\n- [x] done\n- [ ] waiting\n";
    let (h, cx) = setup(cx, source, 400.);
    assert_eq!(copy_all(&h, cx), source);
    cx.update(|w, _| {
        let mut document = w.within("document-a");
        let mut list = document.within("list-0");
        let continuation = list.find("session-markdown-list-item-0").bounds();
        let mut first = list.within("session-markdown-list-item-0");
        assert_eq!(first.find("markdown-list-marker").label(), Some("7."));
        let mut nested = first.within(("nested-list", 2usize));
        assert_eq!(
            nested
                .within("session-markdown-nested-list-item-1-0")
                .find("markdown-nested-list-marker-1")
                .label(),
            Some("12.")
        );
        assert_eq!(
            nested
                .within("session-markdown-nested-list-item-1-1")
                .find("markdown-nested-list-marker-1")
                .label(),
            Some("13.")
        );
        assert!(
            continuation.size.height > px(60.),
            "multiline list item must reserve its content height: {continuation:?}"
        );
    });
}

#[gpui_kit::test]
fn unsupported_html_images_and_math_remain_literal_and_copy_exactly(cx: &mut TestAppContext) {
    let source = "inline <b>raw</b> ![alt](https://example.com/never-load.png) and $x^2$.\n\n<script>alert('x')</script>\n\n$$\nx^2 + y^2\n$$\n\n```mermaid\ngraph TD; A-->B\n```";
    let (h, cx) = setup(cx, source, 400.);
    assert_eq!(copy_all(&h, cx), source);
    assert_eq!(cx.opened_url(), None);
    h.update(cx, |h, cx| {
        h.plain = true;
        cx.notify();
    });
    draw(cx);
    let plain = copy_all(&h, cx);
    for literal in [
        "<b>raw</b>",
        "![alt](https://example.com/never-load.png)",
        "$x^2$",
        "<script>alert('x')</script>",
        "$$\nx^2 + y^2\n$$",
        "graph TD; A-->B",
    ] {
        assert!(plain.contains(literal), "lost {literal:?}: {plain:?}");
    }
}

#[gpui_kit::test]
fn incremental_unfinished_fences_match_settled_source(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "before `unfinished", 400.);
    for source in [
        "before `unfinished",
        "before `finished`\n\n````rust\n  code\n```",
        "before `finished`\n\n````rust\n  code\n```\n````\n\n[link](https://example.com)",
    ] {
        replace(&h, source, cx);
        assert_eq!(copy_all(&h, cx), source);
    }
    let final_source = h.read_with(cx, |h, _| h.source.clone());
    h.update(cx, |h, cx| {
        h.state = cx.new(|cx| TextViewState::markdown(&final_source, cx));
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy_all(&h, cx), final_source);
}

#[gpui_kit::test]
fn web_mail_and_local_targets_activate_through_real_links(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "[web](https://example.com)", 400.);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(cx.opened_url(), Some("https://example.com".to_owned()));
    replace(&h, "[mail](mailto:person@example.com)", cx);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("mailto:person@example.com".to_owned())
    );
    let local = "docs/README.md";
    replace(&h, &format!("[workflow]({local})"), cx);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    draw(cx);
    cx.update(|w, cx| {
        assert_eq!(w.find("markdown-link-target").label(), Some(local));
        w.click("markdown-copy-target", cx);
    });
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some(local.to_owned())
    );
    assert_eq!(
        cx.opened_url(),
        Some("mailto:person@example.com".to_owned()),
        "local activation must not invoke the OS"
    );
}

#[gpui_kit::test]
fn long_text_code_and_tables_preserve_source_within_resized_widths(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "initial", 400.);
    let long = "verylongsegment".repeat(50);
    for width in [400., 1200.] {
        cx.simulate_resize(gpui_kit::size(px(width), px(2000.)));
        h.update(cx, |h, cx| {
            h.width = width;
            cx.notify();
        });
        for source in [
            format!("https://example.com/{long}"),
            format!("prefix `{long}` tail"),
            format!("```text\n  {long}\n```"),
            format!("|first|second|third|\n|---|---|---|\n|{long}|{long}|{long}|\n"),
        ] {
            replace(&h, &source, cx);
            assert_eq!(copy_all(&h, cx), source);
            cx.update(|w, cx| {
                let bounds = h.read(cx).state.read(cx).bounds();
                assert!(bounds.size.width <= px(width + 1.), "{width}: {bounds:?}");
                let painted = w
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| {
                        quad.background
                            == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND))
                    })
                    .collect::<Vec<_>>();
                assert!(
                    !painted.is_empty(),
                    "fixture must paint actual text backgrounds"
                );
                if !source.starts_with('|') {
                    assert!(
                        painted.iter().all(|q| q.bounds.right()
                            <= gpui_kit::ScaledPixels::from((width + 1.) * w.scale_factor())),
                        "{width}: text painted beyond transcript width"
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
fn production_observation_ids_are_scoped_and_update_independently(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "## **Title**\n\n- first\n\n```rust\ncode\n```", 400.);
    h.update(cx, |h, cx| {
        h.production = true;
        h.repeat = true;
        cx.notify();
    });
    draw(cx);
    cx.update(|w, _| {
        let first = w.within("document-a");
        assert_eq!(first.find("probe-markdown-0").label(), Some("Title"));
        assert_eq!(
            first.find("session-markdown-list-item-0").label(),
            Some("first")
        );
        assert_eq!(first.find("probe-markdown-2").label(), Some("code"));
        assert_eq!(
            w.within("document-b").find("probe").label(),
            Some("other `row`")
        );
    });
    replace(&h, "## Changed\n\n- second\n\n~~~rust\nnew code\n~~~", cx);
    cx.update(|w, _| {
        assert_eq!(
            w.within("document-a").find("probe-markdown-2").label(),
            Some("new code")
        );
        assert_eq!(
            w.within("document-b").find("probe").label(),
            Some("other `row`")
        );
    });
}

#[gpui_kit::test]
fn production_copy_preserves_source_from_heading_list_and_code_focus(cx: &mut TestAppContext) {
    let source = "## **Title**\n\n7. first `item`\n8. second\n\n~~~rust\n  code\t \n~~~\n";
    let (h, cx) = setup(cx, source, 400.);
    production(&h, cx);
    for selector in [
        "probe-markdown-0",
        "session-markdown-list-item-0",
        "probe-markdown-2",
    ] {
        let bounds = cx.update(|window, _| window.within("document-a").find(selector).bounds());
        assert_eq!(
            copy_production_at(bounds.origin + point(px(40.), px(10.)), cx),
            source,
            "focus {selector}"
        );
    }
    replace(&h, "  plain 中文 with escaped \\*stars\\*\n", cx);
    assert_eq!(
        copy_production_at(point(px(12.), px(10.)), cx),
        "  plain 中文 with escaped \\*stars\\*\n"
    );
    h.update(cx, |h, cx| {
        h.repeat = true;
        cx.notify();
    });
    draw(cx);
    let second = cx.update(|window, _| window.within("document-b").find("probe").bounds());
    assert_eq!(
        copy_production_at(second.origin + point(px(12.), px(10.)), cx),
        "other `row`"
    );
}

#[gpui_kit::test]
fn production_references_resolve_in_heading_list_and_incremental_updates(cx: &mut TestAppContext) {
    let (control, cx) = setup(cx, "[control][c]\n\n[c]: https://control.example\n", 400.);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://control.example".to_owned()),
        "Base reference control"
    );
    let source = "before\n\n## [heading][h]\n\n7. [item][i]\n\n[h]: https://heading.example\n[i]: https://item.example\n";
    let h = control;
    replace(&h, source, cx);
    production(&h, cx);
    let header = cx.update(|window, _| {
        window
            .within("document-a")
            .find("probe-markdown-1")
            .bounds()
    });
    cx.simulate_click(
        header.origin + point(px(12.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://heading.example".to_owned()));
    let item = cx.update(|window, _| {
        window
            .within("document-a")
            .find("session-markdown-list-item-0")
            .bounds()
    });
    cx.simulate_click(
        item.origin + point(px(40.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://item.example".to_owned()));
    assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
    for target in ["https://updated.example", "https://settled.example"] {
        let updated = format!(
            "before\n\n## [heading][h]\n\n7. [item][i]\n\n[h]: {target}\n[i]: {target}/item\n"
        );
        replace(&h, &updated, cx);
        let header = cx.update(|window, _| {
            window
                .within("document-a")
                .find("probe-markdown-1")
                .bounds()
        });
        cx.simulate_click(
            header.origin + point(px(12.), px(10.)),
            gpui_kit::Modifiers::default(),
        );
        assert_eq!(cx.opened_url(), Some(target.to_owned()));
        assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), updated);
    }
}

#[gpui_kit::test]
fn production_drag_copies_across_list_without_duplicates(cx: &mut TestAppContext) {
    let source = "before\n\n7. first\n8. second\n\nafter";
    let (h, cx) = setup(cx, source, 400.);
    production(&h, cx);
    let bounds = cx.update(|window, _| window.within("document-a").find("probe").bounds());
    cx.simulate_mouse_down(
        bounds.origin + point(px(0.), px(6.)),
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    let end = point(bounds.right() - px(1.), bounds.bottom() - px(6.));
    cx.simulate_mouse_move(
        end,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    });
    assert_eq!(copied, source);
}

#[gpui_kit::test]
fn production_autolinks_activate_mail_and_www(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "<person@example.com>", 400.);
    production(&h, cx);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("mailto:person@example.com".to_owned())
    );
    replace(&h, "www.example.com", cx);
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(cx.opened_url(), Some("http://www.example.com".to_owned()));
}

#[gpui_kit::test]
fn append_retains_previously_committed_reference_targets(cx: &mut TestAppContext) {
    let source = "[reference][r]\n\n[r]: https://committed.example\n\ncommitted paragraph";
    let (h, cx) = setup(cx, source, 400.);
    h.update(cx, |h, cx| {
        h.state.update(cx, |state, cx| {
            state.push_str("\n\nappended [reference][r]", cx)
        });
        cx.notify();
    });
    draw(cx);
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    cx.simulate_click(point(px(12.), px(10.)), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://committed.example".to_owned())
    );
    assert_eq!(
        copy_all(&h, cx),
        format!("{source}\n\nappended [reference][r]")
    );
}

#[gpui_kit::test]
fn production_resize_keeps_text_contained_and_table_scroll_preserves_source(
    cx: &mut TestAppContext,
) {
    let (h, cx) = setup(cx, "initial", 400.);
    production(&h, cx);
    let long = "verylongsegment".repeat(50);
    let columns = (0..80)
        .map(|i| format!("field{i}"))
        .collect::<Vec<_>>()
        .join("|");
    let delimiter = vec!["---"; 80].join("|");
    let cells = vec!["data"; 80].join("|");
    let table = format!("|{columns}|\n|{delimiter}|\n|{cells}|\n");
    for width in [400., 1200.] {
        cx.simulate_resize(gpui_kit::size(px(width), px(2000.)));
        h.update(cx, |h, cx| {
            h.width = width;
            cx.notify();
        });
        for source in [
            format!("## **{long}**"),
            format!("https://example.com/{long}"),
            format!("prefix `{long}` tail"),
            format!("~~~text\n  {long}\n~~~"),
        ] {
            replace(&h, &source, cx);
            assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
            cx.update(|window, _| {
                let end = gpui_kit::ScaledPixels::from((width + 1.) * window.scale_factor());
                let quads = window
                    .painted_quads()
                    .into_iter()
                    .filter(|q| {
                        q.background == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND))
                    })
                    .collect::<Vec<_>>();
                assert!(!quads.is_empty());
                assert!(
                    quads.iter().all(|q| q.bounds.right() <= end),
                    "{width}: visible glyphs overflow"
                );
            });
        }
        replace(&h, &table, cx);
        let before = cx.update(|window, _| {
            let quads = window
                .painted_quads()
                .into_iter()
                .filter(|q| {
                    q.background == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND))
                })
                .collect::<Vec<_>>();
            let end = gpui_kit::ScaledPixels::from((width + 1.) * window.scale_factor());
            assert!(!quads.is_empty(), "fixture must paint visible table cells");
            assert!(
                quads.iter().all(|q| q.content_mask.bounds.right() <= end),
                "table paints outside its viewport"
            );
            quads.iter().map(|q| q.bounds).collect::<Vec<_>>()
        });
        cx.simulate_mouse_move(
            point(px(width / 2.), px(10.)),
            None,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: point(px(width / 2.), px(10.)),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(-240.), px(0.))),
            modifiers: gpui_kit::Modifiers::default(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        });
        draw(cx);
        let after = cx.update(|window, _| {
            let quads = window
                .painted_quads()
                .into_iter()
                .filter(|q| {
                    q.background == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND))
                })
                .collect::<Vec<_>>();
            let end = gpui_kit::ScaledPixels::from((width + 1.) * window.scale_factor());
            assert!(quads.iter().all(|q| q.content_mask.bounds.right() <= end));
            quads.iter().map(|q| q.bounds).collect::<Vec<_>>()
        });
        assert_ne!(
            after, before,
            "internal table scroll must move actual content: {width}"
        );
        assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), table);
    }
}

#[gpui_kit::test]
fn production_table_last_column_is_reachable_by_horizontal_wheel(cx: &mut TestAppContext) {
    // Only the last column has inline code, giving its real painted chip a
    // distinct surface role without changing the production table renderer.
    let headings = (0..80)
        .map(|index| {
            if index == 79 {
                "`LAST_COLUMN`".to_owned()
            } else {
                format!("field{index}")
            }
        })
        .collect::<Vec<_>>()
        .join("|");
    let source = format!(
        "|{headings}|\n|{}|\n|{}|\n",
        vec!["---"; 80].join("|"),
        vec!["data"; 80].join("|")
    );
    let (harness, cx) = setup(cx, &source, 400.);
    production(&harness, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [360.5, 400., 470.25, 880.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(900.)));
            harness.update(cx, |harness, cx| {
                harness.width = width;
                // A new document identity starts the table at its left edge.
                harness.production_id = format!("last-column-{appearance:?}-{width}");
                cx.notify();
            });
            draw(cx);
            let chip = cx.update(|_, cx| {
                gpui_kit::Background::from(
                    crate::theme::MaterialTokens::current(cx).surface_container_low,
                )
            });
            let visible = |window: &Window| {
                window.painted_quads().into_iter().any(|quad| {
                    quad.background == chip
                        && quad.bounds.size.width > gpui_kit::ScaledPixels::from(0.)
                        && quad.bounds.size.height > gpui_kit::ScaledPixels::from(0.)
                        && quad.bounds.left() >= quad.content_mask.bounds.left()
                        && quad.bounds.right() <= quad.content_mask.bounds.right()
                        && quad.bounds.top() >= quad.content_mask.bounds.top()
                        && quad.bounds.bottom() <= quad.content_mask.bounds.bottom()
                })
            };
            assert!(
                !cx.update(|window, _| visible(window)),
                "{appearance:?}/{width}: the last-column chip starts outside the mask"
            );
            let position = cx.update(|window, _| window.find("document-a").bounds().center());
            cx.simulate_mouse_move(position, None, gpui_kit::Modifiers::default());
            cx.simulate_event(gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..Default::default()
            });
            draw(cx);
            cx.update(|window, _| {
                if !visible(window) {
                    let chips = window
                        .painted_quads()
                        .into_iter()
                        .filter(|quad| quad.background == chip)
                        .map(|quad| (quad.bounds, quad.content_mask.bounds))
                        .collect::<Vec<_>>();
                    eprintln!(
                        "TABLE_LAST_COLUMN appearance={appearance:?} width={width} document={:?} chips={chips:?}",
                        window.find("document-a").bounds()
                    );
                }
            });
            assert!(
                cx.update(|window, _| visible(window)),
                "{appearance:?}/{width}: scrolling to the right must expose the complete last-column chip"
            );
            assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
        }
    }
}

#[gpui_kit::test]
fn production_mixed_table_keeps_its_short_code_column_reachable(cx: &mut TestAppContext) {
    let source = format!(
        "|description|`LAST_COLUMN`|\n|---|---|\n|{}|data|\n",
        "wide prose must wrap inside its column ".repeat(80)
    );
    let (harness, cx) = setup(cx, &source, 400.);
    production(&harness, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [360.5, 400., 470.25, 880.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(900.)));
            harness.update(cx, |harness, cx| {
                harness.width = width;
                harness.production_id = format!("mixed-column-{appearance:?}-{width}");
                cx.notify();
            });
            draw(cx);
            let position = cx.update(|window, _| window.find("document-a").bounds().center());
            cx.simulate_mouse_move(position, None, gpui_kit::Modifiers::default());
            cx.simulate_event(gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..Default::default()
            });
            draw(cx);
            cx.update(|window, cx| {
                let background = gpui_kit::Background::from(
                    crate::theme::MaterialTokens::current(cx).surface_container_low,
                );
                let chips = window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| quad.background == background)
                    .collect::<Vec<_>>();
                assert!(!chips.is_empty(), "the short code column must paint");
                assert!(
                    chips.iter().all(|quad| {
                        quad.bounds.left() >= quad.content_mask.bounds.left()
                            && quad.bounds.right() <= quad.content_mask.bounds.right()
                            && quad.bounds.top() >= quad.content_mask.bounds.top()
                            && quad.bounds.bottom() <= quad.content_mask.bounds.bottom()
                    }),
                    "{appearance:?}/{width}: the wide prose column must leave the code column readable: {chips:?}"
                );
            });
            assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
        }
    }
}

#[gpui_kit::test]
fn production_malformed_unicode_prefixes_copy_and_settle_without_panic(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "before", 400.);
    production(&h, cx);
    for tail in [
        "`",
        "``a`",
        "**unfinished",
        "~~strike",
        "[label](",
        "![image](/",
        "~~~rust\n  未完成\n",
        "````\n```\n",
        "- [",
        "7. [item",
        "中文 👋 `partial",
        "escaped \\*text\\*",
        "<script>中文",
        "$$\n未完成",
        "a | b\n--- | ---\nx |",
    ] {
        let source = format!("before\n\n{tail}");
        replace(&h, &source, cx);
        assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
    }
    let settled = "before\n\n## 中文 **标题**\n\n7. complete `code`\n\n~~~rust\n  done\t\n~~~\n";
    replace(&h, settled, cx);
    assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), settled);
}

#[gpui_kit::test]
fn production_nested_and_quoted_code_keeps_rendered_indentation(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "```rs\n   code\n```", 400.);
    production(&h, cx);
    let line_width = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            window
                .painted_quads()
                .into_iter()
                .filter(|q| {
                    q.background == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND))
                })
                .max_by(|a, b| a.bounds.origin.y.partial_cmp(&b.bounds.origin.y).unwrap())
                .unwrap()
                .bounds
                .size
                .width
        })
    };
    let expected = line_width(cx);
    for source in [
        "7. parent\n\n   ```rs\n      code\n   ```",
        "> ```rs\n>    code\n> ```",
    ] {
        replace(&h, source, cx);
        assert_eq!(
            line_width(cx),
            expected,
            "container syntax must not become code indentation or code glyphs: {source:?}"
        );
    }
}

#[test]
fn inline_and_block_markdown_route_to_rich_output() {
    for source in [
        "plain `inline` code",
        "**bold**",
        "_emphasis_",
        "~~strike~~",
        "[file](docs/README.md)",
        "<https://example.com>",
        "# Heading",
        "12) ordered",
        "> quote",
        "~~~rs\ncode\n~~~",
        "|a|b|\n|-|-|",
        "a | b\n--- | ---\nx | y",
        "Title\n-----",
        "[guide]\n\n[guide]: /tmp/guide.md",
        "<person@example.com>",
        "www.example.com",
        "---",
    ] {
        assert!(has_markdown_structure(source), "{source}");
    }
    assert!(!has_markdown_structure("ordinary 中文 prose"));
}

#[test]
fn link_policy_allows_only_web_and_mail() {
    for target in [
        "https://example.com/a",
        "HTTP://example.com",
        "mailto:person@example.com",
    ] {
        assert_eq!(link_policy(target), LinkPolicy::External, "{target}");
    }
    for target in [
        "docs/README.md",
        "/tmp/a.md",
        "../a",
        "#anchor",
        "file:///tmp/a",
        "javascript:alert(1)",
        "data:text/html,hello",
        "vscode:foo",
        "https:///missing-host",
        "https://example.com\\evil",
        "https://user@example.com",
        " https://example.com",
        "https://example.com\n",
        "mailto:",
    ] {
        assert_eq!(link_policy(target), LinkPolicy::CopyTarget, "{target}");
    }
}

#[gpui_kit::test]
fn nested_extension_registry_and_fragments_are_reused_across_list_items(cx: &mut TestAppContext) {
    // A list long enough that a per-item rebuild would be obvious.
    let source = (0..48)
        .map(|i| format!("- item {i} with **bold** and `code`\n"))
        .collect::<String>();
    let (h, cx) = setup(cx, &source, 400.);
    h.update(cx, |h, cx| {
        h.production_id = "list-reuse-probe".to_owned();
        h.production = true;
        cx.notify();
    });
    draw(cx);
    let owner = "list-reuse-probe";

    let extensions = super::extension_builds_for(owner);
    let fragments = super::fragment_builds_for(owner);
    draw(cx);
    let extension_delta = super::extension_builds_for(owner) - extensions;
    // Two builds per production frame (document registry plus its id-less
    // nested registry), independent of the 48 list items.
    assert!(
        extension_delta <= 12,
        "a stable 48-item list rebuilt {extension_delta} registries in one draw"
    );
    assert_eq!(
        super::fragment_builds_for(owner),
        fragments,
        "a stable list body must reuse cached block fragments"
    );

    // A second stable draw repeats the same bounded work instead of scaling
    // with the document.
    let extensions = super::extension_builds_for(owner);
    draw(cx);
    assert_eq!(
        super::extension_builds_for(owner) - extensions,
        extension_delta
    );
}

/// A table cell wraps its text inside its column instead of letting the cell grow
/// to its single-line content width. gpui-base floors a wrapping column at
/// `clamp(cell_max_content / 2, 160, 480)`, so a cell whose text is far wider than
/// that has to break across lines. The table still scrolls when the floored
/// columns together exceed the frame, which the existing scroll test pins.
/// A table cell wraps its text inside its column instead of letting the cell grow
/// to its single-line content width. gpui-base floors a wrapping column at
/// `clamp(cell_max_content / 2, 160, 480)`, so a cell whose text is far wider than
/// that has to break across lines. The table still scrolls when the floored
/// columns together exceed the frame, which the scroll test pins.
#[gpui_kit::test]
fn table_cells_wrap_inside_their_column(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "initial", 400.);
    production(&h, cx);
    let prose = "a sentence with spaces that should wrap inside a column ".repeat(4);
    let table = format!("| 目录 | 角色 | 说明 |\n|---|---|---|\n| mr/ | {prose} | short |\n");
    replace(&h, &table, cx);
    cx.update(|window, _| {
        // 480 is the renderer's per-column wrap cap; 16 is the cell padding.
        let cap = gpui_kit::ScaledPixels::from((480. + 16.) * window.scale_factor());
        let cells = window
            .painted_quads()
            .into_iter()
            .filter(|q| q.background == gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND)))
            .collect::<Vec<_>>();
        assert!(!cells.is_empty(), "the fixture must paint table cells");
        for cell in &cells {
            assert!(
                cell.bounds.size.width <= cap,
                "a table cell kept its single-line width instead of wrapping: {:?} > {cap:?}",
                cell.bounds.size.width
            );
        }
    });
}

#[gpui_kit::test]
fn ansi_markdown_entry_uses_safe_literal_leaf_and_source_copy(cx: &mut TestAppContext) {
    let source = "\x1b[31m**ERROR** [31m 中文\x1b[0m";
    let (host, cx) = setup(cx, source, 400.);
    production(&host, cx);
    let bounds = cx.update(|window, _| window.find("document-a").bounds());
    let from = point(bounds.left() + px(1.), bounds.top() + px(1.));
    let to = point(bounds.right() - px(1.), bounds.bottom() - px(1.));
    cx.simulate_mouse_down(
        from,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        to,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        to,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        "**ERROR** [31m 中文"
    );
    assert_eq!(copy_production_at(from, cx), source);
    // A revision removing real controls returns to the existing rich renderer,
    // not a permanently flattened literal document.
    replace(&host, "**bold** and `code`", cx);
    assert_eq!(copy_production_at(from, cx), "**bold** and `code`");
}
