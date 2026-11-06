use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, TestAppContext, TestSupportExt as _,
    VisualTestContext, Window, base::TextSelection, div, px, test::TestWindowExt as _,
};

use super::*;

#[test]
fn ast_code_keeps_container_bytes_out_and_accepts_unclosed_fences() {
    fn codes(
        node: &gpui_kit::base::markdown_ast::Node,
        output: &mut Vec<(String, Option<String>)>,
    ) {
        if let Some(code) = crate::markdown::code_content(node) {
            output.push((code.value.to_string(), code.language));
        }
        if let Some(children) = node.children() {
            for child in children {
                codes(child, output);
            }
        }
    }
    for source in [
        "```rust\nlet café = \"中文\";\n```",
        "> ```rust\n> let café = \"中文\";\n> ```",
        "- item\n\n  ```rust\n  let café = \"中文\";\n  ```",
        "- outer\n  - inner\n\n    ```rust\n    let café = \"中文\";\n    ```",
        "```rust\nlet café = \"中文\";",
    ] {
        let root = markdown::to_mdast(source, &markdown::ParseOptions::gfm()).unwrap();
        let mut output = Vec::new();
        codes(&root, &mut output);
        assert_eq!(
            output,
            vec![("let café = \"中文\";".into(), Some("rust".into()))],
            "{source}"
        );
    }
}

