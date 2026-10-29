use std::{cell::RefCell, collections::BTreeMap, ops::Range, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, Context, Entity, EntityId, Focusable as _,
    InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels,
    Point, Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, TextLayout,
    VisualTestContext, Window,
    base::{SelectionFormat, TextView, TextViewState},
    component::{
        StyledExt as _,
        input::{Textarea, TextareaState},
    },
    div, point, px, size,
    test::TestWindowExt as _,
};

use super::{LiteralBlock, ReferenceTargets, SelectionState};

const BACKGROUND: u32 = 0x20f0b0;
#[derive(Clone)]
struct Painted {
    state: Entity<SelectionState>,
    block: LiteralBlock,
    layout: TextLayout,
    bounds: Bounds<Pixels>,
}
thread_local! {
    static PAINTED: RefCell<BTreeMap<EntityId, Painted>> = RefCell::default();
}
pub(super) fn record(
    state: Entity<SelectionState>,
    block: LiteralBlock,
    layout: TextLayout,
    bounds: Bounds<Pixels>,
) {
    PAINTED.with_borrow_mut(|painted| {
        painted.insert(
            state.entity_id(),
            Painted {
                state,
                block,
                layout,
                bounds,
            },
        );
    });
}

struct Fixture {
    source: String,
    state: Entity<TextViewState>,
    production: bool,
    plain: bool,
    repeat: bool,
    second_source: Option<String>,
    width: f32,
    references: ReferenceTargets,
    composer: Option<Entity<TextareaState>>,
}
impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        let view = if self.production {
            super::super::render("literal-document", &self.source, &tokens, mono.clone())
                .into_any_element()
        } else {
            super::super::rich_text(
                TextView::new(&self.state),
                &tokens,
                mono.clone(),
                super::super::definitions(&self.source),
            )
            .markdown_extensions(super::super::configured_extensions_with_reference_targets(
                None,
                &tokens,
                mono.clone(),
                super::super::definitions(&self.source),
                false,
                self.references.clone(),
            ))
            .selection_format(if self.plain {
                SelectionFormat::Plain
            } else {
                SelectionFormat::Source
            })
            .into_any_element()
        };
        div()
            .id("literal-fixture")
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .text_bg(gpui_kit::rgb(BACKGROUND))
            .child(
                div()
                    .id("literal-first")
                    .w_full()
                    .min_w_0()
                    .capture_action(super::super::copy_selection)
                    .child(view),
            )
            .children(self.repeat.then(|| {
                div()
                    .id("literal-second")
                    .w_full()
                    .min_w_0()
                    .child(super::super::render(
                        "literal-document",
                        self.second_source.as_deref().unwrap_or(&self.source),
                        &tokens,
                        mono,
                    ))
            }))
            .children(self.composer.as_ref().map(|composer| {
                div()
                    .id("literal-composer")
                    .test_support()
                    .w_full()
                    .h(px(80.))
                    .child(Textarea::new(composer).h(px(80.)))
            }))
    }
}
fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    production: bool,
) -> (Entity<Fixture>, &'a mut VisualTestContext) {
    setup_with_reference_targets(cx, source, production, ReferenceTargets::default())
}

fn setup_with_reference_targets<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    production: bool,
    references: ReferenceTargets,
) -> (Entity<Fixture>, &'a mut VisualTestContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source = source.to_owned();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let fixture = cx.new(|cx| Fixture {
            state: cx.new(|cx| TextViewState::markdown(&source, cx)),
            source,
            production,
            plain: false,
            repeat: false,
            second_source: None,
            width: 400.,
            references,
            composer: None,
        });
        *capture.borrow_mut() = Some(fixture.clone());
        gpui_kit::component::Root::new(fixture, window, cx)
    });
    let fixture = captured.borrow_mut().take().unwrap();
    draw(cx);
    (fixture, cx)
}
fn draw(cx: &mut VisualTestContext) {
    PAINTED.with_borrow_mut(BTreeMap::clear);
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn painted(source: &str) -> Vec<Painted> {
    PAINTED.with_borrow(|painted| {
        painted
            .values()
            .filter(|p| p.block.source == source)
            .cloned()
            .collect()
    })
}
fn replace(fixture: &Entity<Fixture>, source: &str, cx: &mut VisualTestContext) {
    fixture.update(cx, |fixture, cx| {
        fixture.source = source.to_owned();
        fixture
            .state
            .update(cx, |state, cx| state.set_text(source, cx));
        cx.notify();
    });
    draw(cx);
}
fn clipboard(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    })
}
fn copy_all(fixture: &Entity<Fixture>, cx: &mut VisualTestContext) -> String {
    let state = fixture.read_with(cx, |fixture, _| fixture.state.clone());
    cx.update(|window, cx| {
        state.read(cx).focus_handle().clone().focus(window, cx);
        cx.write_to_clipboard(ClipboardItem::new_string("unset".to_owned()));
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    clipboard(cx)
}
fn drag(start: Point<Pixels>, end: Point<Pixels>, cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        gpui_kit::base::TextSelection::clear(window, cx);
        cx.write_to_clipboard(ClipboardItem::new_string("unset".to_owned()));
    });
    draw(cx);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    draw(cx);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    draw(cx);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    clipboard(cx)
}
fn copy_range(painted: &Painted, range: Range<usize>, cx: &mut VisualTestContext) -> String {
    let y = point(px(0.), painted.layout.line_height() / 2.);
    let start = painted.layout.position_for_index(range.start).unwrap() + y;
    let end = painted.layout.position_for_index(range.end).unwrap() + y;
    drag(start, end, cx)
}
fn click(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    draw(cx);
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    draw(cx);
}
fn range(text: &str, needle: &str) -> Range<usize> {
    let start = text.find(needle).unwrap();
    start..start + needle.len()
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_mixed_code_bracket(cx: &mut TestAppContext) {
    let block = "prefix [`a]b`][r] <b>raw</b> suffix";
    let source = format!("{block}\n\n[r]: https://reference.example");
    let (fixture, cx) = setup_with_reference_targets(
        cx,
        &source,
        false,
        ReferenceTargets::from_definitions(super::super::definitions(&source)),
    );
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted(block).pop().expect("mixed flow must paint");
        assert_eq!(observed.layout.text(), "prefix a]b <b>raw</b> suffix");
        let position = observed.layout.position_for_index(8).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        click(position, cx);
        assert_eq!(
            cx.opened_url(),
            Some("https://reference.example".to_owned())
        );
        assert_eq!(copy_range(&observed, 8..9, cx), "]");
        assert_eq!(
            copy_range(&observed, 7..10, cx),
            if plain { "a]b" } else { "[`a]b`][r]" }
        );
        assert_eq!(
            copy_all(&fixture, cx),
            if plain {
                "prefix a]b <b>raw</b> suffix\n"
            } else {
                &source
            }
        );
    }
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_mixed_nested_direct_link(cx: &mut TestAppContext) {
    let block = "[outer [inner](https://inner.example)][o] <b>raw</b>";
    let source = format!("{block}\n\n[o]: https://outer.example");
    let (fixture, cx) = setup_with_reference_targets(
        cx,
        &source,
        false,
        ReferenceTargets::from_definitions(super::super::definitions(&source)),
    );
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted(block).pop().expect("mixed flow must paint");
        assert_eq!(observed.layout.text(), "[outer inner]o <b>raw</b>");
        let position = observed.layout.position_for_index(9).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        click(position, cx);
        assert_eq!(cx.opened_url(), Some("https://inner.example".to_owned()));
        assert_eq!(copy_range(&observed, 8..10, cx), "nn");
        assert_eq!(
            copy_all(&fixture, cx),
            if plain {
                "[outer inner]o <b>raw</b>\n"
            } else {
                &source
            }
        );
    }
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_mixed_nested_reference_link(cx: &mut TestAppContext) {
    let block = "[outer [inner][i]][o] <b>raw</b>";
    let source = format!("{block}\n\n[i]: https://inner.example\n[o]: https://outer.example");
    let (fixture, cx) = setup_with_reference_targets(
        cx,
        &source,
        false,
        ReferenceTargets::from_definitions(super::super::definitions(&source)),
    );
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted(block).pop().expect("mixed flow must paint");
        assert_eq!(observed.layout.text(), "[outer inner]o <b>raw</b>");
        let position = observed.layout.position_for_index(9).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        click(position, cx);
        assert_eq!(cx.opened_url(), Some("https://inner.example".to_owned()));
        assert_eq!(copy_range(&observed, 8..10, cx), "nn");
        assert_eq!(
            copy_range(&observed, 7..12, cx),
            if plain { "inner" } else { "[inner][i]" }
        );
        assert_eq!(
            copy_all(&fixture, cx),
            if plain {
                "[outer inner]o <b>raw</b>\n"
            } else {
                &source
            }
        );
    }
}

