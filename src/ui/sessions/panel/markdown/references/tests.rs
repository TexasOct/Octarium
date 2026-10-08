use crate::ui::sessions::panel::markdown;
use gpui_kit::base::{SelectionFormat, TextView, TextViewState};
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext,
    Window, div, point, px,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
struct Painted {
    state: Entity<super::flow::SelectionState>,
    block: super::flow::ReferenceBlock,
    layout: gpui_kit::TextLayout,
    bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
}
thread_local! {
    static PAINTED: RefCell<std::collections::BTreeMap<gpui_kit::EntityId, Painted>> = RefCell::default();
}
pub(super) fn record(
    state: Entity<super::flow::SelectionState>,
    block: super::flow::ReferenceBlock,
    layout: gpui_kit::TextLayout,
    bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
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
fn painted_text(text: &str) -> Painted {
    PAINTED.with_borrow(|painted| {
        painted
            .values()
            .find(|painted| painted.block.text.as_ref() == text)
            .unwrap_or_else(|| {
                panic!(
                    "missing mapped text {text:?}; available {:?}",
                    painted
                        .values()
                        .map(|value| value.block.text.as_ref())
                        .collect::<Vec<_>>()
                )
            })
            .clone()
    })
}
fn range_points(
    painted: &Painted,
    range: std::ops::Range<usize>,
) -> (
    gpui_kit::Point<gpui_kit::Pixels>,
    gpui_kit::Point<gpui_kit::Pixels>,
) {
    let center = point(px(0.), painted.layout.line_height() / 2.);
    (
        painted.layout.position_for_index(range.start).unwrap() + center,
        painted.layout.position_for_index(range.end).unwrap() + center,
    )
}

const LABEL_BACKGROUND: u32 = 0x20f0b0;

struct Harness {
    source: String,
    state: Entity<TextViewState>,
    width: f32,
    production: bool,
    plain: bool,
    second: bool,
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        let view = if self.production {
            markdown::render("reference-document", &self.source, &tokens, mono.clone())
                .into_any_element()
        } else {
            markdown::rich_text(
                TextView::new(&self.state),
                &tokens,
                mono.clone(),
                markdown::definitions(&self.source),
            )
            .selection_format(if self.plain {
                SelectionFormat::Plain
            } else {
                SelectionFormat::Source
            })
            .into_any_element()
        };
        div()
            .id("references-fixture")
            .test_support()
            .w(px(self.width))
            .v_flex()
            .text_bg(gpui_kit::rgb(LABEL_BACKGROUND))
            .capture_action(markdown::copy_selection)
            .child(div().id("first-mount").test_support().w_full().child(view))
            .children(self.second.then(|| {
                div()
                    .id("second-mount")
                    .test_support()
                    .w_full()
                    .child(markdown::render(
                        "reference-document",
                        "[second][r]\n\n[r]: https://second.example",
                        &tokens,
                        mono,
                    ))
            }))
    }
}
fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    production: bool,
) -> (Entity<Harness>, &'a mut VisualTestContext) {
    PAINTED.with_borrow_mut(|painted| painted.clear());
    crate::ui::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let captured = capture.clone();
    let source = source.to_owned();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| Harness {
            state: cx.new(|cx| TextViewState::markdown(&source, cx)),
            source,
            width: 400.,
            production,
            plain: false,
            second: false,
        });
        *captured.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    draw(cx);
    (capture.borrow_mut().take().unwrap(), cx)
}
fn replace(h: &Entity<Harness>, source: &str, cx: &mut VisualTestContext) {
    PAINTED.with_borrow_mut(|painted| painted.clear());
    h.update(cx, |h, cx| {
        h.source = source.to_owned();
        h.state.update(cx, |state, cx| state.set_text(source, cx));
        cx.notify();
    });
    draw(cx);
}
fn copied(cx: &mut VisualTestContext) -> String {
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    })
}
fn copy_all(h: &Entity<Harness>, cx: &mut VisualTestContext) -> String {
    if h.read_with(cx, |h, _| h.production) {
        cx.simulate_click(point(px(1.), px(10.)), gpui_kit::Modifiers::default());
    } else {
        let state = h.read_with(cx, |h, _| h.state.clone());
        cx.update(|window, cx| {
            let focus = state.read(cx).focus_handle().clone();
            focus.focus(window, cx);
        });
    }
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    copied(cx)
}