struct Host {
    direct: Entity<gpui_kit::base::TextViewState>,
    source: SharedString,
    width: f32,
    mode: usize,
    scroll: gpui_kit::ScrollHandle,
    focus: gpui_kit::FocusHandle,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mono = "Menlo".into();
        let content = match self.mode {
            0 => crate::markdown::render_shared(
                "syntax-document",
                self.source.clone(),
                &tokens,
                mono,
            )
            .into_any_element(),
            1 => crate::markdown::render_tool_shared(
                "syntax-document",
                self.source.clone(),
                &tokens,
                mono,
                None,
                crate::theme::typography::BODY_SMALL,
            )
            .into_any_element(),
            2 => crate::markdown::render_fragment_shared(
                "syntax-document",
                self.source.clone(),
                self.source.clone(),
                &tokens,
                mono,
                None,
                crate::theme::typography::BODY_SMALL,
            )
            .into_any_element(),
            3 => crate::markdown::render_preview_shared(
                "syntax-document",
                self.source.clone(),
                &tokens,
                mono,
                None,
                self.scroll.clone(),
            )
            .into_any_element(),
            4 => {
                let prepared = crate::markdown::preview::PreparedPreview::new(
                    std::collections::HashMap::from([(
                        "graph TD\n  A-->B".into(),
                        crate::markdown::preview::DiagramResult::Failed("diagram failed".into()),
                    )]),
                );
                crate::markdown::render_files_preview_shared(
                    "syntax-document",
                    self.source.clone(),
                    &tokens,
                    mono,
                    None,
                    self.scroll.clone(),
                    std::sync::Arc::new(prepared),
                )
                .into_any_element()
            }
            8 => div()
                .id("direct-json-target")
                .test_support()
                .w_full()
                .child(
                    crate::TextDocument::new("direct-json", self.source.clone())
                        .render_code(Some("json"), tokens.surface.l < tokens.on_surface.l),
                )
                .into_any_element(),
            9 => crate::TextDocument::new("direct-rust", self.source.clone())
                .render_code(Some("rust"), tokens.surface.l < tokens.on_surface.l)
                .into_any_element(),
            10 => crate::TextDocument::new("direct-unknown", self.source.clone())
                .render_code(
                    Some("unknown-language"),
                    tokens.surface.l < tokens.on_surface.l,
                )
                .into_any_element(),
            7 => crate::markdown::render_shared(
                "fresh-syntax-document",
                self.source.clone(),
                &tokens,
                mono,
            )
            .into_any_element(),
            6 => crate::markdown::rich_text(
                gpui_kit::base::TextView::new(&self.direct),
                &tokens,
                mono,
                crate::markdown::definitions(&self.source),
            )
            .into_any_element(),
            _ => crate::markdown::rich_text(
                gpui_kit::base::TextView::markdown("unobserved", self.source.clone()),
                &tokens,
                mono,
                crate::markdown::definitions(&self.source),
            )
            .into_any_element(),
        };
        div()
            .id("syntax-host")
            .test_support()
            .w(px(self.width))
            .h(px(600.))
            .key_context("SyntaxCodeTest")
            .track_focus(&self.focus)
            .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
                let text = TextSelection::selected_text(window, cx);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                cx.stop_propagation();
            })
            .child(
                div()
                    .id("syntax-scroll")
                    .test_support()
                    .h_full()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(content),
            )
    }
}
fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn settle(cx: &mut VisualTestContext, source: &str) -> Observation {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        draw(cx);
        if let Some(observed) = OBSERVATIONS
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|o| o.source == source && !o.colors.is_empty())
            .cloned()
        {
            return observed;
        }
        assert!(
            Instant::now() < deadline,
            "code did not acquire syntax colors: {source}; observations={:?}",
            *OBSERVATIONS.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(3));
    }
}
fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::init_themed_app(cx);
    cx.update(|cx| {
        octarium_ui_syntax::set_readonly_resources(
            octarium_ui_syntax::ResourceRegistry::bundled().unwrap(),
            None,
            None,
            cx,
        );
        cx.bind_keys([
            gpui_kit::KeyBinding::new(
                "cmd-a",
                gpui_kit::base::input::SelectAll,
                Some("SyntaxCodeTest"),
            ),
            gpui_kit::KeyBinding::new("cmd-c", gpui_kit::base::input::Copy, Some("SyntaxCodeTest")),
        ]);
    });
    OBSERVATIONS.lock().unwrap().clear();
    crate::retained_text::COLORED_PAINT.lock().unwrap().clear();
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let source = SharedString::from(source.to_owned());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| Host {
            direct: cx.new(|cx| gpui_kit::base::TextViewState::markdown(&source, cx)),
            source,
            width: 400.,
            mode: 0,
            scroll: gpui_kit::ScrollHandle::new(),
            focus: cx.focus_handle(),
        });
        let focus = host.read(cx).focus.clone();
        focus.focus(window, cx);
        *saved.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = capture.borrow_mut().take().unwrap();
    (host, cx)
}
fn replace(host: &Entity<Host>, cx: &mut VisualTestContext, source: &str, mode: usize) {
    OBSERVATIONS.lock().unwrap().clear();
    host.update(cx, |host, cx| {
        host.source = source.to_owned().into();
        host.mode = mode;
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn all_shared_markdown_entrypoints_color_top_quote_list_and_streaming_code(
    cx: &mut TestAppContext,
) {
    let code = "let café = \"中文\";";
    let (host, cx) = setup(cx, "");
    for dark in [false, true] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(
                crate::theme::ThemePreset::Teal,
                if dark {
                    crate::theme::AppearancePreference::Dark
                } else {
                    crate::theme::AppearancePreference::Light
                },
                window,
                cx,
            )
        });
        for width in [400., 1200.] {
            host.update(cx, |host, cx| {
                host.width = width;
                cx.notify();
            });
            for mode in 0..6 {
                for source in [
                    "```rust\nlet café = \"中文\";\n```",
                    "> ```rust\n> let café = \"中文\";\n> ```",
                    "- outer\n  - inner\n\n    ```rust\n    let café = \"中文\";\n    ```",
                    "```rust\nlet café = \"中文\";",
                ] {
                    replace(&host, cx, source, mode);
                    let observed = settle(cx, code);
                    assert!(!observed.id.is_empty());
                    assert_eq!(observed.language.as_deref(), Some("rust"));
                    assert!(observed.colors.len() > 1);
                    assert!(
                        observed
                            .colors
                            .iter()
                            .all(|(range, _)| code.is_char_boundary(range.start)
                                && code.is_char_boundary(range.end))
                    );
                }
            }
        }
    }
    for source in [
        "```\nlet café = \"中文\";\n```",
        "```unknown-language\nlet café = \"中文\";\n```",
        "    let café = \"中文\";",
    ] {
        replace(&host, cx, source, 0);
        let observations = OBSERVATIONS.lock().unwrap();
        let observed = observations
            .iter()
            .rev()
            .find(|o| o.source == code)
            .expect("literal code leaf");
        assert!(observed.colors.is_empty());
    }
}

#[gpui_kit::test]
fn cumulative_and_direct_append_match_fresh_settled_highlights(cx: &mut TestAppContext) {
    let (host, cx) = setup(cx, "");
    let mut final_colors = None;
    for (source, code) in [
        ("```rust\nlet café =", "let café ="),
        ("```rust\nlet café = \"中文\";", "let café = \"中文\";"),
        ("```rust\nlet café = \"中文\";\n```", "let café = \"中文\";"),
    ] {
        replace(&host, cx, source, 0);
        final_colors = Some(settle(cx, code).colors);
    }
    let settled = "```rust\nlet café = \"中文\";\n```";
    replace(&host, cx, settled, 7);
    assert_eq!(
        settle(cx, "let café = \"中文\";").colors,
        final_colors.unwrap()
    );
    replace(&host, cx, "```js\nlet café = \"中文\";\n```", 0);
    assert_eq!(
        settle(cx, "let café = \"中文\";").language.as_deref(),
        Some("js")
    );

    let direct = host.read_with(cx, |host, _| host.direct.clone());
    direct.update(cx, |state, cx| state.set_text("```rust\nlet café =", cx));
    replace(&host, cx, "```rust\nlet café =", 6);
    settle(cx, "let café =");
    direct.update(cx, |state, cx| state.push_str(" \"中文\";\n```", cx));
    replace(&host, cx, settled, 6);
    let appended = settle(cx, "let café = \"中文\";");
    replace(&host, cx, settled, 7);
    assert_eq!(settle(cx, "let café = \"中文\";").colors, appended.colors);
}