#[gpui_kit::test]
fn selected_inline_code_stays_visible_in_literal_paragraphs_and_headings(cx: &mut TestAppContext) {
    let source = "prefix `code` <b>raw</b> suffix";
    let (fixture, cx) = setup(cx, source, true);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for source in [source, "## prefix `code` <b>raw</b> suffix"] {
            replace(&fixture, source, cx);
            let observed = painted(source).pop().expect("mapped literal flow");
            let code = range(&observed.layout.text(), "code");
            assert_eq!(copy_range(&observed, code.clone(), cx), "`code`");
            cx.update(|window, cx| {
                super::super::selection_tests::assert_code_selection_visible(
                    &observed.layout,
                    code,
                    window,
                    cx,
                )
            });
        }
    }
}

#[gpui_kit::test]
fn literal_flow_keeps_glyphs_styles_links_and_exact_range_copy(cx: &mut TestAppContext) {
    let source = "normal **strong** *emphasis* `code` [web](https://literal.example) <b>raw</b> and <em>中文</em> \\*escaped\\* &amp; end";
    let (fixture, cx) = setup(cx, source, true);
    let observed = painted(source)
        .pop()
        .expect("production literal flow must paint");
    assert_eq!(
        observed.layout.text(),
        "normal strong emphasis code web <b>raw</b> and <em>中文</em> *escaped* & end"
    );
    // TestPlatform maps all font requests to FontId(0). Inspect the actual
    // prepared marks and painted code background rather than infer native
    // font differences from that placeholder font.
    let marks = |needle: &str| {
        let selected = range(&observed.layout.text(), needle);
        observed
            .block
            .runs
            .iter()
            .find(|run| run.display.start <= selected.start && selected.end <= run.display.end)
            .unwrap()
            .marks
            .clone()
    };
    assert!(marks("strong").strong);
    assert!(marks("emphasis").emphasis);
    assert!(marks("code").code);
    assert!(!marks("raw").strong, "literal HTML must not apply bold");
    cx.update(|window, cx| {
        let code_color = crate::theme::MaterialTokens::current(cx).surface_container_low;
        assert!(
            window
                .painted_quads()
                .iter()
                .any(|quad| quad.background == gpui_kit::Background::from(code_color))
        );
    });
    for needle in [
        "<b>raw</b>",
        "<em>中文</em>",
        "b>ra",
        "*escaped*",
        "&",
        "strong",
        "code",
    ] {
        let selected = range(&observed.layout.text(), needle);
        let expected = match needle {
            "*escaped*" => "\\*escaped\\*",
            "&" => "&amp;",
            "strong" => "**strong**",
            "code" => "`code`",
            _ => needle,
        };
        assert_eq!(
            copy_range(&observed, selected, cx),
            expected,
            "range {needle:?}"
        );
    }
    let web = range(&observed.layout.text(), "web");
    let position = observed.layout.position_for_index(web.start + 1).unwrap()
        + point(px(1.), observed.layout.line_height() / 2.);
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://literal.example".to_owned()));
    assert_eq!(
        copy_range(&observed, web, cx),
        "[web](https://literal.example)"
    );
    // Ordinary sibling syntax remains owned by Base, outside the special flow.
    replace(
        &fixture,
        "ordinary **strong** `code` [web](https://sibling.example)",
        cx,
    );
    assert!(PAINTED.with_borrow(|p| p.is_empty()));
    assert_eq!(clipboard(cx), "[web](https://literal.example)");
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_mixed_unclosed_candidates(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, "before", false);
    for (prefix, suffix) in [
        ("prefix [unclosed ".to_owned(), " suffix <b>raw</b>"),
        ("prefix [bad][unclosed ".to_owned(), " suffix <b>raw</b>"),
        ("prefix [bad][outer ".to_owned(), "] suffix <b>raw</b>"),
        (
            format!("prefix {}unclosed ", "[".repeat(128)),
            " suffix <b>raw</b>",
        ),
    ] {
        let block = format!("{prefix}[inner][i]{suffix}");
        let source = format!("{block}\n\n[i]: https://inner.example");
        let text = format!("{prefix}inner{suffix}");
        fixture.update(cx, |fixture, _| {
            fixture.references =
                ReferenceTargets::from_definitions(super::super::definitions(&source));
        });
        replace(&fixture, &source, cx);
        for plain in [false, true] {
            fixture.update(cx, |fixture, cx| {
                fixture.plain = plain;
                cx.notify();
            });
            draw(cx);
            let observed = painted(&block).pop().expect("mixed flow must paint");
            assert_eq!(observed.layout.text(), text);
            let start = prefix.len();
            let position = observed.layout.position_for_index(start + 1).unwrap()
                + point(px(0.), observed.layout.line_height() / 2.);
            cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
            click(position, cx);
            assert_eq!(cx.opened_url(), Some("https://inner.example".to_owned()));
            assert_eq!(copy_range(&observed, start + 1..start + 3, cx), "nn");
            assert_eq!(
                copy_range(&observed, start..start + 5, cx),
                if plain { "inner" } else { "[inner][i]" }
            );
            assert_eq!(
                copy_all(&fixture, cx),
                if plain {
                    format!("{text}\n")
                } else {
                    source.clone()
                }
            );
            eprintln!(
                "mixed unclosed candidate public path plain={plain}: {source:?}; bounds={:?}",
                observed.bounds
            );
        }
    }
}

