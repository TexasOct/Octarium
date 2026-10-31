use super::*;

fn cells(cx: &mut VisualTestContext) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let mut glyphs: Vec<_> = window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.background.as_solid() == Some(gpui_kit::rgb(TEXT_BACKGROUND).into())
            })
            .map(|quad| {
                gpui_kit::Bounds::new(
                    point(
                        px(quad.bounds.left().as_f32() / scale),
                        px(quad.bounds.top().as_f32() / scale),
                    ),
                    gpui_kit::size(
                        px(quad.bounds.size.width.as_f32() / scale),
                        px(quad.bounds.size.height.as_f32() / scale),
                    ),
                )
            })
            .collect();
        glyphs.sort_by(|a, b| {
            a.top()
                .partial_cmp(&b.top())
                .unwrap()
                .then(a.left().partial_cmp(&b.left()).unwrap())
        });
        glyphs
    })
}

#[gpui_kit::test]
fn table_range_copy_is_only_selected_text_but_select_all_keeps_source(cx: &mut TestAppContext) {
    let table =
        "| Header | Other |\n| --- | --- |\n| **alpha** beta | repeat |\n| trailing | last |";
    let (h, cx) = setup(cx, table, 400.);
    production(&h, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for source in [
            table.to_owned(),
            format!("{table}\n\n{}", "ordinary paragraph\n\n".repeat(48)),
        ] {
            replace(&h, &source, cx);
            for (cell, chars, from, to, expected) in [
                (0, 6., 0., 3., "Hea"),
                (2, 10., 0., 3., "alp"),
                (3, 6., 0., 6., "repeat"),
                (5, 4., 1., 4., "ast"),
            ] {
                let glyphs = cells(cx)[cell];
                cx.update(|window, cx| {
                    window.drag(
                        glyphs.origin
                            + point(glyphs.size.width * (from / chars), glyphs.size.height / 2.),
                        glyphs.origin
                            + point(glyphs.size.width * (to / chars), glyphs.size.height / 2.),
                        cx,
                    )
                });
                draw(cx);
                cx.simulate_keystrokes("cmd-c");
                let copied = cx.update(|_, cx| {
                    cx.read_from_clipboard()
                        .and_then(|item| item.text())
                        .unwrap_or_default()
                });
                assert_eq!(copied, expected, "cell {cell}");
            }
            let from = cells(cx)[1];
            let to = cells(cx)[2];
            cx.update(|window, cx| {
                window.drag(
                    from.origin + point(from.size.width / 5., from.size.height / 2.),
                    to.origin + point(to.size.width * 0.3, to.size.height / 2.),
                    cx,
                )
            });
            draw(cx);
            cx.simulate_keystrokes("cmd-c");
            let copied = cx.update(|_, cx| {
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default()
            });
            assert_eq!(
                copied, "ther\nalp",
                "cross-row selection must not add empty slots"
            );
            let header = cells(cx)[0];
            assert_eq!(copy_production_at(header.center(), cx), source);
        }
    }
}

#[gpui_kit::test]
fn formatted_single_cell_copy_and_document_source_survive_both_layout_paths(
    cx: &mut TestAppContext,
) {
    let table = "| Header | Other |\n| --- | --- |\n| **alpha** beta | repeat |";
    let (h, cx) = setup(cx, table, 400.);
    production(&h, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for source in [
            table.to_owned(),
            format!("{table}\n\n{}", "ordinary paragraph\n\n".repeat(48)),
        ] {
            replace(&h, &source, cx);
            let cell = cells(cx)[2];
            cx.update(|window, cx| {
                window.drag(
                    cell.origin + point(px(0.), cell.size.height / 2.),
                    cell.origin + point(cell.size.width * 0.3, cell.size.height / 2.),
                    cx,
                )
            });
            draw(cx);
            cx.simulate_keystrokes("cmd-c");
            assert_eq!(
                cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
                Some("alp".into())
            );
            assert_eq!(copy_production_at(cell.center(), cx), source);
        }
    }
}

#[gpui_kit::test]
fn screenshot_magpie_table_copies_only_the_word_with_inline_code_siblings(cx: &mut TestAppContext) {
    let source = "我实际检查到了：\n\n| 工具 | 本机版本 |\n| --- | --- |\n| Magpie | `0.1.1823` |\n| CC Switch | `4.0.18` |\n| Pi | `1.4.0` |\n| Codex | `0.164.0` |\n| Claude Code | `2.1.310` |\n| OpenCode | `2.2.0` |\n\n后续说明。";
    let (h, cx) = setup(cx, source, 700.);
    production(&h, cx);
    let text = cells(cx);
    let magpie = text[3]; // preceding paragraph, two header cells, then Magpie
    cx.update(|window, cx| {
        window.drag(
            magpie.origin + point(px(0.), magpie.size.height / 2.),
            magpie.origin + point(magpie.size.width, magpie.size.height / 2.),
            cx,
        )
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("Magpie".into())
    );
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: magpie.center(),
        button: gpui_kit::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(gpui_kit::MouseUpEvent {
        position: magpie.center(),
        button: gpui_kit::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("Magpie".into())
    );
}

#[gpui_kit::test]
fn nested_table_selection_copies_plain_text_without_touching_list_source(cx: &mut TestAppContext) {
    let source = "- | Header | Other |\n  | --- | --- |\n  | alpha | repeat |";
    let (h, cx) = setup(cx, source, 400.);
    production(&h, cx);
    let glyphs = cells(cx)
        .into_iter()
        .find(|bounds| bounds.left() > px(20.) && bounds.size.width > px(30.))
        .expect("rendered nested table cell");
    cx.update(|window, cx| {
        window.drag(
            glyphs.origin + point(px(0.), glyphs.size.height / 2.),
            glyphs.origin + point(glyphs.size.width / 2., glyphs.size.height / 2.),
            cx,
        )
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    });
    assert_eq!(copied, "Hea");
    assert_eq!(copy_production_at(glyphs.center(), cx), source);
}