#[test]
fn definitions_keep_maintained_identifiers_first_targets_titles_and_nested_definitions() {
    let source = "[link][ MIX\n ED ]\n\n[mix\ted]: <https://first.example/a?x=1&amp;y=2> \"Title &amp; 中文\"\n[MIX ED]: https://second.example\n\n> [nested]: mailto:person@example.com\n\n```text\n[ignored]: https://ignored.example\n```";
    let definitions = markdown::definitions(source);
    let definitions = definitions.lock().unwrap();
    // markdown-rs supplies "mixed" for both definition identifiers in this
    // fixture. Match its typed identifiers; do not invent a second normalizer.
    let first = definitions.target("mixed").expect("maintained identifier");
    assert_eq!(first.url, "https://first.example/a?x=1&y=2");
    assert_eq!(first.title.as_deref(), Some("Title & 中文"));
    assert_eq!(
        definitions.target("nested").unwrap().url,
        "mailto:person@example.com"
    );
    assert!(definitions.target("ignored").is_none());
    assert_eq!(definitions.values().count(), 3);
}

#[test]
fn definition_revisions_track_complete_url_title_removal_and_offset_changes() {
    let before = markdown::definitions("[r]: https://first.example \"one\"");
    let revision = markdown::definitions_revision(&before);
    let equal = markdown::definitions("[r]: https://first.example \"one\"");
    assert!(*before.lock().unwrap() == *equal.lock().unwrap());
    assert_eq!(
        revision,
        markdown::definitions_revision(&markdown::definitions(
            "[r]: https://first.example \"one\""
        ))
    );
    for source in [
        "[r]: https://second.example \"one\"",
        "[r]: https://first.example \"two\"",
        "before\n\n[r]: https://first.example \"one\"",
        "before",
    ] {
        let changed = markdown::definitions(source);
        assert!(
            *before.lock().unwrap() != *changed.lock().unwrap(),
            "{source}"
        );
        assert_ne!(
            revision,
            markdown::definitions_revision(&markdown::definitions(source)),
            "{source}"
        );
    }
}

#[gpui_kit::test]
fn heading_reference_activates_at_painted_center(cx: &mut TestAppContext) {
    let (_, cx) = setup(
        cx,
        "before\n\n## [heading][h]\n\n[h]: https://heading.example\n",
        true,
    );
    let (header, link) = cx.update(|window, _| {
        let header = window.find("reference-document-markdown-1").bounds();
        let link = window
            .within("reference-document-markdown-1")
            .find("reference-link")
            .bounds();
        (header, link)
    });
    assert!(header.contains(&link.center()));
    assert!(link.size.width > px(0.) && link.size.height > px(0.));
    cx.simulate_click(link.center(), gpui_kit::Modifiers::default());
    assert_eq!(cx.opened_url(), Some("https://heading.example".to_owned()));
}

#[gpui_kit::test]
fn formatted_reference_labels_keep_plain_and_exact_crlf_unicode_source(cx: &mut TestAppContext) {
    let source = "[**中文** *em* ~~strike~~ `a b` &amp; \\*escaped\\*][MiX  ED]\r\n\r\n[mix\ted]: https://first.example \"标题\"\r\n[MIX ED]: https://second.example\r\n";
    let (h, cx) = setup(cx, source, false);
    assert_eq!(copy_all(&h, cx), source);
    h.update(cx, |h, cx| {
        h.plain = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy_all(&h, cx), "中文 em strike a b & *escaped*\n");
    cx.update(|window, cx| {
        let underlines = window.painted_underlines();
        assert!(!underlines.is_empty(), "reference decorations must paint");
        let backgrounds = window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.background
                    == gpui_kit::Background::from(
                        crate::theme::MaterialTokens::current(cx).surface_container_low,
                    )
            })
            .count();
        assert!(
            backgrounds > 0,
            "inline-code label must paint its code background"
        );
    });
    // Clear the selection by clicking ordinary text in a replacement document.
    replace(&h, &format!("before\n\n{source}"), cx);
    let link = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(link.center(), gpui_kit::Modifiers::default());
    assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
}