#[gpui_kit::test]
fn literal_plain_copy_retains_all_recognized_tags_and_surrounding_markdown(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = setup(cx, "initial", false);
    for tag in [
        "b", "strong", "i", "em", "u", "s", "del", "strike", "code", "a", "br", "span",
    ] {
        let source = format!(
            "**outside** <{tag} data-x=\"*raw*\">中文</{tag}> *tail* `code` [web](https://plain.example)"
        );
        replace(&fixture, &source, cx);
        fixture.update(cx, |fixture, cx| {
            fixture.plain = false;
            cx.notify();
        });
        draw(cx);
        assert_eq!(copy_all(&fixture, cx), source);
        fixture.update(cx, |fixture, cx| {
            fixture.plain = true;
            cx.notify();
        });
        draw(cx);
        assert_eq!(
            copy_all(&fixture, cx),
            format!("outside <{tag} data-x=\"*raw*\">中文</{tag}> tail code web\n")
        );
        let observed = painted(&source).pop().unwrap();
        assert_eq!(
            observed.layout.text(),
            format!("outside <{tag} data-x=\"*raw*\">中文</{tag}> tail code web")
        );
    }
}

#[gpui_kit::test]
fn incomplete_updates_crlf_unicode_and_independent_mounts_keep_selection(cx: &mut TestAppContext) {
    let source = "中文 👋 **strong** <b>raw</b>\r\nnext &amp; ` c `";
    let (fixture, cx) = setup(cx, source, true);
    fixture.update(cx, |fixture, cx| {
        fixture.repeat = true;
        cx.notify();
    });
    draw(cx);
    let pair = painted(source);
    assert_eq!(pair.len(), 2);
    assert_ne!(pair[0].state.entity_id(), pair[1].state.entity_id());
    for observed in &pair {
        assert_eq!(
            copy_range(observed, range(&observed.layout.text(), "<b>raw</b>"), cx),
            "<b>raw</b>"
        );
        let from = range(&observed.layout.text(), "raw").start;
        let to = range(&observed.layout.text(), "next").end;
        assert_eq!(copy_range(observed, from..to, cx), "raw</b>\r\nnext");
    }
    fixture.update(cx, |fixture, cx| {
        fixture.repeat = false;
        cx.notify();
    });
    draw(cx);
    let identity = painted(source).pop().unwrap().state.entity_id();
    for source in [
        "prefix <b",
        "prefix <b>",
        "prefix <b>中文",
        "prefix <b>中文</",
        "prefix <b>中文</b>",
        "prefix <b>中文</b> **tail**",
        "before\n\n<script>中文",
    ] {
        replace(&fixture, source, cx);
        if let Some(observed) = painted(source).pop() {
            assert_eq!(observed.layout.text(), source.replace("**tail**", "tail"));
            assert_eq!(observed.state.entity_id(), identity, "{source}");
            let literal = if source == "prefix <b" { "<b" } else { "<b>" };
            let selected = range(&observed.layout.text(), literal);
            assert_eq!(copy_range(&observed, selected, cx), literal);
        }
        click(point(px(5.), px(10.)), cx);
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(clipboard(cx), source);
    }
}

#[gpui_kit::test]
fn literal_heading_list_and_wrapped_text_preserve_source_when_resized(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, "initial", true);
    for width in [400., 1200.] {
        cx.simulate_resize(size(px(width), px(2000.)));
        fixture.update(cx, |fixture, cx| {
            fixture.width = width;
            cx.notify();
        });
        for source in [
            "## **heading** <b>raw</b> [web](https://heading.example)".to_owned(),
            "7. **list** <b>raw</b>\n8. *tail* <i>italic</i>".to_owned(),
            format!("**outside** <b>{}</b> *tail* `code`", "长text".repeat(150)),
        ] {
            replace(&fixture, &source, cx);
            let observed = PAINTED.with_borrow(|p| p.values().cloned().collect::<Vec<_>>());
            assert!(!observed.is_empty(), "{source}");
            for flow in observed {
                assert!(flow.bounds.size.width <= px(width + 1.));
                assert!(flow.bounds.size.height > px(0.));
                assert!(flow.layout.text().contains('<'));
            }
            cx.update(|window, _| {
                let quads = window
                    .painted_quads()
                    .into_iter()
                    .filter(|q| {
                        q.background == gpui_kit::Background::from(gpui_kit::rgb(BACKGROUND))
                    })
                    .collect::<Vec<_>>();
                assert!(!quads.is_empty());
                let end = gpui_kit::ScaledPixels::from((width + 1.) * window.scale_factor());
                assert!(
                    quads.iter().all(|q| q.bounds.right() <= end),
                    "{width}: visible literal text must stay inside its row"
                );
            });
            click(point(px(5.), px(10.)), cx);
            cx.simulate_keystrokes("cmd-a");
            draw(cx);
            cx.simulate_keystrokes("cmd-c");
            assert_eq!(clipboard(cx), source);
        }
    }
}