#[gpui_kit::test]
fn actual_retained_paint_selection_copy_resize_scroll_and_mermaid_failure_keep_colors(
    cx: &mut TestAppContext,
) {
    let code = "fn main() { let café = \"中文 😀\"; }";
    let source = format!("```rust\n{code}\n```");
    let (host, cx) = setup(cx, &source);
    let observed = settle(cx, code);
    let colors = observed.colors.clone();
    let paint = crate::retained_text::COLORED_PAINT.lock().unwrap().clone();
    assert!(!paint.is_empty(), "actual indexed painter must run");
    assert!(
        paint
            .iter()
            .any(|(_, color)| Some(*color) != colors.first().unwrap().1.color)
    );
    for (byte, painted) in &paint {
        assert!(code.is_char_boundary(*byte));
        let expected = colors
            .iter()
            .find(|(range, _)| range.contains(byte))
            .unwrap()
            .1
            .color
            .unwrap();
        assert_eq!(
            *painted, expected,
            "painted foreground at UTF-8 byte {byte}"
        );
    }
    let before = crate::retained_text::COLORED_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed);
    // Real pointer focus enters the retained leaf's desktop command scope.
    cx.update(|window, cx| {
        window.click_at(
            "syntax-document-code-0-text",
            gpui_kit::point(px(2.), px(2.)),
            cx,
        )
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    draw(cx);
    assert_eq!(
        cx.read(|cx| cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()),
        source
    );
    assert!(
        crate::retained_text::COLORED_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed) > before
    );
    cx.update(TextSelection::clear);
    draw(cx);
    let long = (0..100)
        .map(|n| format!("fn row_{n}() {{ let café = \"中文 😀\"; }}"))
        .collect::<Vec<_>>()
        .join("\n");
    replace(&host, cx, &format!("```rust\n{long}\n```"), 0);
    settle(cx, &long);
    for width in [1200., 400.] {
        host.update(cx, |host, cx| {
            host.width = width;
            cx.notify();
        });
        draw(cx);
        for delta in [-900., 900.] {
            cx.update(|window, cx| {
                window.scroll(
                    "syntax-scroll",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(delta))),
                    cx,
                )
            });
            draw(cx);
        }
        assert!(
            OBSERVATIONS
                .lock()
                .unwrap()
                .iter()
                .rev()
                .any(|o| o.source == long && !o.colors.is_empty())
        );
    }
    replace(&host, cx, "```mermaid\ngraph TD\n  A-->B\n```", 4);
    let failed = settle(cx, "graph TD\n  A-->B");
    assert_eq!(failed.id, "mermaid-source");
    assert_eq!(failed.language.as_deref(), Some("mermaid"));
}

#[gpui_kit::test]
fn direct_documents_share_syntax_without_markdown_or_source_rewriting(cx: &mut TestAppContext) {
    let json = "{\n  \"id\": 9007199254740993, \"text\": \"中文 😀\"\n}\n";
    let (host, cx) = setup(cx, "");
    for dark in [false, true] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(
                crate::theme::ThemePreset::Teal,
                if dark {
                    crate::theme::AppearancePreference::Dark
                } else {
                    crate::theme::AppearancePreference::Light
                },
                window,
                cx,
            )
        });
        replace(&host, cx, json, 8);
        let observed = settle(cx, json);
        assert_eq!(observed.id, "direct-json");
        assert_eq!(observed.source, json);
        assert_eq!(observed.language.as_deref(), Some("json"));
        assert!(observed.colors.len() > 1);
        cx.update(|window, cx| {
            window.click_at("direct-json-target", gpui_kit::point(px(4.), px(4.)), cx)
        });
        draw(cx);
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        draw(cx);
        assert_eq!(
            cx.read(|cx| cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap()),
            json
        );
        cx.update(TextSelection::clear);
        draw(cx);
    }
    let rust = "  fn main() {\n\tlet café = \"中文\";\n}\n";
    replace(&host, cx, rust, 9);
    assert_eq!(settle(cx, rust).source, rust);
    replace(&host, cx, rust, 10);
    let observations = OBSERVATIONS.lock().unwrap();
    let unknown = observations
        .iter()
        .rev()
        .find(|o| o.id == "direct-unknown")
        .unwrap();
    assert!(unknown.colors.is_empty());
    assert_eq!(unknown.source, rust);
}