#[gpui_kit::test]
fn shortcut_collapsed_and_full_references_follow_first_normalized_definition(
    cx: &mut TestAppContext,
) {
    let (h, cx) = setup(
        cx,
        "[Mixed Label]\n\n[mixed label]: https://first.example\n[MIXED LABEL]: https://second.example",
        true,
    );
    for label in [
        "[Mixed Label]",
        "[Mixed Label][]",
        "[**bold**][ Mixed\tLabel ]",
    ] {
        let source = format!(
            "{label}\n\n[mixed label]: https://first.example\n[MIXED LABEL]: https://second.example"
        );
        replace(&h, &source, cx);
        let bounds = cx.update(|window, _| {
            window
                .try_find("reference-link")
                .unwrap_or_else(|| {
                    let stock_ast =
                        ::markdown::to_mdast(&source, &::markdown::ParseOptions::gfm()).unwrap();
                    panic!("missing reference for {label:?}; maintained AST: {stock_ast:?}")
                })
                .bounds()
        });
        cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
        assert_eq!(copy_all(&h, cx), source);
    }
}

#[gpui_kit::test]
fn independent_mounts_keep_targets_and_copies_after_destination_replacement(
    cx: &mut TestAppContext,
) {
    let source = "[first][r]\n\n[r]: https://first.example";
    let (h, cx) = setup(cx, source, true);
    h.update(cx, |h, cx| {
        h.second = true;
        cx.notify();
    });
    draw(cx);
    for (mount, target, expected_source) in [
        ("first-mount", "https://first.example", source),
        (
            "second-mount",
            "https://second.example",
            "[second][r]\n\n[r]: https://second.example",
        ),
    ] {
        let bounds = cx.update(|window, _| window.within(mount).find("reference-link").bounds());
        cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some(target.to_owned()));
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        assert_eq!(copied(cx), expected_source);
    }
    let updated = "[first][r]\n\n[r]: https://updated.example";
    replace(&h, updated, cx);
    for (mount, target) in [
        ("first-mount", "https://updated.example"),
        ("second-mount", "https://second.example"),
    ] {
        let bounds = cx.update(|window, _| window.within(mount).find("reference-link").bounds());
        cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some(target.to_owned()));
    }
}

#[gpui_kit::test]
fn reference_policy_uses_real_fallback_and_explicit_copy_for_unsafe_targets(
    cx: &mut TestAppContext,
) {
    let (h, cx) = setup(cx, "[mail][r]\n\n[r]: mailto:person@example.com", true);
    let bounds = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("mailto:person@example.com".to_owned())
    );
    replace(&h, "[local][r]\n\n[r]: javascript:alert(1)", cx);
    let bounds = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("markdown-link-target").label(),
            Some("javascript:alert(1)")
        );
        window.click("markdown-copy-target", cx);
    });
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("javascript:alert(1)".to_owned())
    );
    assert_eq!(
        cx.opened_url(),
        Some("mailto:person@example.com".to_owned())
    );
}

#[gpui_kit::test]
fn partial_drag_copies_original_reference_bytes_without_definitions(cx: &mut TestAppContext) {
    let source = "prefix [**中文** `code`][r] suffix\n\n[r]: https://first.example";
    let (h, cx) = setup(cx, source, false);
    for (plain, expected) in [
        (false, "prefix [**中文** `code`][r]"),
        (true, "prefix 中文 code\n"),
    ] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let painted = painted_text("prefix 中文 code suffix");
        let (from, to) = range_points(&painted, 0.."prefix 中文 code".len());
        cx.update(|window, cx| window.drag(from, to, cx));
        draw(cx);
        assert_eq!(copied(cx), expected);
        assert_eq!(
            cx.opened_url(),
            None,
            "dragging must not activate a reference"
        );
    }
}