#[gpui_kit::test]
fn literal_source_drag_across_sibling_blocks_keeps_original_source(cx: &mut TestAppContext) {
    let source =
        "before **strong**\n\ninline <b>raw</b>\n\n7. first <i>tag</i>\n8. second\n\nafter";
    let (fixture, cx) = setup(cx, source, true);
    let source_end = cx.update(|window, _| {
        window
            .painted_quads()
            .into_iter()
            .filter(|q| q.background == gpui_kit::Background::from(gpui_kit::rgb(BACKGROUND)))
            .map(|q| q.bounds.bottom())
            .max()
            .unwrap()
    });
    let scale = cx.update(|window, _| window.scale_factor());
    let end_y = source_end.0 / scale - 6.;
    assert_eq!(
        drag(point(px(0.), px(6.)), point(px(399.), px(end_y)), cx),
        source
    );
    // Clicking a nested child still selects the original complete document.
    let child = painted("inline <b>raw</b>").pop().unwrap();
    click(child.bounds.origin + point(px(5.), px(6.)), cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), source);
    assert_eq!(
        fixture.read_with(cx, |fixture, _| fixture.source.clone()),
        source
    );
}

#[gpui_kit::test]
fn literal_managed_append_keeps_identity_plain_and_source_copy(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, "prefix <b", false);
    let document = fixture.read_with(cx, |fixture, _| fixture.state.entity_id());
    let flow = painted("prefix <b").pop().unwrap().state.entity_id();
    for tail in [">", "中文", "</", "b>", " **tail**\r\nnext"] {
        fixture.update(cx, |fixture, cx| {
            fixture.source.push_str(tail);
            fixture
                .state
                .update(cx, |state, cx| state.push_str(tail, cx));
            cx.notify();
        });
        draw(cx);
        let source = fixture.read_with(cx, |fixture, _| fixture.source.clone());
        assert_eq!(
            fixture.read_with(cx, |fixture, _| fixture.state.entity_id()),
            document
        );
        let observed = painted(&source).pop().unwrap();
        assert_eq!(observed.state.entity_id(), flow);
        assert_eq!(copy_all(&fixture, cx), source);
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), "<b>"), cx),
            "<b>"
        );
    }
    fixture.update(cx, |fixture, cx| {
        fixture.plain = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy_all(&fixture, cx), "prefix <b>中文</b> tail next\n");
}

#[gpui_kit::test]
fn literal_plain_range_copy_matches_the_managed_selection_format(cx: &mut TestAppContext) {
    let source = "prefix **strong** <b>raw</b> tail";
    let (fixture, cx) = setup(cx, source, false);
    fixture.update(cx, |fixture, cx| {
        fixture.plain = true;
        cx.notify();
    });
    draw(cx);
    let observed = painted(source).pop().unwrap();
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "strong"), cx),
        "strong"
    );
}

#[gpui_kit::test]
fn literal_link_policy_uses_painted_fallback_and_copy_control(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let target = "javascript:alert(1)";
    let source = format!("[local]({target}) <b>raw</b>");
    let (_, cx) = setup(cx, &source, true);
    let observed = painted(&source).pop().unwrap();
    let position = observed.layout.position_for_index(1).unwrap()
        + point(px(1.), observed.layout.line_height() / 2.);
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::default());
    draw(cx);
    assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
    let button = cx.update(|window, _| {
        assert_eq!(window.find("markdown-link-target").label(), Some(target));
        let bounds = window.find("markdown-copy-target").bounds();
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
        bounds.center()
    });
    click(button, cx);
    assert_eq!(clipboard(cx), target);
    assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
}

#[gpui_kit::test]
fn literal_crlf_code_and_nested_styles_use_original_leaf_ranges(cx: &mut TestAppContext) {
    let source = "***nested*** ~~strike~~ <b>raw</b> `\r\n中文\r\n` &NotEqualTilde; &#x1F44B;";
    let (fixture, cx) = setup(cx, source, false);
    assert_eq!(copy_all(&fixture, cx), source);
    let observed = painted(source)
        .pop()
        .expect("valid CRLF code must keep HTML fallback active");
    assert_eq!(
        observed.layout.text(),
        "nested strike <b>raw</b> \r\n中文\r\n ≂̸ 👋"
    );
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "中文"), cx),
        "中文"
    );
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "≂̸"), cx),
        "&NotEqualTilde;"
    );
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "👋"), cx),
        "&#x1F44B;"
    );
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "nested"), cx),
        "***nested***"
    );
    fixture.update(cx, |fixture, cx| {
        fixture.plain = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        copy_all(&fixture, cx),
        "nested strike <b>raw</b> \r\n中文\r\n ≂̸ 👋\n"
    );
}

#[gpui_kit::test]
fn reference_lookup_beside_literal_html_activates_and_copies_original_ranges(
    cx: &mut TestAppContext,
) {
    use std::sync::{Arc, Mutex};

    use gpui_kit::base::markdown_ast::Node;

    let first = "prefix [**reference**][r] <b>raw</b> tail\n\n[r]: https://html-reference.example/original \"Original\"";
    let ast = ::markdown::to_mdast(first, &::markdown::ParseOptions::gfm()).unwrap();
    let definition = ast
        .children()
        .unwrap()
        .iter()
        .find_map(|node| match node {
            Node::Definition(definition) => Some(definition.clone()),
            _ => None,
        })
        .unwrap();
    // This fixture supplies one maintained typed Definition to the lookup.
    // Integration supplies DocumentDefinitions::target; the HTML adapter
    // performs no normalization or definition parsing.
    let target = Arc::new(Mutex::new(definition));
    let store = target.clone();
    let references = ReferenceTargets::new(move |identifier| {
        let definition = store.lock().ok()?;
        (identifier == definition.identifier).then(|| definition.url.clone().into())
    });
    let (fixture, cx) = setup_with_reference_targets(cx, first, false, references);
    for body in [
        "prefix [**reference**][r] <b>raw</b> tail",
        "## prefix [**reference**][r] <b>raw</b> tail",
        "7. prefix [**reference**][r] <b>raw</b> tail",
    ] {
        let source = format!("{body}\n\n[r]: https://html-reference.example/original \"Original\"");
        replace(&fixture, &source, cx);
        assert_eq!(copy_all(&fixture, cx), source);
        let observed = PAINTED
            .with_borrow(|painted| {
                painted
                    .values()
                    .find(|p| p.layout.text().contains("reference <b>raw</b>"))
                    .cloned()
            })
            .unwrap();
        let selected = range(&observed.layout.text(), "reference");
        let position = observed
            .layout
            .position_for_index(selected.start + 1)
            .unwrap()
            + point(px(1.), observed.layout.line_height() / 2.);
        cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
        click(position, cx);
        assert_eq!(
            cx.opened_url(),
            Some("https://html-reference.example/original".to_owned()),
            "{body}"
        );
        cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
        assert_eq!(
            copy_range(&observed, selected, cx),
            "[**reference**][r]",
            "{body}"
        );
        assert_eq!(
            cx.opened_url(),
            Some("https://sentinel.invalid".to_owned()),
            "drag must not activate reference"
        );
        let span = range(&observed.layout.text(), "reference <b>raw</b>");
        assert_eq!(
            copy_range(&observed, span, cx),
            "[**reference**][r] <b>raw</b>",
            "{body}"
        );
    }
    // Change the shared target after mouse-down has painted. Mouse-up must
    // resolve the current document target rather than a painted URL snapshot.
    let observed = PAINTED
        .with_borrow(|painted| painted.values().next().cloned())
        .unwrap();
    let identity = observed.state.entity_id();
    let selected = range(&observed.layout.text(), "reference");
    let position = observed
        .layout
        .position_for_index(selected.start + 1)
        .unwrap()
        + point(px(1.), observed.layout.line_height() / 2.);
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    draw(cx);
    target.lock().unwrap().url = "https://html-reference.example/current".to_owned();
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://html-reference.example/current".to_owned())
    );
    draw(cx);
    let observed = PAINTED
        .with_borrow(|painted| painted.values().next().cloned())
        .unwrap();
    assert_eq!(observed.state.entity_id(), identity);
    assert_eq!(copy_range(&observed, selected, cx), "[**reference**][r]");
}

#[gpui_kit::test]
fn shared_document_definitions_activate_html_references_on_production_input(
    cx: &mut TestAppContext,
) {
    let first = "prefix [**reference** `code`][r] <b>raw</b> tail\r\n\r\n[r]: https://shared-html.example/original \"Original\"\r\n[r]: https://shared-html.example/ignored \"Ignored\"\r\n";
    let (fixture, cx) = setup(cx, first, true);
    let bodies = [
        "prefix [**reference** `code`][r] <b>raw</b> tail",
        "## prefix [**reference** `code`][r] <b>raw</b> tail",
        "7. prefix [**reference** `code`][r] <b>raw</b> tail",
    ];
    for body in bodies {
        let source = format!(
            "{body}\r\n\r\n[r]: https://shared-html.example/original \"Original\"\r\n[r]: https://shared-html.example/ignored \"Ignored\"\r\n"
        );
        replace(&fixture, &source, cx);
        let observed = PAINTED
            .with_borrow(|painted| {
                painted
                    .values()
                    .find(|p| p.layout.text().contains("reference code <b>raw</b>"))
                    .cloned()
            })
            .unwrap();
        let selected = range(&observed.layout.text(), "reference code");
        let position = observed
            .layout
            .position_for_index(selected.start + 1)
            .unwrap()
            + point(px(1.), observed.layout.line_height() / 2.);
        cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
        click(position, cx);
        assert_eq!(
            cx.opened_url(),
            Some("https://shared-html.example/original".to_owned()),
            "{body}"
        );
        cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
        assert_eq!(
            copy_range(&observed, selected, cx),
            "[**reference** `code`][r]",
            "{body}"
        );
        assert_eq!(
            cx.opened_url(),
            Some("https://sentinel.invalid".to_owned()),
            "drag must not navigate"
        );
        let span = range(&observed.layout.text(), "reference code <b>raw</b>");
        assert_eq!(
            copy_range(&observed, span, cx),
            "[**reference** `code`][r] <b>raw</b>",
            "{body}"
        );
        // Select All starts through the painted production flow, not the
        // fixture's separate managed-state focus handle.
        click(observed.bounds.origin + point(px(1.), px(6.)), cx);
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(clipboard(cx), source);
        let definitions = super::super::definitions(&source);
        let definitions = definitions.lock().unwrap();
        assert_eq!(
            definitions.target("r").unwrap().title.as_deref(),
            Some("Original")
        );
    }
    let observed = PAINTED
        .with_borrow(|painted| painted.values().next().cloned())
        .unwrap();
    let identity = observed.state.entity_id();
    let updated = "7. prefix [**reference** `code`][r] <b>raw</b> tail\r\n\r\n[r]: https://shared-html.example/current \"Current\"\r\n";
    replace(&fixture, updated, cx);
    let observed = PAINTED
        .with_borrow(|painted| painted.values().next().cloned())
        .unwrap();
    assert_eq!(observed.state.entity_id(), identity);
    let selected = range(&observed.layout.text(), "reference code");
    let position = observed
        .layout
        .position_for_index(selected.start + 1)
        .unwrap()
        + point(px(1.), observed.layout.line_height() / 2.);
    click(position, cx);
    assert_eq!(
        cx.opened_url(),
        Some("https://shared-html.example/current".to_owned())
    );
    assert_eq!(
        copy_range(&observed, selected, cx),
        "[**reference** `code`][r]"
    );
    click(observed.bounds.origin + point(px(1.), px(6.)), cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), updated);
}