#[gpui_kit::test]
fn long_reference_labels_wrap_inside_narrow_and_wide_rows(cx: &mut TestAppContext) {
    let source = format!(
        "[**wrapped** {}][r]\n\n[r]: https://first.example",
        "中文 reference ".repeat(60)
    );
    let (h, cx) = setup(cx, &source, true);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(2000.)));
            h.update(cx, |h, cx| {
                h.width = width;
                cx.notify();
            });
            draw(cx);
            let bounds = cx.update(|window, _| window.find("reference-link").bounds());
            assert!(
                bounds.right() <= px(width + 1.),
                "{appearance:?}/{width}: {bounds:?}"
            );
            assert!(bounds.size.height > px(20.), "long label must wrap");
            let line_count = cx.update(|window, _| {
                let painted = window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| {
                        quad.background
                            == gpui_kit::Background::from(gpui_kit::rgb(LABEL_BACKGROUND))
                    })
                    .collect::<Vec<_>>();
                let scale = window.scale_factor();
                assert!(
                    painted.iter().all(|quad| quad.bounds.right()
                        <= gpui_kit::ScaledPixels::from((width + 1.) * scale)),
                    "text backgrounds must stay within the row"
                );
                let mut tops = painted
                    .iter()
                    .map(|quad| quad.bounds.top())
                    .collect::<Vec<_>>();
                tops.sort();
                tops.dedup();
                assert!(
                    tops.len() > 1,
                    "wrapped glyphs must paint on multiple lines"
                );
                assert_eq!(
                    tops[1] - tops[0],
                    gpui_kit::ScaledPixels::from(20. * scale),
                    "painted line height"
                );
                tops.len()
            });
            eprintln!(
                "reference geometry {appearance:?}/{width}: {bounds:?}; painted lines {line_count}; line height 20px"
            );
            cx.simulate_click(
                bounds.origin + point(px(12.), px(10.)),
                gpui_kit::Modifiers::default(),
            );
            assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
            cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
            cx.update(|window, cx| {
                window.drag(
                    bounds.origin + point(px(1.), px(1.)),
                    point(bounds.right() - px(1.), bounds.bottom() - px(1.)),
                    cx,
                )
            });
            draw(cx);
            assert_eq!(
                copied(cx),
                source.split_once("\n\n").unwrap().0,
                "wrapped label Source selection must exclude definitions"
            );
            assert_eq!(
                cx.opened_url(),
                Some("https://sentinel.invalid".to_owned()),
                "dragging inside the label must not navigate"
            );
            assert_eq!(copy_all(&h, cx), source);
        }
    }
}

#[gpui_kit::test]
fn local_reference_target_requires_explicit_copy(cx: &mut TestAppContext) {
    let target = ".trellis/workflow.md";
    let source = format!("[workflow][r]\n\n[r]: {target}");
    let (_, cx) = setup(cx, &source, true);
    let bounds = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);
    cx.update(|window, cx| {
        assert_eq!(window.find("markdown-link-target").label(), Some(target));
        window.click("markdown-copy-target", cx);
    });
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some(target.to_owned())
    );
    assert_eq!(cx.opened_url(), None);
}

#[gpui_kit::test]
fn middle_click_activates_the_resolved_reference_target(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx, "[middle][r]\n\n[r]: https://middle.example", true);
    let bounds = cx.update(|window, _| window.find("reference-link").bounds());
    let position = bounds.center();
    cx.simulate_mouse_down(
        position,
        gpui_kit::MouseButton::Middle,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        position,
        gpui_kit::MouseButton::Middle,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://middle.example".to_owned()));
}

#[gpui_kit::test]
fn long_references_use_actual_heading_and_nested_list_widths(cx: &mut TestAppContext) {
    let caption = format!("**wrapped** {}", "中文 reference ".repeat(30));
    let (h, cx) = setup(cx, "before", true);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(2000.)));
            h.update(cx, |h, cx| {
                h.width = width;
                cx.notify();
            });
            for (scope, block) in [
                (
                    "reference-document-markdown-1",
                    format!("## [{caption}][r]"),
                ),
                ("session-markdown-list-item-0", format!("7. [{caption}][r]")),
                (
                    "session-markdown-nested-list-item-1-0",
                    format!("7. outer\n   - [{caption}][r]"),
                ),
            ] {
                let source = format!("before\n\n{block}\n\n[r]: https://first.example");
                replace(&h, &source, cx);
                let (container, link) = cx.update(|window, _| {
                    let container = window.find(scope).bounds();
                    let link = window.within(scope).find("reference-link").bounds();
                    (container, link)
                });
                assert!(
                    link.right() <= container.right() + px(1.) && link.right() <= px(width + 1.),
                    "{appearance:?}/{width}/{scope}: container={container:?}, link={link:?}"
                );
                assert!(
                    link.bottom() <= container.bottom() + px(1.),
                    "wrapped label height must be in its block"
                );
                assert!(
                    link.size.height > px(20.),
                    "long label must wrap inside {scope}"
                );
                eprintln!(
                    "reference container {appearance:?}/{width}/{scope}: {container:?}; link {link:?}"
                );
                cx.simulate_click(
                    link.origin + point(px(12.), px(10.)),
                    gpui_kit::Modifiers::default(),
                );
                assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
                assert_eq!(copy_all(&h, cx), source);
            }
        }
    }
}