#[gpui_kit::test]
fn consolidated_source_replacement_retires_only_its_selection_lease(cx: &mut TestAppContext) {
    let source = "prefix <b>old selected</b> tail";
    let other = "independent <i>keep selection</i>";
    let (fixture, cx) = setup(cx, source, true);
    fixture.update(cx, |fixture, cx| {
        fixture.repeat = true;
        fixture.second_source = Some(other.to_owned());
        cx.notify();
    });
    draw(cx);
    let observed = painted(source).pop().unwrap();
    let identity = observed.state.entity_id();
    assert_eq!(
        copy_range(
            &observed,
            range(&observed.layout.text(), "old selected"),
            cx
        ),
        "old selected"
    );
    replace(
        &fixture,
        "prefix <b>unrelated replacement bytes</b> tail",
        cx,
    );
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_owned())));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        clipboard(cx),
        "sentinel",
        "old drag must not address replacement bytes"
    );
    let updated = painted("prefix <b>unrelated replacement bytes</b> tail")
        .pop()
        .unwrap();
    assert_eq!(updated.state.entity_id(), identity);
    assert_eq!(
        copy_range(&updated, range(&updated.layout.text(), "replacement"), cx),
        "replacement"
    );
    let other = painted(other).pop().unwrap();
    assert_eq!(
        copy_range(&other, range(&other.layout.text(), "keep selection"), cx),
        "keep selection"
    );
    let other_handle = other
        .state
        .read_with(cx, |state, _| state.handle.entity_id());
    replace(&fixture, "prefix <b>another changed block</b> tail", cx);
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_owned())));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        clipboard(cx),
        "keep selection",
        "another mount's drag must survive"
    );
    assert_eq!(
        painted("independent <i>keep selection</i>")
            .pop()
            .unwrap()
            .state
            .read_with(cx, |state, _| state.handle.entity_id()),
        other_handle
    );
}

#[gpui_kit::test]
fn consolidated_child_drag_then_select_all_uses_document_source_and_plain(cx: &mut TestAppContext) {
    let source = "before **strong**\r\n\r\ninline <b>raw</b> [reference][r]\r\n\r\nafter *tail*\r\n\r\n[r]: https://definition.example \"Title\"\r\n";
    let (fixture, cx) = setup(cx, source, false);
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted("inline <b>raw</b> [reference][r]").pop().unwrap();
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), "raw"), cx),
            "raw"
        );
        let focus = cx.update(|window, cx| window.focused(cx).unwrap());
        assert_eq!(
            focus,
            observed.state.read_with(cx, |state, _| state.focus.clone())
        );
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            clipboard(cx),
            if plain {
                "before strong\ninline <b>raw</b> reference\nafter tail\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn consolidated_multiline_code_in_html_containers_keeps_semantics_and_source(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = setup(cx, "initial", true);
    for source in [
        "**before** <b>raw</b> `first\nsecond` *tail*",
        "**before** <b>raw</b> `` first\r\n中文 &amp; \\x\r\nsecond `` ~~tail~~",
        "> **before** <b>raw</b> `first\n> second` *tail*",
        "> **before** <b>raw</b> `first\r\n> 中文\r\n> second` *tail*",
    ] {
        replace(&fixture, source, cx);
        let observed = PAINTED
            .with_borrow(|painted| {
                painted
                    .values()
                    .find(|p| p.layout.text().contains("<b>raw</b>"))
                    .cloned()
            })
            .unwrap_or_else(|| panic!("HTML adapter must claim multiline inline code: {source:?}"));
        assert!(observed.block.runs.iter().any(|run| run.marks.code));
        assert!(observed.block.runs.iter().any(|run| run.marks.strong));
        let code = observed
            .block
            .runs
            .iter()
            .find(|run| run.marks.code)
            .unwrap()
            .display
            .clone();
        let expected_code = if source.contains("&amp;") {
            "first\r\n中文 &amp; \\x\r\nsecond"
        } else if source.contains("中文") {
            "first\r\n中文\r\nsecond"
        } else {
            "first\nsecond"
        };
        assert_eq!(
            observed.layout.text().get(code.clone()),
            Some(expected_code)
        );
        let original_code = &source[source.find('`').unwrap()..=source.rfind('`').unwrap()];
        assert_eq!(copy_range(&observed, code, cx), original_code);
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), "first"), cx),
            "first"
        );
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), "second"), cx),
            "second"
        );
        click(observed.bounds.origin + point(px(1.), px(6.)), cx);
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(clipboard(cx), source);
    }
}

#[test]
fn inline_code_mapping_uses_maintained_container_value() {
    let source = "> **before** <b>raw</b> `first\r\n> 中文\r\n> second` *tail*";
    let root = ::markdown::to_mdast(source, &::markdown::ParseOptions::gfm()).unwrap();
    let paragraph = &root.children().unwrap()[0].children().unwrap()[0];
    let mut projection = super::Projection {
        source,
        origin: paragraph.position().unwrap().start.offset,
        text: String::new(),
        pieces: Vec::new(),
        syntax: Vec::new(),
        runs: Vec::new(),
        references: Vec::new(),
    };
    for node in paragraph.children().unwrap() {
        assert!(
            projection.node(node, &super::Marks::default()).is_some(),
            "mapping node {node:?}"
        );
    }
    assert_eq!(
        projection.text,
        "before <b>raw</b> first\r\n中文\r\nsecond tail"
    );
}

#[gpui_kit::test]
fn consolidated_select_all_isolates_other_mount_and_composer_focus(cx: &mut TestAppContext) {
    let source = "before **one**\n\ninline <b>raw</b>\n\nafter";
    let other = "other **document**\n\nsecond <i>literal</i>";
    let (fixture, cx) = setup(cx, source, false);
    let composer = cx.update(|window, cx| {
        cx.new(|cx| TextareaState::new(window, cx).default_value("composer draft 中文"))
    });
    fixture.update(cx, |fixture, cx| {
        fixture.repeat = true;
        fixture.second_source = Some(other.to_owned());
        fixture.composer = Some(composer.clone());
        cx.notify();
    });
    draw(cx);
    for (block, word, expected) in [
        ("inline <b>raw</b>", "raw", source),
        ("second <i>literal</i>", "literal", other),
    ] {
        let observed = painted(block).pop().unwrap();
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), word), cx),
            word
        );
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(clipboard(cx), expected);
    }
    let position = cx.update(|window, _| window.find("literal-composer").bounds().center());
    click(position, cx);
    assert!(cx.update(|window, cx| composer.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), "composer draft 中文");
    replace(&fixture, "updated <b>unrelated</b> block", cx);
    assert!(cx.update(|window, cx| composer.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), "composer draft 中文");
    assert_eq!(
        composer.read_with(cx, |composer, _| composer.value()),
        "composer draft 中文"
    );
}

#[gpui_kit::test]
fn consolidated_shared_html_reference_keeps_unicode_label_and_safe_target_copy(
    cx: &mut TestAppContext,
) {
    let target = "javascript:alert(1)";
    let source = format!(
        "prefix [**中文** `code`][r] <b>raw</b> tail\r\n\r\n[r]: {target} \"First\"\r\n[r]: https://ignored.example \"Second\"\r\n"
    );
    let (_, cx) = setup(cx, &source, true);
    let observed = painted("prefix [**中文** `code`][r] <b>raw</b> tail")
        .pop()
        .unwrap();
    assert_eq!(observed.layout.text(), "prefix 中文 code <b>raw</b> tail");
    let selected = range(&observed.layout.text(), "中文 code");
    assert_eq!(
        copy_range(&observed, selected.clone(), cx),
        "[**中文** `code`][r]"
    );
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    let position = observed.layout.position_for_index(selected.start).unwrap()
        + point(px(1.), observed.layout.line_height() / 2.);
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
    let position = cx.update(|window, _| {
        assert_eq!(window.find("markdown-link-target").label(), Some(target));
        let bounds = window.find("markdown-copy-target").bounds();
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
        bounds.center()
    });
    click(position, cx);
    assert_eq!(clipboard(cx), target);
    assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
}

#[gpui_kit::test]
fn integration_mixed_canonical_reference_preserves_html_and_original_ranges(
    cx: &mut TestAppContext,
) {
    let source = "[**bold**][ A\tB ] <b>raw</b> and `code`\r\n\r\n[ab]: https://compact.example\r\n[a b]: https://spaced.example \"first\"\r\n[A B]: https://duplicate.example\r\n";
    let (fixture, cx) = setup(cx, source, true);
    let observed = painted("[**bold**][ A\tB ] <b>raw</b> and `code`")
        .pop()
        .unwrap();
    assert_eq!(observed.layout.text(), "bold <b>raw</b> and code");
    assert_eq!(copy_range(&observed, 0..4, cx), "[**bold**][ A\tB ]");
    let position = observed.layout.position_for_index(2).unwrap()
        + point(px(0.), observed.layout.line_height() / 2.);
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://spaced.example".to_owned()));
    let updated = source.replace("spaced.example", "current.example");
    replace(&fixture, &updated, cx);
    let observed = painted("[**bold**][ A\tB ] <b>raw</b> and `code`")
        .pop()
        .unwrap();
    click(
        observed.layout.position_for_index(2).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.),
        cx,
    );
    assert_eq!(cx.opened_url(), Some("https://current.example".to_owned()));
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "raw"), cx),
        "raw"
    );
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), updated);
}

#[gpui_kit::test]
fn integration_mixed_canonical_store_is_current_and_plain_select_all_is_document_scoped(
    cx: &mut TestAppContext,
) {
    let source = "before **strong**\r\n\r\n[**bold** `中文`][ Mixed\tLabel ] <b>raw</b>\r\n\r\nafter *tail*\r\n\r\n[mixed label]: https://first.example \"First\"\r\n[MIXED LABEL]: https://second.example \"Second\"\r\n";
    let definitions = super::super::definitions(source);
    let targets = ReferenceTargets::from_definitions(definitions.clone());
    let (fixture, cx) = setup_with_reference_targets(cx, source, false, targets);
    let observed = painted("[**bold** `中文`][ Mixed\tLabel ] <b>raw</b>")
        .pop()
        .unwrap();
    let identity = observed.state.entity_id();
    assert_eq!(observed.layout.text(), "bold 中文 <b>raw</b>");
    assert!(observed.block.runs.iter().any(|run| run.marks.strong));
    assert!(observed.block.runs.iter().any(|run| run.marks.code));
    let target = definitions
        .lock()
        .unwrap()
        .target_label("Mixed Label")
        .unwrap()
        .clone();
    assert_eq!(target.url, "https://first.example");
    assert_eq!(target.title.as_deref(), Some("First"));
    let position = observed.layout.position_for_index(2).unwrap()
        + point(px(0.), observed.layout.line_height() / 2.);
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
    *definitions.lock().unwrap() =
        super::super::definition_sources(&source.replace("first.example", "current.example"));
    click(position, cx);
    assert_eq!(cx.opened_url(), Some("https://current.example".to_owned()));
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted("[**bold** `中文`][ Mixed\tLabel ] <b>raw</b>")
            .pop()
            .unwrap();
        assert_eq!(observed.state.entity_id(), identity);
        assert_eq!(
            copy_range(&observed, range(&observed.layout.text(), "中文"), cx),
            if plain { "中文" } else { "`中文`" }
        );
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            clipboard(cx),
            if plain {
                "before strong\nbold 中文 <b>raw</b>\nafter tail\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn integration_mixed_reference_scopes_preserve_html_and_container_code(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, "initial", true);
    for mode in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, mode, window, cx)
        });
        for width in [400., 1200.] {
            cx.simulate_resize(size(px(width), px(2000.)));
            fixture.update(cx, |fixture, cx| {
                fixture.width = width;
                cx.notify();
            });
            for (body, code) in [
                ("## [**bold**][ Mixed\tLabel ] <b>raw</b> `code`", "`code`"),
                (
                    "7. outer\r\n   - [**bold**][ Mixed\tLabel ] <b>raw</b> `code`",
                    "`code`",
                ),
                (
                    "> [**bold**][ Mixed\tLabel ] <b>raw</b> `first\r\n> 中文` tail",
                    "`first\r\n> 中文`",
                ),
            ] {
                let source = format!(
                    "{body}\r\n\r\n[mixed label]: https://mixed.example \"First\"\r\n[MIXED LABEL]: https://duplicate.example \"Second\"\r\n"
                );
                replace(&fixture, &source, cx);
                let observed = PAINTED
                    .with_borrow(|painted| {
                        painted
                            .values()
                            .find(|p| p.layout.text().starts_with("bold <b>raw</b>"))
                            .cloned()
                    })
                    .unwrap();
                assert!(observed.bounds.right() <= px(width + 1.));
                assert!(observed.block.runs.iter().any(|run| run.marks.strong));
                let position = observed.layout.position_for_index(1).unwrap()
                    + point(px(0.), observed.layout.line_height() / 2.);
                click(position, cx);
                assert_eq!(cx.opened_url(), Some("https://mixed.example".to_owned()));
                let code_run = observed
                    .block
                    .runs
                    .iter()
                    .find(|run| run.marks.code)
                    .unwrap();
                assert_eq!(copy_range(&observed, code_run.display.clone(), cx), code);
                cx.simulate_keystrokes("cmd-a");
                draw(cx);
                cx.simulate_keystrokes("cmd-c");
                assert_eq!(clipboard(cx), source);
            }
        }
    }
}