#[gpui_kit::test]
fn unbroken_reference_label_wraps_without_painting_outside_400px(cx: &mut TestAppContext) {
    let source = format!(
        "[{}][r]\n\n[r]: https://first.example",
        "verylongsegment".repeat(80)
    );
    let (h, cx) = setup(cx, &source, true);
    cx.simulate_resize(gpui_kit::size(px(400.), px(2000.)));
    draw(cx);
    let bounds = cx.update(|window, _| {
        let bounds = window.find("reference-link").bounds();
        assert!(
            bounds.right() <= px(401.) && bounds.size.height > px(20.),
            "{bounds:?}"
        );
        let painted = window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.background == gpui_kit::Background::from(gpui_kit::rgb(LABEL_BACKGROUND))
            })
            .collect::<Vec<_>>();
        assert!(!painted.is_empty());
        assert!(
            painted.iter().all(|quad| quad.bounds.right()
                <= gpui_kit::ScaledPixels::from(401. * window.scale_factor())),
            "unbroken label must paint inside the row"
        );
        bounds
    });
    eprintln!("unbroken reference geometry: {bounds:?}");
    cx.simulate_click(
        bounds.origin + point(px(12.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://first.example".to_owned()));
    assert_eq!(copy_all(&h, cx), source);
}

fn drag_range(
    painted: &Painted,
    range: std::ops::Range<usize>,
    cx: &mut VisualTestContext,
) -> String {
    let (from, to) = range_points(painted, range);
    assert!(painted.bounds.contains(&from) && painted.bounds.contains(&to));
    cx.simulate_mouse_down(
        from,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_mouse_move(
        to,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_mouse_up(
        to,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    copied(cx)
}

#[gpui_kit::test]
fn characters_inside_long_missing_node_labels_copy_original_positions_in_all_scopes(
    cx: &mut TestAppContext,
) {
    let label = format!(
        "**start** {} ` a\r\nb ` &amp; \\*escape\\*",
        "中文 reference ".repeat(40)
    );
    let text = format!("start {} a b & *escape*", "中文 reference ".repeat(40));
    let (h, cx) = setup(cx, "before", true);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(2000.)));
            h.update(cx, |h, cx| {
                h.width = width;
                cx.notify();
            });
            for (block, code_source) in [
                (format!("[{label}][ Mixed\tLabel ]"), "` a\r\nb `"),
                (
                    format!("## [{}][ Mixed\tLabel ]", label.replace("\r\n", " ")),
                    "` a b `",
                ),
                (
                    format!(
                        "7. outer\n   - [{}][ Mixed\tLabel ]",
                        label.replace("\r\n", " ")
                    ),
                    "` a b `",
                ),
            ] {
                let source = format!(
                    "before\n\n{block}\n\n[mixed label]: https://first.example\n[MIXED LABEL]: https://second.example"
                );
                replace(&h, &source, cx);
                let painted = painted_text(&text);
                assert!(painted.bounds.right() <= px(width + 1.));
                let identity = painted.state.entity_id();
                draw(cx);
                assert_eq!(painted_text(&text).state.entity_id(), identity);
                cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
                // Select a later occurrence, not the same word at the start.
                let start = text.match_indices("reference").nth(12).unwrap().0;
                assert_eq!(
                    drag_range(&painted, start..start + "reference".len(), cx),
                    "reference"
                );
                let code = text.rfind("a b").unwrap();
                assert_eq!(drag_range(&painted, code + 2..code + 3, cx), "b");
                assert_eq!(drag_range(&painted, code..code + 3, cx), code_source);
                let entity = text.rfind('&').unwrap();
                assert_eq!(drag_range(&painted, entity..entity + 1, cx), "&amp;");
                let escape = text.rfind("*escape*").unwrap();
                assert_eq!(drag_range(&painted, escape..escape + 1, cx), "\\*");
                assert_eq!(cx.opened_url(), Some("https://sentinel.invalid".to_owned()));
                assert_eq!(copy_all(&h, cx), source);
            }
        }
    }
}

#[gpui_kit::test]
fn mapped_plain_ranges_and_source_updates_preserve_independent_participants(
    cx: &mut TestAppContext,
) {
    let label = format!("prefix {} suffix", "中文 reference ".repeat(30));
    let source = format!("[{label}][r]\n\n[r]: https://first.example");
    let (h, cx) = setup(cx, &source, false);
    let painted = painted_text(&label);
    let identity = painted.state.entity_id();
    let start = label.match_indices("reference").nth(8).unwrap().0;
    assert_eq!(drag_range(&painted, start..start + 9, cx), "reference");
    h.update(cx, |h, cx| {
        h.plain = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(painted_text(&label).state.entity_id(), identity);
    assert_eq!(
        drag_range(&painted_text(&label), start..start + 9, cx),
        "reference\n"
    );
    assert_eq!(copy_all(&h, cx), format!("{label}\n"));
    h.update(cx, |h, cx| {
        h.plain = false;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        drag_range(&painted_text(&label), start..start + 9, cx),
        "reference"
    );
    let updated = "[updated][r]\n\n[r]: https://updated.example";
    replace(&h, updated, cx);
    assert_eq!(painted_text("updated").state.entity_id(), identity);
    assert_eq!(copy_all(&h, cx), updated);
    let link = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(link.center(), gpui_kit::Modifiers::default());
    assert_eq!(cx.opened_url(), Some("https://updated.example".to_owned()));
}

#[gpui_kit::test]
fn canonical_labels_preserve_distinct_spacing_and_escaped_definition_values(
    cx: &mut TestAppContext,
) {
    let (h, cx) = setup(cx, "before", true);
    for (reference, definitions, target) in [
        (
            "[**bold**][ A\tB ]",
            "[ab]: https://compact.example\n[a b]: https://spaced.example",
            "https://spaced.example",
        ),
        (
            "[**bold**][ab]",
            "[a b]: https://spaced.example\n[ab]: https://compact.example",
            "https://compact.example",
        ),
        (
            "[**bold**][ A&amp;B ]",
            "[a&amp;b]: https://entity.example",
            "https://entity.example",
        ),
        (
            "[**bold**][ A\\*B ]",
            "[a\\*b]: https://escape.example",
            "https://escape.example",
        ),
    ] {
        let source = format!("{reference}\n\n{definitions}");
        replace(&h, &source, cx);
        let link = cx.update(|window, _| window.find("reference-link").bounds());
        cx.simulate_click(link.center(), gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some(target.to_owned()));
        assert_eq!(copy_all(&h, cx), source);
    }
}

#[gpui_kit::test]
fn updating_one_mount_preserves_another_mounts_character_selection(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "[first][r]\n\n[r]: https://first.example", true);
    h.update(cx, |h, cx| {
        h.second = true;
        cx.notify();
    });
    draw(cx);
    let second = painted_text("second");
    let second_identity = second.state.entity_id();
    assert_eq!(drag_range(&second, 2..6, cx), "cond");
    replace(&h, "[changed][r]\n\n[r]: https://updated.example", cx);
    assert_eq!(painted_text("second").state.entity_id(), second_identity);
    assert_eq!(
        copied(cx),
        "cond",
        "updating a sibling must preserve the selected source occurrence"
    );
    let changed = painted_text("changed");
    assert_eq!(drag_range(&changed, 1..5, cx), "hang");
    let previous = changed.state.entity_id();
    replace(&h, "[fresh][r]\n\n[r]: https://fresh.example", cx);
    assert_eq!(painted_text("fresh").state.entity_id(), previous);
    assert_eq!(drag_range(&painted_text("fresh"), 1..4, cx), "res");
    assert_eq!(copy_all(&h, cx), "[fresh][r]\n\n[r]: https://fresh.example");
}

#[gpui_kit::test]
fn integration_reference_drag_then_select_all_covers_both_block_types(cx: &mut TestAppContext) {
    let source = "before **strong**\r\n\r\n[reference][r]\r\n\r\ninline <b>raw</b>\r\n\r\nafter *tail*\r\n\r\n[r]: https://reference.example\r\n";
    let (h, cx) = setup(cx, source, false);
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        assert_eq!(
            drag_range(&painted_text("reference"), 2..5, cx),
            if plain { "fer\n" } else { "fer" }
        );
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        assert_eq!(
            copied(cx),
            if plain {
                "before strong\nreference\ninline <b>raw</b>\nafter tail\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn integration_reference_replacement_retires_stale_copy_lease(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "[old][r]\n\n[r]: https://reference.example", true);
    let painted = painted_text("old");
    let identity = painted.state.entity_id();
    let (old_handle, focus) = painted.state.read_with(cx, |state, _| state.lease());
    assert_eq!(drag_range(&painted, 0..2, cx), "ol");
    h.update(cx, |h, cx| {
        h.source = "[new][r]\n\n[r]: https://replacement.example".to_owned();
        cx.notify();
    });
    // Hold the previous arena and participant through Copy. Selection still
    // comes from the real drag; no endpoint or focus is assigned by the test.
    let retained_frame = cx.update(|window, cx| window.draw(cx));
    let updated = painted_text("new");
    let (new_handle, new_focus) = updated.state.read_with(cx, |state, _| state.lease());
    assert_eq!(updated.state.entity_id(), identity);
    assert_eq!(new_focus, focus);
    assert_ne!(new_handle.entity_id(), old_handle.entity_id());
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".to_owned()))
    });
    assert_eq!(copied(cx), "sentinel");
    cx.update(|_, cx| retained_frame.clear(cx));
    assert_eq!(drag_range(&updated, 1..3, cx), "ew");
}

pub(in super::super) fn clear_painted() {
    PAINTED.with_borrow_mut(|painted| painted.clear());
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_code_bracket(cx: &mut TestAppContext) {
    let source = "prefix [`a]b`][r] suffix\n\n[r]: https://reference.example";
    let (h, cx) = setup(cx, source, false);
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted_text("prefix a]b suffix");
        let position = observed.layout.position_for_index(8).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        cx.simulate_click(position, gpui_kit::Modifiers::default());
        assert_eq!(
            cx.opened_url(),
            Some("https://reference.example".to_owned())
        );
        assert_eq!(
            drag_range(&observed, 8..9, cx),
            if plain { "]\n" } else { "]" }
        );
        assert_eq!(
            drag_range(&observed, 7..10, cx),
            if plain { "a]b\n" } else { "[`a]b`][r]" }
        );
        assert_eq!(
            copy_all(&h, cx),
            if plain { "prefix a]b suffix\n" } else { source }
        );
    }
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_nested_direct_link(cx: &mut TestAppContext) {
    let source =
        "prefix [outer [inner](https://inner.example)][o] suffix\n\n[o]: https://outer.example";
    let (h, cx) = setup(cx, source, false);
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted_text("prefix [outer inner]o suffix");
        let position = observed.layout.position_for_index(16).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        cx.simulate_click(position, gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some("https://inner.example".to_owned()));
        assert_eq!(
            drag_range(&observed, 15..17, cx),
            if plain { "nn\n" } else { "nn" }
        );
        assert_eq!(
            copy_all(&h, cx),
            if plain {
                "prefix [outer inner]o suffix\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_nested_reference_link(cx: &mut TestAppContext) {
    let source = "prefix [outer [inner][i]][o] suffix\n\n[i]: https://inner.example\n[o]: https://outer.example";
    let (h, cx) = setup(cx, source, false);
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted_text("prefix [outer inner]o suffix");
        let position = observed.layout.position_for_index(16).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        cx.simulate_click(position, gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some("https://inner.example".to_owned()));
        assert_eq!(
            drag_range(&observed, 15..17, cx),
            if plain { "nn\n" } else { "nn" }
        );
        assert_eq!(
            drag_range(&observed, 14..19, cx),
            if plain { "inner\n" } else { "[inner][i]" }
        );
        assert_eq!(
            copy_all(&h, cx),
            if plain {
                "prefix [outer inner]o suffix\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn checker_container_code_keeps_reference_activation_and_bidirectional_ranges(
    cx: &mut TestAppContext,
) {
    let source = "> [**ref**][r] `first\r\n> 中文` tail\r\n\r\n[r]: https://container.example\r\n";
    let (h, cx) = setup(cx, source, false);
    let text = "ref first 中文 tail";
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let painted = painted_text(text);
        let position = painted.layout.position_for_index(1).unwrap()
            + point(px(0.), painted.layout.line_height() / 2.);
        cx.simulate_click(position, gpui_kit::Modifiers::default());
        assert_eq!(
            cx.opened_url(),
            Some("https://container.example".to_owned())
        );
        for (range, expected) in [
            (0..3, if plain { "ref\n" } else { "[**ref**][r]" }),
            (
                4.."ref first 中文".len(),
                if plain {
                    "first 中文\n"
                } else {
                    "`first\r\n> 中文`"
                },
            ),
        ] {
            let (start, end) = range_points(&painted, range);
            for (from, to) in [(start, end), (end, start)] {
                cx.update(|window, cx| window.drag(from, to, cx));
                draw(cx);
                assert_eq!(copied(cx), expected);
            }
        }
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        // Base's quote adds its separator after the paragraph's newline.
        assert_eq!(
            copied(cx),
            if plain {
                "ref first 中文 tail\n\n"
            } else {
                source
            }
        );
    }
}

#[gpui_kit::test]
fn reference_label_ast_boundaries_unclosed_candidates(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "before", false);
    for (prefix, suffix) in [
        ("prefix [unclosed ".to_owned(), " suffix"),
        ("prefix [bad][unclosed ".to_owned(), " suffix"),
        ("prefix [bad][outer ".to_owned(), "] suffix"),
        (format!("prefix {}unclosed ", "[".repeat(128)), " suffix"),
    ] {
        let source = format!("{prefix}[inner][i]{suffix}\n\n[i]: https://inner.example");
        let text = format!("{prefix}inner{suffix}");
        replace(&h, &source, cx);
        for plain in [false, true] {
            h.update(cx, |h, cx| {
                h.plain = plain;
                cx.notify();
            });
            draw(cx);
            assert_eq!(
                copy_all(&h, cx),
                if plain {
                    format!("{text}\n")
                } else {
                    source.clone()
                }
            );
            // This geometry also exists on the predecessor stock path, so red
            // exercises the actual link handler before requiring mapped flow.
            let position = cx.update(|window, _| {
                let underline = window
                    .painted_underlines()
                    .into_iter()
                    .next()
                    .expect("inner link must paint");
                let scale = window.scale_factor();
                point(
                    px(underline.bounds.center().x.0 / scale),
                    px(underline.bounds.top().0 / scale - 6.),
                )
            });
            cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
            cx.simulate_click(position, gpui_kit::Modifiers::default());
            assert_eq!(
                cx.opened_url(),
                Some("https://inner.example".to_owned()),
                "{source}"
            );
            let observed = painted_text(&text);
            let start = prefix.len();
            assert_eq!(
                drag_range(&observed, start + 1..start + 3, cx),
                if plain { "nn\n" } else { "nn" }
            );
            assert_eq!(
                drag_range(&observed, start..start + 5, cx),
                if plain { "inner\n" } else { "[inner][i]" }
            );
            eprintln!(
                "unclosed candidate public path plain={plain}: {source:?}; bounds={:?}",
                observed.bounds
            );
        }
    }
}

#[gpui_kit::test]
fn checker_stock_quote_plain_copy_keeps_maintained_separator(cx: &mut TestAppContext) {
    let (h, cx) = setup(cx, "> ref first 中文 tail\r\n", false);
    h.update(cx, |h, cx| {
        h.plain = true;
        cx.notify();
    });
    draw(cx);
    assert!(PAINTED.with_borrow(|painted| painted.is_empty()));
    cx.simulate_click(point(px(30.), px(10.)), gpui_kit::Modifiers::default());
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    assert_eq!(copied(cx), "ref first 中文 tail\n\n");
}

#[gpui_kit::test]
fn checker_quote_soft_break_maps_maintained_text_to_original_ranges(cx: &mut TestAppContext) {
    let source = "> [ref][r] first\r\n> 中文 &amp; tail\r\n\r\n[r]: https://quote.example\r\n";
    let (h, cx) = setup(cx, source, false);
    for plain in [false, true] {
        h.update(cx, |h, cx| {
            h.plain = plain;
            cx.notify();
        });
        draw(cx);
        let observed = painted_text("ref first 中文 & tail");
        let position = observed.layout.position_for_index(1).unwrap()
            + point(px(0.), observed.layout.line_height() / 2.);
        cx.simulate_click(position, gpui_kit::Modifiers::default());
        assert_eq!(cx.opened_url(), Some("https://quote.example".to_owned()));
        let (start, end) = range_points(&observed, 4.."ref first 中文 &".len());
        for (from, to) in [(start, end), (end, start)] {
            cx.update(|window, cx| window.drag(from, to, cx));
            draw(cx);
            assert_eq!(
                copied(cx),
                if plain {
                    "first 中文 &\n"
                } else {
                    "first\r\n> 中文 &amp;"
                }
            );
        }
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        assert_eq!(
            copied(cx),
            if plain {
                "ref first 中文 & tail\n\n"
            } else {
                source
            }
        );
    }
}

pub(in super::super) fn label_bounds(label: &str) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    PAINTED.with_borrow(|painted| {
        painted
            .values()
            .flat_map(|painted| {
                painted
                    .block
                    .label_ranges(label)
                    .into_iter()
                    .filter_map(|range| {
                        let start = painted.layout.position_for_index(range.start)?;
                        let end = painted.layout.position_for_index(range.end)?;
                        assert_eq!(start.y, end.y, "this control expects an unwrapped label");
                        Some(gpui_kit::Bounds::from_corners(
                            start,
                            end + point(px(0.), painted.layout.line_height()),
                        ))
                    })
            })
            .collect()
    })
}