#[gpui_kit::test]
fn checker_mixed_ranges_copy_in_both_directions_and_retire_old_frame_lease(
    cx: &mut TestAppContext,
) {
    let source = "prefix [**中文**][ Mixed\tLabel ] <b>raw</b> &amp; tail\r\n\r\n[mixed label]: https://mixed.example\r\n";
    let block = "prefix [**中文**][ Mixed\tLabel ] <b>raw</b> &amp; tail";
    let definitions = super::super::definitions(source);
    let (fixture, cx) = setup_with_reference_targets(
        cx,
        source,
        false,
        ReferenceTargets::from_definitions(definitions),
    );
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted(block).pop().unwrap();
        let text = observed.layout.text();
        for (needle, original) in [
            ("中文", "[**中文**][ Mixed\tLabel ]"),
            ("<b>raw</b>", "<b>raw</b>"),
            ("&", "&amp;"),
        ] {
            let selected = range(&text, needle);
            let y = point(px(0.), observed.layout.line_height() / 2.);
            let from = observed.layout.position_for_index(selected.start).unwrap() + y;
            let to = observed.layout.position_for_index(selected.end).unwrap() + y;
            for (start, end) in [(from, to), (to, from)] {
                assert_eq!(drag(start, end, cx), if plain { needle } else { original });
            }
        }
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            clipboard(cx),
            if plain {
                "prefix 中文 <b>raw</b> & tail\n"
            } else {
                source
            }
        );
    }
    fixture.update(cx, |fixture, cx| {
        fixture.plain = false;
        cx.notify();
    });
    draw(cx);
    let observed = painted(block).pop().unwrap();
    assert_eq!(
        copy_range(&observed, range(&observed.layout.text(), "raw"), cx),
        "raw"
    );
    let (old_handle, focus) = observed
        .state
        .read_with(cx, |state, _| (state.handle.clone(), state.focus.clone()));
    fixture.update(cx, |fixture, cx| {
        fixture.source = "prefix <b>new unrelated bytes</b> tail".to_owned();
        fixture
            .state
            .update(cx, |state, cx| state.set_text(&fixture.source, cx));
        cx.notify();
    });
    let retained_frame = cx.update(|window, cx| window.draw(cx));
    let updated = painted("prefix <b>new unrelated bytes</b> tail")
        .pop()
        .unwrap();
    assert_eq!(updated.state.entity_id(), observed.state.entity_id());
    let (new_handle, new_focus) = updated
        .state
        .read_with(cx, |state, _| (state.handle.clone(), state.focus.clone()));
    assert_eq!(new_focus, focus);
    assert_ne!(new_handle.entity_id(), old_handle.entity_id());
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_owned())));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx), "sentinel");
    cx.update(|_, cx| retained_frame.clear(cx));
    assert_eq!(
        copy_range(&updated, range(&updated.layout.text(), "unrelated"), cx),
        "unrelated"
    );
}

#[gpui_kit::test]
fn checker_html_quote_soft_break_maps_maintained_text_to_original_ranges(cx: &mut TestAppContext) {
    let source = "> [ref][ Mixed\tLabel ] <b>raw</b> first\r\n> 中文 &amp; tail\r\n\r\n[mixed label]: https://quote.example\r\n";
    let block = "[ref][ Mixed\tLabel ] <b>raw</b> first\r\n> 中文 &amp; tail";
    let definitions = super::super::definitions(source);
    let (fixture, cx) = setup_with_reference_targets(
        cx,
        source,
        false,
        ReferenceTargets::from_definitions(definitions),
    );
    for plain in [false, true] {
        fixture.update(cx, |fixture, cx| {
            fixture.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted(block)
            .pop()
            .expect("quoted HTML must retain its single mapped participant");
        let text = observed.layout.text();
        assert_eq!(text, "ref <b>raw</b> first 中文 & tail");
        let position = observed.layout.position_for_index(1).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        click(position, cx);
        assert_eq!(cx.opened_url(), Some("https://quote.example".to_owned()));
        let selected = range(&text, "first 中文 &");
        let y = point(px(0.), observed.layout.line_height() / 2.);
        let start = observed.layout.position_for_index(selected.start).unwrap() + y;
        let end = observed.layout.position_for_index(selected.end).unwrap() + y;
        for (from, to) in [(start, end), (end, start)] {
            assert_eq!(
                drag(from, to, cx),
                if plain {
                    "first 中文 &"
                } else {
                    "first\r\n> 中文 &amp;"
                }
            );
        }
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            clipboard(cx),
            if plain {
                "ref <b>raw</b> first 中文 & tail\n\n"
            } else {
                source
            }
        );
    }
}
